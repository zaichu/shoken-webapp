use super::ReceiptsStore;
use crate::features::receipts::{ReceiptTabData, ReceiptsTab, TabState};
use crate::session::Generation;
use crate::support::csv_flow::CsvTabState;
use leptos::prelude::*;

impl ReceiptsStore {
    // 共通 CSV UI が読むのはメタ情報だけ
    pub fn csv_meta(&self, tab: ReceiptsTab) -> CsvTabState {
        let generation = self.session.generation.get();
        self.tabs.with(|map| {
            map.get(&(generation, tab))
                .map_or_default(|entry| entry.csv.clone())
        })
    }

    pub(crate) fn update_csv_state(
        &self,
        generation: Generation,
        tab: ReceiptsTab,
        update: impl FnOnce(&mut CsvTabState),
    ) {
        self.tabs
            .update(|map| update(&mut map.entry((generation, tab)).or_default().csv));
    }

    pub(crate) fn clear_list(&self, generation: Generation, tab: ReceiptsTab) {
        self.tabs.update(|map| {
            if let Some(entry) = map.get_mut(&(generation, tab)) {
                entry.fetch_rev += 1;
                entry.refresh_error = None;
                if entry.list.is_some() {
                    entry.list = Some(TabState::Ready(ReceiptTabData {
                        rows: Vec::new(),
                        total: Some(0),
                        summary: None,
                        truncated: false,
                    }));
                }
            }
        });
    }
}
