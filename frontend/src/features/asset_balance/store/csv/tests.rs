use super::*;
use crate::features::asset_balance::store::DataOps;
use crate::features::dividend_per_share::DividendMaps;
use crate::session::SessionStore;
use crate::support::csv_flow::CsvTabState;
use crate::testing::asset_balance::*;
use std::collections::HashMap;

fn store_with(session: &SessionStore, balances: RwSignal<BalanceSlot>) -> AssetBalanceCsvStore {
    AssetBalanceCsvStore::new(
        *session,
        balances,
        RwSignal::new(None),
        RwSignal::new(DividendMaps::default()),
        RwSignal::new(DataOps::default()),
    )
}

#[test]
fn csv_meta_returns_default_without_user() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        let store = store_with(&session, RwSignal::new(None));

        assert_eq!(store.csv_meta(), CsvTabState::default());
    });
}

#[test]
fn csv_meta_reflects_delete_confirm() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let store = store_with(&session, RwSignal::new(None));

        store.update_csv(
            session.generation.get_untracked(),
            CsvTabState::open_delete_confirm,
        );
        let meta = store.csv_meta();
        assert!(meta.show_delete_confirm);
        assert!(!meta.deleting);
        assert!(meta.error.is_none());
    });
}

#[test]
fn csv_meta_is_scoped_to_session_generation() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let store = store_with(&session, RwSignal::new(None));

        store.update_csv(
            session.generation.get_untracked(),
            CsvTabState::open_delete_confirm,
        );
        assert!(store.csv_meta().show_delete_confirm);

        session.mark_unauthenticated();
        assert_eq!(
            store.csv_meta(),
            CsvTabState::default(),
            "ログアウトでCSV状態は見えなくなる"
        );

        session.user.set(Some(user("bob")));
        assert_eq!(
            store.csv_meta(),
            CsvTabState::default(),
            "別ユーザーでも見えない"
        );
    });
}

#[test]
fn clear_stocks_empties_cached_list_and_dividends() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let generation = session.generation.get_untracked();
        let balances: RwSignal<BalanceSlot> = RwSignal::new(Some((
            generation,
            Ok(LoadedAssetBalances {
                rows: vec![balance_row(9904)],
                total: 1,
                summary: None,
                truncated: false,
            }),
        )));
        let dividends: RwSignal<DividendMaps> = RwSignal::new(DividendMaps {
            per_share: HashMap::from([("9904".to_string(), 50.0)]),
            status: HashMap::new(),
            responded: true,
            ..DividendMaps::default()
        });
        let store = AssetBalanceCsvStore::new(
            session,
            balances,
            RwSignal::new(None),
            dividends,
            RwSignal::new(DataOps::default()),
        );

        store.clear_stocks(generation);

        let loaded = balances
            .get_untracked()
            .and_then(|(cached, result)| (cached == generation).then_some(result))
            .and_then(std::result::Result::ok);
        assert_eq!(
            loaded.map(|loaded| loaded.rows.len()),
            Some(0),
            "キャッシュ済みの一覧は空で上書きされる"
        );
        assert!(dividends.get_untracked().per_share.is_empty());
    });
}

#[test]
fn delete_success_without_cached_list_sets_empty() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let generation = session.generation.get_untracked();
        let balances: RwSignal<BalanceSlot> = RwSignal::new(None);
        let store = store_with(&session, balances);

        store.clear_stocks(generation);

        let loaded = balances
            .get_untracked()
            .and_then(|(cached, result)| (cached == generation).then_some(result))
            .and_then(std::result::Result::ok);
        assert_eq!(
            loaded.map(|loaded| (loaded.rows.len(), loaded.total)),
            Some((0, 0)),
            "一覧未取得でも削除成功は空一覧を確定させ、読み込み表示を残さない"
        );
    });
}
