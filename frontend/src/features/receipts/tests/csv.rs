use crate::features::receipts::filter::{ReceiptSearch, ReceiptSortOrder};
use crate::features::receipts::store;
use crate::features::receipts::store::TabCacheEntry;
use crate::features::receipts::*;
use crate::session::{Generation, SessionStore};
use crate::testing::receipts;
use leptos::prelude::*;
use std::collections::{HashMap, HashSet};

fn user(id: &str) -> crate::api::dto::SessionUser {
    crate::api::dto::SessionUser {
        id: id.to_string(),
        email: format!("{id}@example.com"),
        name: None,
        picture_url: None,
    }
}

fn test_store(
    session: &SessionStore,
    cache: HashMap<(Generation, ReceiptsTab), TabState>,
) -> ReceiptsStore {
    let mut tabs: HashMap<(Generation, ReceiptsTab), TabCacheEntry> = HashMap::new();
    for (key, list) in cache {
        tabs.entry(key).or_default().list = Some(list);
    }
    ReceiptsStore {
        session: *session,
        active_tab: RwSignal::new(ReceiptsTab::Dividend),
        search: RwSignal::new(ReceiptSearch::default()),
        sort_order: RwSignal::new(ReceiptSortOrder::Newest),
        session_generation: RwSignal::new(None),
        visited: RwSignal::new(HashSet::new()),
        tabs: RwSignal::new(tabs),
        fetch: Action::new_unsync(|_: &(Generation, ReceiptsTab)| async {}),
    }
}

#[test]
fn count_uses_api_total_over_loaded_rows() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let generation = session.generation.get_untracked();
        let tab = ReceiptsTab::Dividend;
        let ready = |rows: Vec<ReceiptRow>, total| {
            TabState::Ready(ReceiptTabData {
                rows,
                total,
                summary: None,
                truncated: false,
            })
        };
        let store = test_store(
            &session,
            HashMap::from([((generation, tab), ready(Vec::new(), Some(100_001)))]),
        );

        assert_eq!(store.count(tab), Some(100_001));

        let rows = receipts::dividends();
        let loaded = rows.len();
        store.tabs.set(HashMap::from([(
            (generation, tab),
            ready(rows, None).into(),
        )]));
        assert_eq!(
            store.count(tab),
            Some(loaded),
            "API total が無いときだけ読み込み済み行数に戻る"
        );
    });
}

#[test]
fn invalidate_expires_only_the_changed_tab_and_its_inflight_fetch() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let generation = session.generation.get_untracked();
        let tab = ReceiptsTab::Dividend;
        let store = test_store(
            &session,
            HashMap::from([(
                (generation, tab),
                TabState::Ready(ReceiptTabData {
                    rows: vec![receipts::dividends()[0].clone()],
                    total: None,
                    summary: None,
                    truncated: false,
                }),
            )]),
        );

        let other = ReceiptsTab::MutualFund;
        store.tabs.update(|map| {
            map.insert((generation, other), TabState::Failed(String::new()).into());
            store::bump_fetch_rev(map, generation, tab);
        });
        store.invalidate(tab);
        assert!(matches!(store.tab_state(tab), TabState::Loading));
        assert!(matches!(store.tab_state(other), TabState::Failed(_)));
        assert!(
            !store
                .tabs
                .with_untracked(|map| store::is_current_fetch(map, generation, tab, 1))
        );
    });
}

#[test]
fn invalidate_either_trade_expires_both_taxed_lists() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let generation = session.generation.get_untracked();
        for tab in [ReceiptsTab::DomesticStock, ReceiptsTab::MutualFund] {
            let store = test_store(
                &session,
                HashMap::from(
                    ReceiptsTab::ALL
                        .map(|kind| ((generation, kind), TabState::Failed(String::new()))),
                ),
            );
            store.invalidate(tab);
            store.tabs.with_untracked(|map| {
                for affected in [ReceiptsTab::DomesticStock, ReceiptsTab::MutualFund] {
                    assert!(map[&(generation, affected)].list.is_none());
                    assert!(!store::is_current_fetch(map, generation, affected, 0));
                }
                assert!(map[&(generation, ReceiptsTab::Dividend)].list.is_some());
            });
        }
    });
}

#[test]
fn invalidate_without_cached_list_creates_nothing() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let generation = session.generation.get_untracked();
        let tab = ReceiptsTab::MutualFund;
        let store = test_store(&session, HashMap::new());

        store.invalidate(tab);

        assert!(
            store
                .tabs
                .with_untracked(|map| map.get(&(generation, tab)).is_none_or(|e| e.list.is_none()))
        );
    });
}

#[test]
fn refresh_tab_list_marks_cached_tab_loading_only() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let generation = session.generation.get_untracked();
        let store = test_store(
            &session,
            HashMap::from([(
                (generation, ReceiptsTab::Dividend),
                TabState::Ready(ReceiptTabData {
                    rows: Vec::new(),
                    total: None,
                    summary: None,
                    truncated: false,
                }),
            )]),
        );

        assert!(store.refresh_tab_list(generation, ReceiptsTab::Dividend));
        assert!(matches!(
            store.tab_state(ReceiptsTab::Dividend),
            TabState::Loading
        ));
        assert!(!store.refresh_tab_list(generation, ReceiptsTab::MutualFund));
        assert!(store.tabs.with_untracked(|map| {
            map.get(&(generation, ReceiptsTab::MutualFund))
                .is_none_or(|e| e.list.is_none())
        }));
    });
}

