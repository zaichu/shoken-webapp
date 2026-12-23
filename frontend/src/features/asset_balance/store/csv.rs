use super::{
    BalanceSlot, DataOps, FundSlot, LoadedAssetBalances, LoadedFundBalances, LoadedRows,
    LoadedSlotValue, load_fund_balances, truncated_list_warning,
};
use crate::api::ApiError;
use crate::api::dto::AssetBalanceSummary;
use crate::features::asset_balance::csv::{self, AssetBalanceRow};
use crate::features::asset_balance::fund::FundBalanceRow;
use crate::features::asset_balance::lookup::AssetBalanceLookupStore;
use crate::features::dividend_per_share::DividendMaps;
use crate::session::{Generation, SessionStore};
use crate::support::csv_flow;
use crate::support::csv_flow::CsvTabState;
use crate::ui::format;
use leptos::prelude::*;

// 一覧キャッシュと同じく世代で区切り、ログアウト・ユーザー切替で自動的に無効化する
#[derive(Clone, Copy)]
pub(crate) struct AssetBalanceCsvStore {
    session: SessionStore,
    pub(crate) balances: RwSignal<BalanceSlot>,
    pub(crate) funds: RwSignal<FundSlot>,
    dividends: RwSignal<DividendMaps>,
    lookup: RwSignal<AssetBalanceLookupStore>,
    pub(crate) csv: RwSignal<csv_flow::CsvSlot>,
    pub(crate) csv_fund: RwSignal<csv_flow::CsvSlot>,
    pub(crate) data_ops: RwSignal<DataOps>,
}

fn min_max_dates(dates: impl Iterator<Item = String>) -> Option<(String, String)> {
    let dates: Vec<String> = dates.collect();
    let min = dates.iter().min()?;
    let max = dates.iter().max()?;
    Some((
        format::format_price_date(min),
        format::format_price_date(max),
    ))
}

impl AssetBalanceCsvStore {
    fn loaded_total<T: Send + Sync + 'static, S: Send + Sync + 'static>(
        &self,
        slot: RwSignal<LoadedSlotValue<T, S>>,
    ) -> usize {
        let generation = self.session.generation.get();
        slot.with(|slot| {
            slot.as_ref()
                .filter(|(cached, _)| *cached == generation)
                .and_then(|(_, result)| result.as_ref().ok())
                .map_or_default(|loaded| loaded.total)
        })
    }

    // 削除ページで保存済み全件数を確かめてから実行するため、件数が確定しているかを返す。
    // 一覧の取り直し中・取り直し失敗時は古い件数を未確定として扱う
    fn loaded_ready<T: Send + Sync + 'static, S: Send + Sync + 'static>(
        &self,
        slot: RwSignal<LoadedSlotValue<T, S>>,
    ) -> bool {
        let fetch_unresolved = self
            .data_ops
            .with(|ops| ops.list_fetch_in_flight() || ops.refresh_error.is_some());
        let generation = self.session.generation.get();
        !fetch_unresolved
            && slot.with(|slot| {
                slot.as_ref()
                    .is_some_and(|(cached, result)| *cached == generation && result.is_ok())
            })
    }

    // 件数が確定できない理由(一覧取得・取り直しの失敗)を削除ページに出す
    fn loaded_error<T: Send + Sync + 'static, S: Send + Sync + 'static>(
        &self,
        slot: RwSignal<LoadedSlotValue<T, S>>,
    ) -> Option<String> {
        let generation = self.session.generation.get();
        slot.with(|slot| super::list_error(generation, slot))
            .or_else(|| self.data_ops.with(|ops| ops.refresh_error.clone()))
    }

    pub(crate) fn new(
        session: SessionStore,
        balances: RwSignal<BalanceSlot>,
        funds: RwSignal<FundSlot>,
        dividends: RwSignal<DividendMaps>,
        lookup: RwSignal<AssetBalanceLookupStore>,
        data_ops: RwSignal<DataOps>,
    ) -> Self {
        Self {
            session,
            balances,
            funds,
            dividends,
            lookup,
            csv: RwSignal::new(None),
            csv_fund: RwSignal::new(None),
            data_ops,
        }
    }

