pub(super) mod csv;

use super::holdings::{HoldingView, holding_view};
use crate::api::dto::{AssetBalance, AssetBalanceSummary, FundBalance, FundBalanceSummary};
use crate::api::{ApiClient, ApiError};
use crate::features::asset_balance::csv::AssetBalanceRow;
use crate::features::asset_balance::lookup;
use crate::features::asset_balance::lookup::AssetBalanceLookupStore;
use crate::features::asset_balance::search;
use crate::features::dividend_per_share;
use crate::features::dividend_per_share::DividendMaps;
use crate::session::{Generation, SessionStore};
use crate::support::pagination;
use crate::support::pagination::ListEndpoint;
use crate::ui::format;
use crate::ui::labels;
use leptos::prelude::*;
use rust_decimal::prelude::ToPrimitive;
use std::collections::HashSet;

#[derive(Clone, Debug)]
pub(crate) struct LoadedRows<T, S> {
    pub(crate) rows: Vec<T>,
    // API の total。実際に取得できた行数(rows.len)とは一致しないことがある
    pub(crate) total: usize,
    // 取得上限超過で行が欠けるときの合計フォールバック用。行が揃う通常時は使わない
    pub(crate) summary: Option<S>,
    pub(crate) truncated: bool,
}

pub(crate) type LoadedAssetBalances = LoadedRows<AssetBalance, AssetBalanceSummary>;
pub(crate) type LoadedFundBalances = LoadedRows<FundBalance, FundBalanceSummary>;

/// 資産残高一覧のエンドポイント。
impl ListEndpoint for AssetBalance {
    type Row = Self;
    type Summary = AssetBalanceSummary;

    const PATH: &'static str = super::csv::LIST_PATH;
}

/// 投資信託残高一覧のエンドポイント。
impl ListEndpoint for FundBalance {
    type Row = Self;
    type Summary = FundBalanceSummary;

    const PATH: &'static str = super::fund::FUND_LIST_PATH;
}

async fn fetch_loaded<E: ListEndpoint>() -> Result<LoadedRows<E::Row, E::Summary>, ApiError> {
    let page = pagination::fetch_all_pages::<E>().await?;
    Ok(LoadedRows {
        total: page.total.unwrap_or(page.rows.len()),
        rows: page.rows,
        summary: page.summary,
        truncated: page.truncated,
    })
}

pub(crate) async fn fetch_fund_balances() -> Result<LoadedFundBalances, ApiError> {
    fetch_loaded::<FundBalance>().await
}

pub(crate) type FundSlot = Option<(Generation, Result<LoadedFundBalances, String>)>;

pub(crate) type LoadedSlotValue<T, S> = Option<(Generation, Result<LoadedRows<T, S>, String>)>;

// ファンドは株価・配当の外部取得がなく、一覧取得だけで表示まで完結する
pub(crate) fn load_fund_balances(
    session: SessionStore,
    generation: Generation,
    funds: RwSignal<FundSlot>,
    data_ops: RwSignal<DataOps>,
) {
    data_ops.update(|ops| ops.begin_fetch(BalanceKind::Fund));
    let rev = data_ops.with_untracked(|ops| ops.fund_list_rev);
    leptos::task::spawn_local(async move {
        match fetch_fund_balances().await {
            Err(error) => {
                data_ops.update(|ops| ops.end_fetch(rev));
                if session.is_current(generation)
                    && data_ops.with_untracked(|ops| ops.is_current(BalanceKind::Fund, rev))
                {
                    set_slot_error(funds, generation, error.message(), data_ops);
                }
            }
            Ok(loaded) => {
                data_ops.update(|ops| ops.end_fetch(rev));
                if session.is_current(generation)
                    && data_ops.with_untracked(|ops| ops.is_current(BalanceKind::Fund, rev))
                {
                    funds.set(Some((generation, Ok(loaded))));
                }
            }
        }
    });
}

pub(crate) async fn fetch_asset_balances() -> Result<LoadedAssetBalances, ApiError> {
    fetch_loaded::<AssetBalance>().await
}