#[test]
fn mark_tab_for_refresh_marks_only_existing_entry() {
    let mut map: HashMap<(Generation, ReceiptsTab), TabCacheEntry> = HashMap::new();
    assert!(!store::mark_tab_for_refresh(
        &mut map,
        Generation::new(0),
        ReceiptsTab::Dividend
    ));
    map.entry((Generation::new(0), ReceiptsTab::Dividend))
        .or_default()
        .list = Some(TabState::Ready(ReceiptTabData {
        rows: Vec::new(),
        total: None,
        summary: None,
        truncated: false,
    }));
    assert!(store::mark_tab_for_refresh(
        &mut map,
        Generation::new(0),
        ReceiptsTab::Dividend
    ));
    assert!(matches!(
        map.get(&(Generation::new(0), ReceiptsTab::Dividend))
            .and_then(|e| e.list.as_ref()),
        Some(TabState::Loading)
    ));
    assert!(!store::mark_tab_for_refresh(
        &mut map,
        Generation::new(1),
        ReceiptsTab::Dividend
    ));
    assert!(!store::mark_tab_for_refresh(
        &mut map,
        Generation::new(0),
        ReceiptsTab::MutualFund
    ));
    map.entry((Generation::new(0), ReceiptsTab::MutualFund))
        .or_default();
    assert!(!store::mark_tab_for_refresh(
        &mut map,
        Generation::new(0),
        ReceiptsTab::MutualFund
    ));
}

#[test]
fn tab_labels_and_api_paths_are_defined_per_tab() {
    for (tab, expected) in [
        (
            ReceiptsTab::Dividend,
            (
                "配当・分配金",
                "/api/v1/dividends",
                "/api/v1/dividend-import-validations",
                "/api/v1/dividend-imports",
            ),
        ),
        (
            ReceiptsTab::DomesticStock,
            (
                "国内株式",
                "/api/v1/domestic-stock-transactions",
                "/api/v1/domestic-stock-import-validations",
                "/api/v1/domestic-stock-imports",
            ),
        ),
        (
            ReceiptsTab::MutualFund,
            (
                "投資信託",
                "/api/v1/mutual-fund-transactions",
                "/api/v1/mutual-fund-import-validations",
                "/api/v1/mutual-fund-imports",
            ),
        ),
    ] {
        assert_eq!(
            (
                tab.label(),
                tab.list_path(),
                tab.preview_path(),
                tab.import_path()
            ),
            expected
        );
    }
}

#[test]
fn tab_settled_only_for_ready_or_failed() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let store = test_store(&session, HashMap::new());
        let tab = ReceiptsTab::Dividend;
        assert!(!store::tab_settled(&store, Generation::new(0), tab));
        store.tabs.update(|map| {
            map.entry((Generation::new(0), tab)).or_default().list = Some(TabState::Loading);
        });
        assert!(!store::tab_settled(&store, Generation::new(0), tab));
        store.tabs.update(|map| {
            map.entry((Generation::new(0), tab)).or_default().list =
                Some(TabState::Failed("x".to_string()));
        });
        assert!(store::tab_settled(&store, Generation::new(0), tab));
        store.tabs.update(|map| {
            map.entry((Generation::new(0), tab)).or_default().list =
                Some(TabState::Ready(ReceiptTabData {
                    rows: Vec::new(),
                    total: None,
                    summary: None,
                    truncated: false,
                }));
        });
        assert!(store::tab_settled(&store, Generation::new(0), tab));
    });
}

#[test]
fn ensure_prunes_only_stale_generation_entries() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let store = test_store(
            &session,
            HashMap::from([(
                (session.generation.get_untracked(), ReceiptsTab::Dividend),
                TabState::Loading,
            )]),
        );
        let tab = ReceiptsTab::Dividend;
        let stale = session.generation.get_untracked().next();

        store.tabs.update(|map| {
            map.insert((stale, tab), TabCacheEntry::default());
        });
        let generation = session.generation.get_untracked();
        store.tabs.update(|map| {
            map.entry((generation, tab)).or_default().fetch_rev = 1;
        });

        store.ensure(tab);

        assert!(
            store
                .tabs
                .with_untracked(|map| map.contains_key(&(generation, tab)))
        );
        assert!(
            !store
                .tabs
                .with_untracked(|map| map.keys().any(|(cached, _)| *cached == stale))
        );
    });
}

#[test]
fn ensure_keeps_entries_when_nothing_is_stale() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let generation = session.generation.get_untracked();
        let tab = ReceiptsTab::Dividend;
        let store = test_store(
            &session,
            HashMap::from([((generation, tab), TabState::Loading)]),
        );

        store.ensure(tab);

        assert!(
            store
                .tabs
                .with_untracked(|map| map.contains_key(&(generation, tab)))
        );
    });
}