    // 共通 CSV UI が読むのはメタ情報だけ
    pub(crate) fn csv_meta(&self) -> CsvTabState {
        let generation = self.session.generation.get();
        self.csv.with(|slot| csv_flow::csv_meta(slot, generation))
    }

    pub(crate) fn fund_csv_meta(&self) -> CsvTabState {
        let generation = self.session.generation.get();
        self.csv_fund
            .with(|slot| csv_flow::csv_meta(slot, generation))
    }

    // 削除件数は DB 側の total を使う
    pub(crate) fn db_count(&self) -> usize {
        self.loaded_total(self.balances)
    }

    pub(crate) fn saved_count_ready(&self) -> bool {
        self.loaded_ready(self.balances)
    }

    pub(crate) fn saved_count_error(&self) -> Option<String> {
        self.loaded_error(self.balances)
    }

    pub(crate) fn list_loading(&self) -> bool {
        self.slot_loading(self.balances)
    }

    pub(crate) fn fund_list_loading(&self) -> bool {
        self.slot_loading(self.funds)
    }

    fn slot_loading<T: Send + Sync + 'static, S: Send + Sync + 'static>(
        &self,
        slot: RwSignal<LoadedSlotValue<T, S>>,
    ) -> bool {
        let generation = self.session.generation.get();
        self.session.user.get().is_some()
            && (self.data_ops.with(|ops| !ops.inflight.is_empty())
                || slot.with(|slot| {
                    slot.as_ref()
                        .is_none_or(|(cached, _)| *cached != generation)
                }))
    }

    // ---- 投資信託の保存済み件数(削除カード用) ----

    pub(crate) fn fund_db_count(&self) -> usize {
        self.loaded_total(self.funds)
    }

    pub(crate) fn fund_saved_count_ready(&self) -> bool {
        self.loaded_ready(self.funds)
    }

    pub(crate) fn fund_saved_count_error(&self) -> Option<String> {
        self.loaded_error(self.funds)
    }

    /// 投資信託の基準日範囲(price_as_of)
    pub(crate) fn fund_date_range(&self) -> Option<(String, String)> {
        self.loaded_date_range(self.funds, |loaded| {
            loaded
                .rows
                .iter()
                .map(|row| row.price_as_of.clone())
                .collect()
        })
    }

    /// 削除件数の再取得(投資信託側)
    pub(crate) fn refresh_fund_for_delete(&self) {
        let store = *self;
        self.refresh_in(
            |ops| ops.fund_list_rev += 1,
            |generation| load_fund_balances(store.session, generation, store.funds, store.data_ops),
        );
    }

    /// 保存済みデータの基準日範囲(最小・最大)。取得済み行から算出し、未取得なら None
    pub(crate) fn date_range(&self) -> Option<(String, String)> {
        self.loaded_date_range(self.balances, |loaded| {
            loaded
                .rows
                .iter()
                .filter_map(|row| row.price_as_of.as_deref().map(str::to_string))
                .collect()
        })
    }

    fn loaded_date_range<T, S>(
        &self,
        slot: RwSignal<LoadedSlotValue<T, S>>,
        dates_of: impl FnOnce(&LoadedRows<T, S>) -> Vec<String>,
    ) -> Option<(String, String)>
    where
        T: Send + Sync + 'static,
        S: Send + Sync + 'static,
    {
        let generation = self.session.generation.get();
        slot.with(|slot| {
            slot.as_ref()
                .filter(|(cached, _)| *cached == generation)
                .and_then(|(_, result)| result.as_ref().ok())
                .and_then(|loaded| min_max_dates(dates_of(loaded).into_iter()))
        })
    }

