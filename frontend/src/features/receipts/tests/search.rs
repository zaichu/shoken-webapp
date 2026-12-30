use crate::features::receipts::filter;
use crate::features::receipts::filter::{ReceiptSearch, ReceiptSortOrder, SearchKey};
use crate::features::receipts::*;
use crate::session::{Generation, SessionStore};
use crate::testing::receipts;
use leptos::prelude::*;
use std::collections::{HashMap, HashSet};

#[test]
fn tab_switch_keeps_shared_filters_and_filters_cached_rows() {
    let owner = Owner::new();
    owner.with(|| {
        let mut search = ReceiptSearch::default();
        search.set_securities_query("9910".into());
        let store = ReceiptsStore {
            session: SessionStore::new(),
            active_tab: RwSignal::new(ReceiptsTab::Dividend),
            search: RwSignal::new(search.clone()),
            sort_order: RwSignal::new(ReceiptSortOrder::Newest),
            session_generation: RwSignal::new(None),
            visited: RwSignal::new(HashSet::new()),
            tabs: RwSignal::new(HashMap::from([(
                (Generation::new(0), ReceiptsTab::Dividend),
                TabState::Ready(ReceiptTabData {
                    rows: receipts::dividends(),
                    total: None,
                    summary: None,
                    truncated: false,
                })
                .into(),
            )])),
            fetch: Action::new_unsync(|_: &(Generation, ReceiptsTab)| async {}),
        };
        assert_eq!(
            leptos::prelude::untrack(|| {
                filter::filter_receipts(
                    ReceiptsTab::Dividend,
                    &store.rows(ReceiptsTab::Dividend),
                    &store.search.get().query,
                )
            })
            .len(),
            2
        );
        assert_eq!(
            leptos::prelude::untrack(|| store.count(ReceiptsTab::Dividend)),
            Some(3)
        );
        store
            .search
            .update(|s| s.select_quick(SearchKey::Accounts, "特定".into()));
        let filtered = store.search.get_untracked();
        store.select_tab(ReceiptsTab::Dividend);
        assert_eq!(store.search.get_untracked(), filtered);
        store.select_tab(ReceiptsTab::DomesticStock);
        assert_eq!(store.search.get_untracked(), filtered);
        store.select_tab(ReceiptsTab::Dividend);
        assert_eq!(
            leptos::prelude::untrack(|| {
                filter::filter_receipts(
                    ReceiptsTab::Dividend,
                    &store.rows(ReceiptsTab::Dividend),
                    &store.search.get().query,
                )
            })
            .len(),
            2
        );
    });
}
