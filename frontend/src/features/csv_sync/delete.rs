use super::{CsvKind, CsvKindExt, CsvSyncStore};
use crate::api::ApiError;
use crate::session::Generation;
use crate::support::csv_flow;
use crate::support::csv_flow::CsvTabState;
use leptos::prelude::*;
use shared::csv_kind_stats::CsvKindStat;

impl CsvSyncStore {
    fn update_csv(
        &self,
        kind: CsvKind,
        generation: Generation,
        update: impl FnOnce(&mut CsvTabState),
    ) {
        if let Some(tab) = kind.receipts_tab() {
            if let Some((_, store)) = self.pages.receipts.get_untracked() {
                store.update_csv_state(generation, tab, update);
            }
        } else if let Some((_, state)) = self.pages.asset_balance.get_untracked() {
            if kind == CsvKind::AssetBalance {
                state.csv.update_csv(generation, update);
            } else {
                state.csv.update_csv_fund(generation, update);
            }
        }
    }

    pub(crate) fn prepare_delete(&self, kind: CsvKind) -> Option<Generation> {
        self.session.user.get_untracked()?;
        if self.importing(kind) || self.deleting(&[kind]) {
            return None;
        }
        let generation = self.session.generation.get_untracked();
        self.update_csv(kind, generation, CsvTabState::open_delete_confirm);
        Some(generation)
    }

    pub(crate) fn confirm_delete(&self, kind: CsvKind, generation: Generation, stat: &CsvKindStat) {
        if stat.kind != kind.key()
            || stat.count <= 0
            || !self.session.is_current(generation)
            || self.session.user.get_untracked().is_none()
            || self.importing(kind)
        {
            return;
        }
        let Some(path) = super::def(kind)
            .count_path
            .or_else(|| kind.receipts_tab().map(super::ReceiptsTab::list_path))
        else {
            return;
        };
        let mut started = false;
        self.update_csv(kind, generation, |state| started = state.begin_delete());
        if !started {
            return;
        }
        let store = *self;
        leptos::task::spawn_local(async move {
            if store.session.is_current(generation) {
                let result = csv_flow::delete_all(path).await;
                store.finish_delete(kind, generation, result);
            }
        });
    }

    fn finish_delete(&self, kind: CsvKind, generation: Generation, result: Result<(), ApiError>) {
        if !self.session.is_current(generation) {
            return;
        }
        match &result {
            Ok(()) => {
                if let Some(tab) = kind.receipts_tab() {
                    if let Some((_, store)) = self.pages.receipts.get_untracked() {
                        store.clear_list(generation, tab);
                    }
                } else if let Some((_, state)) = self.pages.asset_balance.get_untracked() {
                    if kind == CsvKind::AssetBalance {
                        state.csv.clear_stocks(generation);
                    } else {
                        state.csv.clear_funds(generation);
                    }
                }
            }
            Err(error) if error.is_retryable() => self.refresh_lists(&[kind]),
            Err(_) => {}
        }
        self.update_csv(kind, generation, |state| {
            state.show_delete_confirm = result.is_err();
            state.set_delete_result(result);
        });
    }
}
