use super::{BalanceSlot, DataOps, FundSlot, LoadedAssetBalances, LoadedFundBalances};
use crate::features::dividend_per_share::DividendMaps;
use crate::session::{Generation, SessionStore};
use crate::support::csv_flow;
use crate::support::csv_flow::CsvTabState;
use leptos::prelude::*;

// 一覧キャッシュと同じく世代で区切り、ログアウト・ユーザー切替で自動的に無効化する
#[derive(Clone, Copy)]
pub(crate) struct AssetBalanceCsvStore {
    session: SessionStore,
    pub(crate) balances: RwSignal<BalanceSlot>,
    pub(crate) funds: RwSignal<FundSlot>,
    dividends: RwSignal<DividendMaps>,
    pub(crate) csv: RwSignal<csv_flow::CsvSlot>,
    pub(crate) csv_fund: RwSignal<csv_flow::CsvSlot>,
    pub(crate) data_ops: RwSignal<DataOps>,
}

impl AssetBalanceCsvStore {
    pub(crate) fn new(
        session: SessionStore,
        balances: RwSignal<BalanceSlot>,
        funds: RwSignal<FundSlot>,
        dividends: RwSignal<DividendMaps>,
        data_ops: RwSignal<DataOps>,
    ) -> Self {
        Self {
            session,
            balances,
            funds,
            dividends,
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

    pub(crate) fn clear_stocks(&self, generation: Generation) {
        self.data_ops.update(|ops| {
            ops.list_rev += 1;
            ops.next_poll_rev();
            ops.dividend_failed = false;
        });
        self.balances.set(Some((
            generation,
            Ok(LoadedAssetBalances {
                rows: Vec::new(),
                total: 0,
                summary: None,
                truncated: false,
            }),
        )));
        self.dividends.set(DividendMaps::default());
    }

    pub(crate) fn clear_funds(&self, generation: Generation) {
        self.data_ops.update(|ops| ops.fund_list_rev += 1);
        self.funds.set(Some((
            generation,
            Ok(LoadedFundBalances {
                rows: Vec::new(),
                total: 0,
                summary: None,
                truncated: false,
            }),
        )));
    }
}

#[cfg(test)]
mod tests;