    /// 削除件数の再取得を要求する(件数取得失敗時の再読み込み用)
    pub(crate) fn refresh_for_delete(&self) {
        let store = *self;
        self.refresh_in(
            |ops| ops.list_rev += 1,
            |generation| {
                crate::features::asset_balance::store::load_asset_balances(
                    store.session,
                    generation,
                    store.balances,
                    store.dividends,
                    store.lookup,
                    store.data_ops,
                );
            },
        );
    }

    fn refresh_in(&self, bump_rev: impl FnOnce(&mut DataOps), reload: impl FnOnce(Generation)) {
        let Some(generation) = self.current_generation() else {
            return;
        };
        self.data_ops.update(bump_rev);
        reload(generation);
    }

    fn current_generation(&self) -> Option<Generation> {
        self.session.user.get_untracked()?;
        Some(self.session.generation.get_untracked())
    }

    pub(crate) fn update_csv(&self, generation: Generation, update: impl FnOnce(&mut CsvTabState)) {
        Self::update_csv_in(self.csv, generation, update);
    }

    pub(crate) fn update_csv_fund(
        &self,
        generation: Generation,
        update: impl FnOnce(&mut CsvTabState),
    ) {
        Self::update_csv_in(self.csv_fund, generation, update);
    }

    fn update_csv_in(
        slot: RwSignal<csv_flow::CsvSlot>,
        generation: Generation,
        update: impl FnOnce(&mut CsvTabState),
    ) {
        slot.update(|slot| update(csv_flow::csv_state_mut(slot, generation)));
    }

    // ---- 投資信託の全件削除(保存済みカードから呼ぶ) ----

    pub(crate) fn fund_open_delete_confirm(&self) {
        self.with_current_generation(|generation| {
            self.update_csv_fund(
                generation,
                crate::support::csv_flow::CsvTabState::open_delete_confirm,
            );
        });
    }

    fn with_current_generation(&self, f: impl FnOnce(Generation)) {
        if let Some(generation) = self.current_generation() {
            f(generation);
        }
    }

    pub(crate) fn fund_confirm_delete_all(&self) {
        self.confirm_delete_all_in(
            || self.try_begin_fund_delete(),
            crate::features::asset_balance::fund::FUND_LIST_PATH,
            Self::apply_fund_delete_result,
        );
    }

    fn confirm_delete_all_in(
        &self,
        begin: impl FnOnce() -> Option<Generation>,
        path: &'static str,
        apply: fn(&Self, Generation, Result<(), ApiError>),
    ) {
        let Some(generation) = begin() else {
            return;
        };
        let store = *self;
        leptos::task::spawn_local(async move {
            let result = crate::support::csv_flow::delete_all(path).await;
            apply(&store, generation, result);
        });
    }

    fn try_begin_fund_delete(&self) -> Option<Generation> {
        self.try_begin_delete_in(self.csv_fund, |ops| ops.fund_list_rev += 1)
    }

    fn try_begin_delete_in(
        &self,
        slot: RwSignal<csv_flow::CsvSlot>,
        bump_rev: impl FnOnce(&mut DataOps),
    ) -> Option<Generation> {
        let generation = self.current_generation()?;
        let mut started = false;
        slot.update(|slot| {
            started = csv_flow::csv_state_mut(slot, generation).begin_delete();
        });
        if started {
            // 先に走った一覧取得の遅れ結果が削除後の一覧を復活させないよう無効化する
            self.data_ops.update(bump_rev);
        }
        started.then_some(generation)
    }

    fn apply_delete_in(
        &self,
        slot: RwSignal<csv_flow::CsvSlot>,
        generation: Generation,
        result: Result<(), ApiError>,
        refresh: fn(&Self),
        on_deleted: impl FnOnce(&Self),
    ) {
        if !self.session.is_current(generation) {
            return;
        }
        match result {
            Ok(()) => {
                slot.update(|slot| {
                    csv_flow::csv_state_mut(slot, generation).set_delete_result(Ok(()));
                });
                // 削除確定後に届く一覧取得・配当ポーリングの遅れ結果を捨てる
                self.data_ops.update(DataOps::invalidate);
                on_deleted(self);
            }
            Err(error) => {
                let uncertain = error.is_retryable();
                slot.update(|slot| {
                    csv_flow::csv_state_mut(slot, generation).set_delete_result(Err(error));
                });
                if uncertain {
                    refresh(self);
                }
            }
        }
    }

