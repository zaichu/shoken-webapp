use super::{CsvKind, CsvSyncStore};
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
        self.state.update(|state| {
            update(csv_flow::csv_state_mut(
                &mut state.kinds[kind.index()].delete,
                generation,
            ));
        });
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
        let path = super::def(kind).list_path;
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
        if result.is_ok() || result.as_ref().is_err_and(ApiError::is_retryable) {
            self.invalidate_saved(kind);
        }
        self.update_csv(kind, generation, |state| {
            state.show_delete_confirm = result.is_err();
            state.set_delete_result(result);
        });
    }
}