pub(crate) fn truncated_list_warning() -> String {
    labels::asset_truncated_warning(&format::format_number_value(
        (pagination::LIST_PER_PAGE * pagination::LIST_MAX_PAGES)
            .to_f64()
            .unwrap_or(f64::MAX),
    ))
}

pub(crate) type BalanceSlot = Option<(Generation, Result<LoadedAssetBalances, String>)>;

// 配当は balances とは別の signal に書く。balances を更新すると
// ページ側の動的 view が作り直されてカードの開閉状態が失われるため、
// ここでは slot の世代確認だけを balances から非追跡で読み、
// 配当 signal だけを更新して子側の表示だけを差し替える。
pub(crate) fn apply_dividend_maps(
    balances: &RwSignal<BalanceSlot>,
    dividends: &RwSignal<DividendMaps>,
    generation: Generation,
    maps: DividendMaps,
) {
    let current = balances
        .with_untracked(|slot| matches!(slot, Some((cached, Ok(_))) if *cached == generation));
    if current {
        dividends.set(maps);
    }
}

pub(crate) async fn poll_dividend_maps(
    session: SessionStore,
    generation: Generation,
    codes: Vec<String>,
    balances: RwSignal<BalanceSlot>,
    dividends: RwSignal<DividendMaps>,
    data_ops: RwSignal<DataOps>,
    poll_rev: u64,
) {
    let is_current = move || {
        session.is_current(generation)
            && data_ops.with_untracked(|ops| ops.is_current_poll(poll_rev))
    };
    let mut budget = dividend_per_share::DividendPollBudget::new(codes.len());
    let fund_result = dividend_per_share::fetch_fund_distributions().await;
    if !is_current() {
        return;
    }
    if fund_result.as_ref().is_err_and(ApiError::is_unauthorized) {
        session.mark_unauthenticated();
        return;
    }
    let fund_failed = fund_result.is_err();
    let fund_distributions = fund_result.unwrap_or_default();
    if is_current() {
        dividends.update(|maps| {
            maps.fund_distributions = fund_distributions.total;
            maps.fund_by_name = fund_distributions.by_name.clone();
        });
    }
    let mut succeeded = false;
    while !codes.is_empty() {
        if !is_current() {
            break;
        }
        match dividend_per_share::fetch_dividend_batch(
            &codes,
            dividend_per_share::post_dividend_batch,
        )
        .await
        {
            Ok(batch) => {
                let (mut maps, has_pending) = dividend_per_share::dividend_maps_from_batch(&batch);
                maps.fund_distributions = fund_distributions.total;
                maps.fund_by_name = fund_distributions.by_name.clone();
                if is_current() {
                    apply_dividend_maps(&balances, &dividends, generation, maps);
                    succeeded = true;
                }
                if budget.finish_batch(has_pending) {
                    break;
                }
            }
            Err(error) => {
                if error.is_unauthorized() && is_current() {
                    session.mark_unauthenticated();
                    return;
                }
                if budget.finish_network_error() {
                    break;
                }
            }
        }
        dividend_per_share::wait_dividend_retry().await;
    }
    // 一度も応答が無いまま打ち切ったときは欠測として残す(取得中のままにしない)。
    // 途中で応答済みの値は消さない
    if !succeeded && is_current() {
        apply_dividend_maps(
            &balances,
            &dividends,
            generation,
            dividend_per_share::DividendMaps {
                responded: true,
                fund_distributions: fund_distributions.total,
                fund_by_name: fund_distributions.by_name.clone(),
                ..dividend_per_share::DividendMaps::default()
            },
        );
    }
    if is_current() {
        let failed = dividend_poll_failed(fund_failed, codes.is_empty(), succeeded);
        data_ops.update(|ops| ops.dividend_failed = failed);
    }
}