    pub(crate) fn apply_fund_delete_result(
        &self,
        generation: Generation,
        result: Result<(), ApiError>,
    ) {
        self.apply_delete_in(
            self.csv_fund,
            generation,
            result,
            Self::refresh_fund_for_delete,
            |store| {
                store.funds.set(Some((
                    generation,
                    Ok(LoadedFundBalances {
                        rows: Vec::new(),
                        total: 0,
                        summary: None,
                        truncated: false,
                    }),
                )));
            },
        );
    }

    pub(crate) fn open_delete_confirm(&self) {
        self.with_current_generation(|generation| {
            self.update_csv(
                generation,
                crate::support::csv_flow::CsvTabState::open_delete_confirm,
            );
        });
    }

    pub(crate) fn confirm_delete_all(&self) {
        self.confirm_delete_all_in(
            || self.try_begin_delete(),
            csv::LIST_PATH,
            Self::apply_delete_result,
        );
    }

    pub(crate) fn try_begin_delete(&self) -> Option<Generation> {
        self.try_begin_delete_in(self.csv, |ops| ops.list_rev += 1)
    }

    pub(crate) fn apply_delete_result(&self, generation: Generation, result: Result<(), ApiError>) {
        self.apply_delete_in(
            self.csv,
            generation,
            result,
            Self::refresh_for_delete,
            |store| {
                // DELETE 成功後は DB が空なので、未取得でも空を確定して読み込み表示を残さない
                store.balances.set(Some((
                    generation,
                    Ok(LoadedAssetBalances {
                        rows: Vec::new(),
                        total: 0,
                        summary: None,
                        truncated: false,
                    }),
                )));
                store.dividends.set(DividendMaps::default());
                store
                    .lookup
                    .update(super::super::lookup::AssetBalanceLookupStore::clear);
            },
        );
    }
}

#[derive(Clone)]
pub(crate) struct ResolvedRows<R, S> {
    pub(crate) rows: Vec<R>,
    pub(crate) warning: Option<String>,
    /// 取得上限超過で行が欠けるときの API 集計。行が揃う通常時は None
    pub(crate) fallback_totals: Option<S>,
}

pub(crate) type ResolvedFundBalance =
    ResolvedRows<FundBalanceRow, crate::api::dto::FundBalanceSummary>;
pub(crate) type ResolvedAssetBalance = ResolvedRows<AssetBalanceRow, AssetBalanceSummary>;

fn resolve_balance<T: Clone, S: Clone>(
    generation: Generation,
    slot: &LoadedSlotValue<T, S>,
) -> Option<ResolvedRows<T, S>> {
    let (_, result) = slot.as_ref().filter(|(cached, _)| *cached == generation)?;
    Some(result.as_ref().ok().map_or_else(
        || ResolvedRows {
            rows: Vec::new(),
            warning: None,
            fallback_totals: None,
        },
        |loaded| ResolvedRows {
            rows: loaded.rows.clone(),
            warning: loaded.truncated.then(truncated_list_warning),
            fallback_totals: if loaded.truncated {
                loaded.summary.clone()
            } else {
                None
            },
        },
    ))
}

pub(crate) fn resolve_fund_balance(
    generation: Generation,
    slot: &FundSlot,
) -> Option<ResolvedFundBalance> {
    resolve_balance(generation, slot)
}

pub(crate) fn resolve_asset_balance(
    generation: Generation,
    slot: &BalanceSlot,
) -> Option<ResolvedAssetBalance> {
    resolve_balance(generation, slot)
}

#[cfg(test)]
mod tests;
