use super::holdings::{self, HoldingView};
use crate::api::ApiError;
use crate::api::dto::{AssetBalance, AssetBalanceSummary, FundBalance, FundBalanceSummary};
use crate::features::asset_balance::csv::AssetBalanceRow;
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
use shared::value::RecordId;
use std::collections::{HashMap, HashSet};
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

    const ID: fn(&Self) -> &RecordId = |row| &row.id;
    const PATH: &'static str = super::csv::LIST_PATH;
}

/// 投資信託残高一覧のエンドポイント。
impl ListEndpoint for FundBalance {
    type Row = Self;
    type Summary = FundBalanceSummary;

    const ID: fn(&Self) -> &RecordId = |row| &row.id;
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

pub(crate) type FundSlot = Option<(Generation, Result<LoadedFundBalances, String>)>;

pub(crate) type LoadedSlotValue<T, S> = Option<(Generation, Result<LoadedRows<T, S>, String>)>;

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

pub(crate) fn all_portfolio_views(rows: &[AssetBalanceRow]) -> Vec<HoldingView> {
    rows.iter().map(holdings::holding_view).collect()
}

pub(crate) fn filtered_portfolio_views(
    rows: &[AssetBalanceRow],
    search: &crate::features::asset_balance::fund::AssetSearch,
) -> Vec<HoldingView> {
    search::filter_asset_balances(rows, search)
        .into_iter()
        .map(holdings::holding_view)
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
    pub(crate) refresh_errors: HashMap<BalanceKind, String>,
    pub(crate) dividend_failed: bool,
}

impl DataOps {
    pub(crate) fn refresh_error(&self) -> Option<String> {
        self.refresh_errors
            .get(&BalanceKind::Stock)
            .or_else(|| self.refresh_errors.get(&BalanceKind::Fund))
            .cloned()
    }

    pub(crate) fn begin_fetch(&mut self, kind: BalanceKind) {
        let rev = match kind {
            BalanceKind::Stock => &mut self.list_rev,
            BalanceKind::Fund => &mut self.fund_list_rev,
        };
        *rev += 1;
        self.inflight.insert((kind, *rev));
        self.refresh_errors.remove(&kind);
    }

    pub(crate) fn end_fetch(&mut self, kind: BalanceKind, rev: u64) {
        self.inflight.remove(&(kind, rev));
    }

    const fn revision(&self, kind: BalanceKind) -> u64 {
        match kind {
            BalanceKind::Stock => self.list_rev,
            BalanceKind::Fund => self.fund_list_rev,
        }
    }

    pub(crate) const fn is_current(&self, kind: BalanceKind, rev: u64) -> bool {
        self.revision(kind) == rev
    }

    pub(crate) const fn next_poll_rev(&mut self) {
        self.poll_rev += 1;
    }

    pub(crate) const fn is_current_poll(&self, rev: u64) -> bool {
        self.poll_rev == rev
    }

    /// 結果が一覧に反映される取得が飛んでいるか。削除などで無効になった取得は数えない
    pub(crate) fn is_fetching(&self, kind: BalanceKind) -> bool {
        self.inflight.contains(&(kind, self.revision(kind)))
    }

    #[cfg(test)]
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
        self.refresh_errors.clear();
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BalancePage {
    Home,
    Assets,
}

#[derive(Clone, Copy)]
pub(crate) struct Holdings {
    pub(crate) balances: RwSignal<BalanceSlot>,
    pub(crate) funds: RwSignal<FundSlot>,
    pub(crate) dividends: RwSignal<DividendMaps>,
    pub(crate) data_ops: RwSignal<DataOps>,
    page: StoredValue<BalancePage>,
}

impl Default for Holdings {
    fn default() -> Self {
        Self {
            balances: RwSignal::new(None),
            funds: RwSignal::new(None),
            dividends: RwSignal::new(DividendMaps::default()),
            data_ops: RwSignal::new(DataOps::default()),
            page: StoredValue::new(BalancePage::Assets),
        }
    }
}

impl Holdings {
    pub(crate) fn failed(&self, generation: Generation, kind: BalanceKind) -> bool {
        let error = match kind {
            BalanceKind::Stock => self
                .balances
                .with(|slot| self::list_error(generation, slot)),
            BalanceKind::Fund => self.funds.with(|slot| self::list_error(generation, slot)),
        };
        error.is_some()
            || self
                .data_ops
                .with(|ops| ops.refresh_errors.contains_key(&kind))
    }

    pub(crate) fn reset(&self) {
        self.data_ops.update(DataOps::reset);
        self.balances.set(None);
        self.funds.set(None);
        self.dividends.set(DividendMaps::default());
    }

