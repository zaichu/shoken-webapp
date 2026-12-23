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
use std::ops::ControlFlow;

#[derive(Clone, Debug)]
pub(crate) struct LoadedRows<T, S> {
    pub(crate) rows: Vec<T>,
    // API の total。実際に取得できた行数(rows.len)とは一致しないことがある
    pub(crate) total: usize,
    // 取得上限超過で行が欠けるときの合計フォールバック用。行が揃う通常時は使わない
    pub(crate) summary: Option<S>,
    pub(crate) truncated: bool,
}

#[derive(Clone)]
pub(crate) struct ResolvedRows<R, S> {
    pub(crate) rows: Vec<R>,
    pub(crate) warning: Option<String>,
    /// 取得上限超過で行が欠けるときの API 集計。行が揃う通常時は None
    pub(crate) fallback_totals: Option<S>,
}

pub(crate) type ResolvedFundBalance = ResolvedRows<FundBalance, FundBalanceSummary>;
pub(crate) type ResolvedAssetBalance = ResolvedRows<AssetBalanceRow, AssetBalanceSummary>;

fn resolve_balance<T: Clone, S: Clone>(
    generation: Generation,
    slot: &LoadedSlotValue<T, S>,
) -> Option<ResolvedRows<T, S>> {
    let (_, result) = slot.as_ref().filter(|(cached, _)| *cached == generation)?;
    let loaded = result.as_ref().ok()?;
    Some(ResolvedRows {
        rows: loaded.rows.clone(),
        warning: loaded.truncated.then(self::truncated_list_warning),
        fallback_totals: loaded.truncated.then(|| loaded.summary.clone()).flatten(),
    })
}

pub(crate) fn resolve_fund_balance(
    generation: Generation,
    slot: &FundSlot,
) -> Option<ResolvedFundBalance> {
    self::resolve_balance(generation, slot)
}

pub(crate) fn resolve_asset_balance(
    generation: Generation,
    slot: &BalanceSlot,
) -> Option<ResolvedAssetBalance> {
    self::resolve_balance(generation, slot)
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
                data_ops.update(|ops| ops.end_fetch(BalanceKind::Fund, rev));
                if session.is_current(generation)
                    && data_ops.with_untracked(|ops| ops.is_current(BalanceKind::Fund, rev))
                {
                    set_slot_error(funds, generation, error.message(), data_ops);
                }
            }
            Ok(loaded) => {
                data_ops.update(|ops| ops.end_fetch(BalanceKind::Fund, rev));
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
    let result = dividend_per_share::poll_dividends(
        &codes,
        is_current,
        |_| {},
        |maps| {
            if is_current() {
                apply_dividend_maps(&balances, &dividends, generation, maps);
                ControlFlow::Continue(true)
            } else {
                ControlFlow::Continue(false)
            }
        },
    )
    .await;
    let result = match result {
        Ok(Some(result)) => result,
        Ok(None) => return,
        Err(_) => {
            session.mark_unauthenticated();
            return;
        }
    };
    if !result.stock_received && is_current() {
        apply_dividend_maps(
            &balances,
            &dividends,
            generation,
            dividend_per_share::DividendMaps {
                responded: true,
                fund_distributions: result.fund_distributions,
                ..dividend_per_share::DividendMaps::default()
            },
        );
    }
    if is_current() {
        data_ops.update(|ops| ops.dividend_failed = result.failed);
    }
}

fn resolve_row(
    row: &AssetBalanceRow,
    lookup: RwSignal<AssetBalanceLookupStore>,
    generation: Generation,
) -> AssetBalanceRow {
    lookup
        .with(|store| store.get(generation, row).cloned())
        .unwrap_or_else(|| row.clone())
}

fn resolve_view(
    row: &AssetBalanceRow,
    lookup: RwSignal<AssetBalanceLookupStore>,
    generation: Generation,
) -> HoldingView {
    let mut view = holding_view(&resolve_row(row, lookup, generation));
    // 詳細は保存済み行のレコード ID で開く。lookup の代替行の id ではなく外側の行の id を使う
    view.id = Some(row.id.to_string());
    view
}

/// 合計用の行。一覧の行と同じ値を足すため、lookup の代替行に置き換える
pub(crate) fn resolved_rows<'a>(
    rows: impl IntoIterator<Item = &'a AssetBalanceRow>,
    lookup: RwSignal<AssetBalanceLookupStore>,
    generation: Generation,
) -> Vec<AssetBalanceRow> {
    rows.into_iter()
        .map(|row| resolve_row(row, lookup, generation))
        .collect()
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    pub(crate) inflight: HashSet<(BalanceKind, u64)>,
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
        self.inflight.insert((kind, *rev));
        self.refresh_error = None;
    }

    pub(crate) fn end_fetch(&mut self, kind: BalanceKind, rev: u64) {
        self.inflight.remove(&(kind, rev));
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

    /// 結果が一覧に反映される取得が飛んでいるか。削除などで無効になった取得は数えない
    pub(crate) fn is_fetching(&self, kind: BalanceKind) -> bool {
        self.inflight
            .iter()
            .any(|(fetching, rev)| *fetching == kind && self.is_current(kind, *rev))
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

/// 今の世代の取得が失敗したときのメッセージ。未取得や読み込めた一覧とは区別する
pub(crate) fn list_error<T, S>(
    generation: Generation,
    slot: &LoadedSlotValue<T, S>,
) -> Option<String> {
    match slot {
        Some((cached, Err(message))) if *cached == generation => Some(message.clone()),
        _ => None,
    }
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
                data_ops.update(|ops| ops.end_fetch(BalanceKind::Stock, rev));
                if session.is_current(generation) {
                    apply_list_error(generation, rev, error.message(), balances, data_ops);
                }
            }
            Ok(loaded) => {
                data_ops.update(|ops| ops.end_fetch(BalanceKind::Stock, rev));
                if !session.is_current(generation)
                    || !data_ops.with_untracked(|ops| ops.is_current(BalanceKind::Stock, rev))
                {
                    return;
                }
                let (codes, missing) =
                    apply_loaded_asset_balances(generation, loaded, balances, dividends, lookup);
                if !missing.is_empty() {
                    leptos::task::spawn_local(async move {
                        if !session.is_current(generation)
                            || !data_ops
                                .with_untracked(|ops| ops.is_current(BalanceKind::Stock, rev))
                        {
                            return;
                        }
                        if let Ok(rows) =
                            lookup::fetch_many_asset_balances(&ApiClient::read_client(), &missing)
                                .await
                        {
                            if !session.is_current(generation)
                                || !data_ops
                                    .with_untracked(|ops| ops.is_current(BalanceKind::Stock, rev))
                            {
                                return;
                            }
                            lookup.update(|store| {
                                store.store_many(generation, &missing, &rows);
                            });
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