fn resolve_view(
    row: &AssetBalanceRow,
    lookup: RwSignal<AssetBalanceLookupStore>,
    generation: Generation,
) -> HoldingView {
    let resolved = lookup
        .with(|store| store.get(generation, row).cloned())
        .unwrap_or_else(|| row.clone());
    let mut view = holding_view(&resolved);
    // 詳細は保存済み行のレコード ID で開く。lookup の代替行の id ではなく外側の行の id を使う
    view.id = Some(row.id.to_string());
    view
}

/// 検索に依存しない全保有分の変換。検索語が変わっても再計算しないよう、
/// 呼び出し側は rows・lookup・世代だけに依存する Memo から読む
pub(crate) fn all_portfolio_views(
    rows: &[AssetBalanceRow],
    lookup: RwSignal<AssetBalanceLookupStore>,
    generation: Generation,
) -> Vec<HoldingView> {
    rows.iter()
        .map(|row| resolve_view(row, lookup, generation))
        .collect()
}

/// 絞り込み後の変換だけ。合計に使う全保有分は含まない
pub(crate) fn filtered_portfolio_views(
    rows: &[AssetBalanceRow],
    search: &crate::features::asset_balance::fund::AssetSearch,
    lookup: RwSignal<AssetBalanceLookupStore>,
    generation: Generation,
) -> Vec<HoldingView> {
    search::filter_asset_balances(rows, search)
        .into_iter()
        .map(|row| resolve_view(row, lookup, generation))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BalanceKind {
    Stock,
    Fund,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct DataOps {
    pub(crate) list_rev: u64,
    pub(crate) fund_list_rev: u64,
    pub(crate) poll_rev: u64,
    // 完了時に世代をまたいで減算されないよう、取得中の rev をそのまま持つ
    pub(crate) inflight: HashSet<u64>,
    pub(crate) refresh_error: Option<String>,
    pub(crate) dividend_failed: bool,
}

impl DataOps {
    pub(crate) fn begin_fetch(&mut self, kind: BalanceKind) {
        let rev = match kind {
            BalanceKind::Stock => &mut self.list_rev,
            BalanceKind::Fund => &mut self.fund_list_rev,
        };
        *rev += 1;
        self.inflight.insert(*rev);
        self.refresh_error = None;
    }

    pub(crate) fn end_fetch(&mut self, rev: u64) {
        self.inflight.remove(&rev);
    }

    pub(crate) const fn is_current(&self, kind: BalanceKind, rev: u64) -> bool {
        match kind {
            BalanceKind::Stock => self.list_rev == rev,
            BalanceKind::Fund => self.fund_list_rev == rev,
        }
    }

    pub(crate) const fn next_poll_rev(&mut self) {
        self.poll_rev += 1;
    }

    pub(crate) const fn is_current_poll(&self, rev: u64) -> bool {
        self.poll_rev == rev
    }

    pub(crate) fn list_fetch_in_flight(&self) -> bool {
        !self.inflight.is_empty()
    }

    pub(crate) const fn invalidate(&mut self) {
        self.list_rev += 1;
        self.fund_list_rev += 1;
        self.poll_rev += 1;
    }

    pub(crate) fn reset(&mut self) {
        self.invalidate();
        self.inflight.clear();
        self.refresh_error = None;
        self.dividend_failed = false;
    }
}

pub(crate) const fn dividend_poll_failed(
    fund_failed: bool,
    codes_empty: bool,
    stock_received: bool,
) -> bool {
    fund_failed || (!codes_empty && !stock_received)
}

pub(crate) fn has_current_balances(slot: &BalanceSlot, generation: Generation) -> bool {
    matches!(slot, Some((cached, _)) if *cached == generation)
}

// 取得成功時は lookup の seed と配当取得の開始までここでまとめて行う
pub(crate) fn load_asset_balances(
    session: SessionStore,
    generation: Generation,
    balances: RwSignal<BalanceSlot>,
    dividends: RwSignal<DividendMaps>,
    lookup: RwSignal<AssetBalanceLookupStore>,
    data_ops: RwSignal<DataOps>,
) {
    data_ops.update(|ops| ops.begin_fetch(BalanceKind::Stock));
    let rev = data_ops.with_untracked(|ops| ops.list_rev);
    leptos::task::spawn_local(async move {
        match fetch_asset_balances().await {
            Err(error) => {
                data_ops.update(|ops| ops.end_fetch(rev));
                if session.is_current(generation) {
                    apply_list_error(generation, rev, error.message(), balances, data_ops);
                }
            }
            Ok(loaded) => {
                data_ops.update(|ops| ops.end_fetch(rev));
                if !session.is_current(generation)
                    || !data_ops.with_untracked(|ops| ops.is_current(BalanceKind::Stock, rev))
                {
                    return;
                }
                let (codes, missing) =
                    apply_loaded_asset_balances(generation, loaded, balances, dividends, lookup);
                if !missing.is_empty() {
                    leptos::task::spawn_local(async move {
                        for code in missing {
                            if !session.is_current(generation)
                                || !data_ops
                                    .with_untracked(|ops| ops.is_current(BalanceKind::Stock, rev))
                            {
                                break;
                            }
                            if let Ok(rows) =
                                lookup::fetch_single_asset_balance(&ApiClient::read_client(), &code)
                                    .await
                            {
                                if !session.is_current(generation)
                                    || !data_ops.with_untracked(|ops| {
                                        ops.is_current(BalanceKind::Stock, rev)
                                    })
                                {
                                    break;
                                }
                                lookup.update(|store| {
                                    store.store_single(generation, &code, rows);
                                });
                            }
                        }
                    });
                }
                // ポーリング結果はマップ全体を置き換えるため、保存済み銘柄で取り直す
                let poll_codes = codes;
                data_ops.update(DataOps::next_poll_rev);
                let poll_rev = data_ops.with_untracked(|ops| ops.poll_rev);
                leptos::task::spawn_local(poll_dividend_maps(
                    session, generation, poll_codes, balances, dividends, data_ops, poll_rev,
                ));
            }
        }
    });
}

pub(crate) fn apply_list_error(
    generation: Generation,
    rev: u64,
    message: String,
    balances: RwSignal<BalanceSlot>,
    data_ops: RwSignal<DataOps>,
) {
    if !data_ops.with_untracked(|ops| ops.is_current(BalanceKind::Stock, rev)) {
        return;
    }
    // キャッシュ済みの行は残し、エラーだけを出す(キャッシュ済みデータとエラーは別々に扱う)
    set_slot_error(balances, generation, message, data_ops);
}

fn set_slot_error<T, S>(
    slot: RwSignal<LoadedSlotValue<T, S>>,
    generation: Generation,
    message: String,
    data_ops: RwSignal<DataOps>,
) where
    T: Send + Sync + 'static,
    S: Send + Sync + 'static,
{
    let has_cached =
        slot.with_untracked(|slot| matches!(slot, Some((cached, Ok(_))) if *cached == generation));
    if has_cached {
        data_ops.update(|ops| ops.refresh_error = Some(message));
    } else {
        slot.set(Some((generation, Err(message))));
    }
}

pub(crate) fn apply_loaded_asset_balances(
    generation: Generation,
    loaded: LoadedAssetBalances,
    balances: RwSignal<BalanceSlot>,
    dividends: RwSignal<DividendMaps>,
    lookup: RwSignal<AssetBalanceLookupStore>,
) -> (Vec<String>, Vec<String>) {
    // 同一世代の置換では or_insert では古い値が残るため seed 前に必ず消す
    lookup.update(|store| {
        store.clear();
        store.seed(generation, &loaded.rows);
    });
    let codes = dividend_per_share::sorted_codes(&loaded.rows);
    dividends.set(DividendMaps::default());
    balances.set(Some((generation, Ok(loaded))));
    let missing: Vec<String> = codes
        .iter()
        .filter(|code| lookup.with_untracked(|store| store.needs_fetch(generation, code, true)))
        .cloned()
        .collect();
    (codes, missing)
}

#[cfg(test)]
mod tests;