    pub(crate) fn invalidate_stocks(&self) {
        self.data_ops.update(|ops| {
            ops.list_rev += 1;
            ops.refresh_errors.remove(&BalanceKind::Stock);
            ops.next_poll_rev();
            ops.dividend_failed = false;
        });
        self.balances.set(None);
        self.dividends.set(DividendMaps::default());
    }

    pub(crate) fn invalidate_funds(&self) {
        self.data_ops.update(|ops| {
            ops.fund_list_rev += 1;
            ops.refresh_errors.remove(&BalanceKind::Fund);
        });
        self.funds.set(None);
    }

    pub(crate) fn watch_missing(self, session: SessionStore, page: BalancePage) {
        // 一覧取得中に画面を移った場合も、移動先の配当処理だけを動かす。
        self.page.set_value(page);
        Effect::new(move |_| {
            if session.user.get().is_none() {
                return;
            }
            let generation = session.generation.get();
            if !self
                .balances
                .with(|slot| self::has_current_balances(slot, generation))
            {
                self.refresh(session, BalanceKind::Stock);
            }
            if !self
                .funds
                .with(|slot| matches!(slot, Some((cached, _)) if *cached == generation))
            {
                self.refresh(session, BalanceKind::Fund);
            }
        });
    }

    pub(crate) fn refresh(self, session: SessionStore, kind: BalanceKind) {
        if session.user.get_untracked().is_none()
            || self.data_ops.with_untracked(|ops| ops.is_fetching(kind))
        {
            return;
        }
        let generation = session.generation.get_untracked();
        self.data_ops.update(|ops| ops.begin_fetch(kind));
        let rev = self.data_ops.with_untracked(|ops| ops.revision(kind));
        leptos::task::spawn_local(async move {
            match kind {
                BalanceKind::Stock => {
                    let result = self::fetch_loaded::<AssetBalance>().await;
                    if let Some(loaded) =
                        self.finish(session, generation, kind, rev, self.balances, result)
                    {
                        let codes = self::apply_loaded_asset_balances(
                            generation,
                            loaded,
                            self.balances,
                            self.dividends,
                        );
                        self.data_ops.update(DataOps::next_poll_rev);
                        if self.page.get_value() == BalancePage::Assets {
                            let poll_rev = self.data_ops.with_untracked(|ops| ops.poll_rev);
                            self::poll_dividend_maps(
                                session,
                                generation,
                                codes,
                                self.balances,
                                self.dividends,
                                self.data_ops,
                                poll_rev,
                            )
                            .await;
                        }
                    }
                }
                BalanceKind::Fund => {
                    let result = self::fetch_loaded::<FundBalance>().await;
                    if let Some(loaded) =
                        self.finish(session, generation, kind, rev, self.funds, result)
                    {
                        self.funds.set(Some((generation, Ok(loaded))));
                    }
                }
            }
        });
    }

    fn finish<T: Send + Sync + 'static, S: Send + Sync + 'static>(
        self,
        session: SessionStore,
        generation: Generation,
        kind: BalanceKind,
        rev: u64,
        slot: RwSignal<LoadedSlotValue<T, S>>,
        result: Result<LoadedRows<T, S>, ApiError>,
    ) -> Option<LoadedRows<T, S>> {
        self.data_ops.update(|ops| ops.end_fetch(kind, rev));
        if !session.is_current(generation)
            || !self
                .data_ops
                .with_untracked(|ops| ops.is_current(kind, rev))
        {
            return None;
        }
        match result {
            Ok(loaded) => Some(loaded),
            Err(error) => {
                if error.is_unauthorized() && self.page.get_value() == BalancePage::Home {
                    session.mark_unauthenticated();
                } else {
                    self::set_slot_error(slot, generation, error.message(), self.data_ops, kind);
                }
                None
            }
        }
    }
}

fn set_slot_error<T, S>(
    slot: RwSignal<LoadedSlotValue<T, S>>,
    generation: Generation,
    message: String,
    data_ops: RwSignal<DataOps>,
    kind: BalanceKind,
) where
    T: Send + Sync + 'static,
    S: Send + Sync + 'static,
{
    let has_cached =
        slot.with_untracked(|slot| matches!(slot, Some((cached, Ok(_))) if *cached == generation));
    if has_cached {
        data_ops.update(|ops| {
            ops.refresh_errors.insert(kind, message);
        });
    } else {
        slot.set(Some((generation, Err(message))));
    }
}

pub(crate) fn apply_loaded_asset_balances(
    generation: Generation,
    loaded: LoadedAssetBalances,
    balances: RwSignal<BalanceSlot>,
    dividends: RwSignal<DividendMaps>,
) -> Vec<String> {
    let codes = dividend_per_share::sorted_codes(&loaded.rows);
    dividends.set(DividendMaps::default());
    balances.set(Some((generation, Ok(loaded))));
    codes
}

#[cfg(test)]
mod tests;
