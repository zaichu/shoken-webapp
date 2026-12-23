use super::*;
use crate::api::ApiError;
use crate::api::dto::AssetBalanceListResponse;
use crate::features::asset_balance::lookup::AssetBalanceLookupStore;
use crate::features::asset_balance::store::DataOps;
use crate::features::asset_balance::store::csv::AssetBalanceCsvStore;
use crate::features::dividend_per_share::DividendMaps;
use crate::session::SessionStore;
use crate::support::csv_flow::CsvTabState;
use crate::support::pagination;
use crate::testing;
use crate::testing::asset_balance::*;
use std::collections::HashMap;
use std::future::{Ready, ready};

#[test]
fn list_pages_join_all_pages_in_order() {
    let second = balance_page(1000..2000, 2300, Some(rust_decimal_macros::dec!(20)));
    let third = balance_page(2000..2300, 2300, None);
    let fetch = move |page_no: usize| -> Ready<Result<AssetBalanceListResponse, ApiError>> {
        ready(Ok(match page_no {
            1 => balance_page(0..1000, 2300, Some(rust_decimal_macros::dec!(10))),
            2 => second.clone(),
            _ => third.clone(),
        }))
    };

    let page = testing::block_on(pagination::collect_list_pages(
        pagination::LIST_PER_PAGE,
        pagination::LIST_MAX_PAGES,
        fetch,
    ))
    .expect("fetch");

    assert_eq!(page.rows.len(), 2300);
    assert_eq!(page.total, Some(2300));
    assert_eq!(page.rows[0].id.as_str(), "id-0");
    assert_eq!(page.rows[2299].id.as_str(), "id-2299");
    // summary は1ページ目のものだけを採用する
    assert_eq!(
        page.summary.map(|summary| summary.total_purchase_amount),
        Some(rust_decimal_macros::dec!(10))
    );
}

#[test]
fn list_pages_stop_when_first_page_is_short() {
    let fetch = |_: usize| {
        ready(Ok::<_, ApiError>(balance_page(
            0..3,
            3,
            Some(rust_decimal_macros::dec!(10)),
        )))
    };
    let page = testing::block_on(pagination::collect_list_pages(
        pagination::LIST_PER_PAGE,
        pagination::LIST_MAX_PAGES,
        fetch,
    ))
    .expect("fetch");
    assert_eq!(page.rows.len(), 3);
    assert_eq!(page.total, Some(3));
    assert!(page.summary.is_some());
}

#[test]
fn apply_loaded_asset_balances_replaces_same_generation_list() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let generation = session.generation.get_untracked();
        let balances: RwSignal<BalanceSlot> = RwSignal::new(Some((
            generation,
            Ok(LoadedAssetBalances {
                rows: vec![balance_row(9914)],
                total: 1,
                summary: None,
                truncated: false,
            }),
        )));
        let dividends: RwSignal<DividendMaps> = RwSignal::new(DividendMaps {
            per_share: HashMap::from([("9914".to_string(), 40.0)]),
            status: HashMap::new(),
            responded: true,
            ..DividendMaps::default()
        });
        let lookup = RwSignal::new(AssetBalanceLookupStore::new());
        lookup.update(|store| store.seed(generation, &[balance_row(9914)]));

        let new_row = balance_row(9904);
        let (codes, missing) = apply_loaded_asset_balances(
            generation,
            LoadedAssetBalances {
                rows: vec![new_row],
                total: 1,
                summary: None,
                truncated: false,
            },
            balances,
            dividends,
            lookup,
        );

        let loaded = balances
            .get_untracked()
            .and_then(|(cached, result)| (cached == generation).then_some(result))
            .and_then(std::result::Result::ok)
            .expect("loaded");
        assert_eq!(loaded.rows.len(), 1);
        assert_eq!(loaded.rows[0].id.as_str(), "id-9904");
        assert!(dividends.get_untracked().per_share.is_empty());
        assert_eq!(codes, vec!["9904".to_string()]);
        assert!(
            missing.is_empty(),
            "一覧行を seed 済みなので個別再取得の対象はない"
        );
    });
}

#[test]
fn apply_loaded_replaces_same_generation_lookup_values() {
    let owner = Owner::new();
    owner.with(|| {
        let generation = Generation::new(1);
        let balances: RwSignal<BalanceSlot> = RwSignal::new(None);
        let dividends: RwSignal<DividendMaps> = RwSignal::new(DividendMaps::default());
        let lookup = RwSignal::new(AssetBalanceLookupStore::new());
        lookup.update(|store| store.seed(generation, &[balance_row(9904), balance_row(9914)]));

        let mut replaced = balance_row(9904);
        replaced.shares = rust_decimal_macros::dec!(200);
        apply_loaded_asset_balances(
            generation,
            LoadedAssetBalances {
                rows: vec![replaced],
                total: 1,
                summary: None,
                truncated: false,
            },
            balances,
            dividends,
            lookup,
        );

        let shares = lookup.with_untracked(|store| {
            store
                .get(generation, &balance_row(9904))
                .map(|row| row.shares)
        });
        assert_eq!(
            shares,
            Some(rust_decimal_macros::dec!(200)),
            "同一世代の置換でも lookup の古い値を残さない"
        );
        assert!(
            lookup.with_untracked(|store| store.get(generation, &balance_row(9914)).is_none()),
            "置換後に消えた銘柄の lookup も消す"
        );
    });
}

#[test]
fn list_error_reports_only_current_generation_failure() {
    let generation = Generation::default();
    let failed: FundSlot = Some((generation, Err("取得失敗".to_string())));
    assert_eq!(list_error(generation, &failed).as_deref(), Some("取得失敗"));
    assert!(list_error(generation.next(), &failed).is_none());

    let loaded: BalanceSlot = Some((
        generation,
        Ok(LoadedAssetBalances {
            rows: vec![],
            total: 0,
            summary: None,
            truncated: false,
        }),
    ));
    assert!(list_error(generation, &loaded).is_none());
    assert!(list_error(generation, &BalanceSlot::None).is_none());
}

#[test]
fn fund_refresh_failure_keeps_the_loaded_balance() {
    Owner::new().with(|| {
        let generation = Generation::default();
        let row = crate::testing::asset_balance::fund_row("100", "10", None);
        let funds = RwSignal::new(Some((
            generation,
            Ok(LoadedFundBalances {
                rows: vec![row.clone()],
                total: 1,
                summary: None,
                truncated: false,
            }),
        )));
        let ops = RwSignal::new(DataOps::default());
        super::set_slot_error(funds, generation, "取得失敗".to_string(), ops);
        let slot = funds.get_untracked();
        assert!(super::list_error(generation, &slot).is_none());
        assert_eq!(
            super::resolve_fund_balance(generation, &slot).unwrap().rows,
            [row]
        );
        assert!(ops.with_untracked(|ops| ops.refresh_error.is_some()));
    });
}

#[test]
fn list_error_keeps_cached_rows_and_reports_refresh_error() {
    let owner = Owner::new();
    owner.with(|| {
        let generation = Generation::new(1);
        let balances: RwSignal<BalanceSlot> = RwSignal::new(Some((
            generation,
            Ok(LoadedAssetBalances {
                rows: vec![balance_row(9904)],
                total: 1,
                summary: None,
                truncated: false,
            }),
        )));
        let data_ops: RwSignal<DataOps> = RwSignal::new(DataOps::default());
        data_ops.update(|ops| ops.begin_fetch(BalanceKind::Stock));
        let rev = data_ops.with_untracked(|ops| ops.list_rev);
        data_ops.update(|ops| ops.end_fetch(BalanceKind::Stock, rev));

        apply_list_error(
            generation,
            rev,
            "サーバーエラーが発生しました".to_string(),
            balances,
            data_ops,
        );

        let loaded = balances
            .get_untracked()
            .and_then(|(cached, result)| (cached == generation).then_some(result))
            .and_then(std::result::Result::ok);
        assert_eq!(
            loaded.map(|loaded| loaded.rows.len()),
            Some(1),
            "再取得失敗でも表示中の一覧を消さない"
        );
        assert_eq!(
            data_ops.with_untracked(|ops| ops.refresh_error.clone()),
            Some("サーバーエラーが発生しました".to_string())
        );
    });
}

#[test]
fn list_error_without_cache_sets_error_slot() {
    let owner = Owner::new();
    owner.with(|| {
        let generation = Generation::new(1);
        let balances: RwSignal<BalanceSlot> = RwSignal::new(None);
        let data_ops: RwSignal<DataOps> = RwSignal::new(DataOps::default());
        data_ops.update(|ops| ops.begin_fetch(BalanceKind::Stock));
        let rev = data_ops.with_untracked(|ops| ops.list_rev);
        data_ops.update(|ops| ops.end_fetch(BalanceKind::Stock, rev));

        apply_list_error(
            generation,
            rev,
            "認証が必要です".to_string(),
            balances,
            data_ops,
        );

        assert!(matches!(
            balances.get_untracked(),
            Some((cached, Err(_))) if cached == generation
        ));
        assert!(data_ops.with_untracked(|ops| ops.refresh_error.is_none()));
    });
}

#[test]
fn list_error_from_stale_fetch_is_dropped() {
    let owner = Owner::new();
    owner.with(|| {
        let generation = Generation::new(1);
        let balances: RwSignal<BalanceSlot> = RwSignal::new(None);
        let data_ops: RwSignal<DataOps> = RwSignal::new(DataOps::default());
        data_ops.update(|ops| ops.begin_fetch(BalanceKind::Stock));
        let stale_rev = data_ops.with_untracked(|ops| ops.list_rev);
        data_ops.update(|ops| ops.begin_fetch(BalanceKind::Stock));

        apply_list_error(
            generation,
            stale_rev,
            "サーバーエラーが発生しました".to_string(),
            balances,
            data_ops,
        );

        assert!(balances.get_untracked().is_none());
        assert!(data_ops.with_untracked(|ops| ops.refresh_error.is_none()));
    });
}

#[test]
fn list_loading_counts_inflight_fetch() {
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
        let store = csv_store(&session, balances, RwSignal::new(DividendMaps::default()));

        assert!(
            !store.list_loading(),
            "キャッシュ済みで取得中でなければ false"
        );

        store
            .data_ops
            .update(|ops| ops.begin_fetch(BalanceKind::Stock));
        let rev = store.data_ops.with_untracked(|ops| ops.list_rev);
        assert!(store.list_loading(), "キャッシュがあっても再取得中は true");

        store
            .data_ops
            .update(|ops| ops.end_fetch(BalanceKind::Stock, rev));
        assert!(!store.list_loading());
    });
}

#[test]
fn begin_delete_invalidates_inflight_list_result() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let store = csv_store(
            &session,
            RwSignal::new(None),
            RwSignal::new(DividendMaps::default()),
        );
        store
            .data_ops
            .update(|ops| ops.begin_fetch(BalanceKind::Stock));
        let inflight_rev = store.data_ops.with_untracked(|ops| ops.list_rev);

        store.open_delete_confirm();
        assert!(store.try_begin_delete().is_some());
        assert!(
            !store
                .data_ops
                .with_untracked(|ops| ops.is_current(BalanceKind::Stock, inflight_rev)),
            "削除開始で進行中の一覧取得結果は適用されなくなる"
        );
    });
}

#[test]
fn delete_success_invalidates_late_list_and_poll_results() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let generation = session.generation.get_untracked();
        let store = csv_store(
            &session,
            RwSignal::new(None),
            RwSignal::new(DividendMaps::default()),
        );
        store
            .data_ops
            .update(|ops| ops.begin_fetch(BalanceKind::Stock));
        let list_rev = store.data_ops.with_untracked(|ops| ops.list_rev);
        store.data_ops.update(DataOps::next_poll_rev);
        let poll_rev = store.data_ops.with_untracked(|ops| ops.poll_rev);
        store.update_csv(generation, |state| state.deleting = true);

        store.apply_delete_result(generation, Ok(()));

        assert!(
            !store
                .data_ops
                .with_untracked(|ops| ops.is_current(BalanceKind::Stock, list_rev))
        );
        assert!(
            !store
                .data_ops
                .with_untracked(|ops| ops.is_current_poll(poll_rev))
        );
    });
}

#[test]
fn poll_rev_supersedes_earlier_poll() {
    let owner = Owner::new();
    owner.with(|| {
        let data_ops: RwSignal<DataOps> = RwSignal::new(DataOps::default());
        data_ops.update(DataOps::next_poll_rev);
        let first = data_ops.with_untracked(|ops| ops.poll_rev);
        data_ops.update(DataOps::next_poll_rev);
        let second = data_ops.with_untracked(|ops| ops.poll_rev);
        assert!(!data_ops.with_untracked(|ops| ops.is_current_poll(first)));
        assert!(data_ops.with_untracked(|ops| ops.is_current_poll(second)));
    });
}

#[test]
fn stale_list_completion_does_not_clear_inflight_of_current_generation() {
    let owner = Owner::new();
    owner.with(|| {
        let data_ops: RwSignal<DataOps> = RwSignal::new(DataOps::default());
        data_ops.update(|ops| ops.begin_fetch(BalanceKind::Stock));
        let stale_rev = data_ops.with_untracked(|ops| ops.list_rev);
        // ユーザー切替相当のリセット後、旧世代の完了が新世代の取得中を消さない
        data_ops.update(DataOps::reset);
        data_ops.update(|ops| ops.begin_fetch(BalanceKind::Stock));
        let current_rev = data_ops.with_untracked(|ops| ops.list_rev);

        data_ops.update(|ops| ops.end_fetch(BalanceKind::Stock, stale_rev));
        assert!(data_ops.with_untracked(|ops| !ops.inflight.is_empty()));

        data_ops.update(|ops| ops.end_fetch(BalanceKind::Stock, current_rev));
        assert!(data_ops.with_untracked(|ops| ops.inflight.is_empty()));
    });
}

#[test]
fn finishing_one_kind_keeps_the_other_kind_fetching() {
    let mut ops = DataOps::default();
    ops.begin_fetch(BalanceKind::Stock);
    ops.begin_fetch(BalanceKind::Fund);
    assert_eq!(ops.list_rev, ops.fund_list_rev);

    ops.end_fetch(BalanceKind::Stock, ops.list_rev);
    assert!(!ops.is_fetching(BalanceKind::Stock));
    assert!(ops.is_fetching(BalanceKind::Fund));
    assert!(ops.list_fetch_in_flight());
}

#[test]
fn invalidated_fetch_is_not_counted_as_fetching() {
    let mut ops = DataOps::default();
    ops.begin_fetch(BalanceKind::Stock);
    assert!(ops.is_fetching(BalanceKind::Stock));

    ops.invalidate();
    assert!(
        !ops.is_fetching(BalanceKind::Stock),
        "捨てられる応答を待つと、一覧が読み込まれないまま残る"
    );
    assert!(ops.list_fetch_in_flight());

    ops.begin_fetch(BalanceKind::Stock);
    assert!(ops.is_fetching(BalanceKind::Stock));
}

#[test]
fn has_current_balances_only_matches_same_generation() {
    let generation = Generation::new(1);
    let other = Generation::new(2);
    let slot: BalanceSlot = Some((
        generation,
        Ok(LoadedAssetBalances {
            rows: vec![balance_row(9904)],
            total: 1,
            summary: None,
            truncated: false,
        }),
    ));
    assert!(has_current_balances(&slot, generation));
    assert!(!has_current_balances(&slot, other));
    assert!(!has_current_balances(&None, generation));
}

#[test]
fn data_ops_reset_clears_inflight_and_error() {
    let mut ops = DataOps {
        list_rev: 2,
        fund_list_rev: 0,
        poll_rev: 3,
        inflight: std::collections::HashSet::from([(BalanceKind::Stock, 2)]),
        refresh_error: Some("x".to_string()),
        dividend_failed: true,
    };
    ops.reset();
    assert_eq!(ops.list_rev, 3);
    assert_eq!(ops.poll_rev, 4);
    assert!(ops.inflight.is_empty());
    assert!(ops.refresh_error.is_none());
    assert!(!ops.dividend_failed);
}

#[test]
fn csv_meta_returns_default_without_user() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        let balances: RwSignal<BalanceSlot> = RwSignal::new(None);
        let dividends: RwSignal<DividendMaps> = RwSignal::new(DividendMaps::default());
        let lookup = RwSignal::new(AssetBalanceLookupStore::new());
        let data_ops: RwSignal<DataOps> = RwSignal::new(DataOps::default());
        let funds: RwSignal<FundSlot> = RwSignal::new(None);
        let store =
            AssetBalanceCsvStore::new(session, balances, funds, dividends, lookup, data_ops);

        assert_eq!(store.csv_meta(), CsvTabState::default());
    });
}

#[test]
fn csv_meta_reflects_delete_confirm() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let balances: RwSignal<BalanceSlot> = RwSignal::new(None);
        let dividends: RwSignal<DividendMaps> = RwSignal::new(DividendMaps::default());
        let lookup = RwSignal::new(AssetBalanceLookupStore::new());
        let data_ops: RwSignal<DataOps> = RwSignal::new(DataOps::default());
        let funds: RwSignal<FundSlot> = RwSignal::new(None);
        let store =
            AssetBalanceCsvStore::new(session, balances, funds, dividends, lookup, data_ops);

        store.open_delete_confirm();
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
        let balances: RwSignal<BalanceSlot> = RwSignal::new(None);
        let dividends: RwSignal<DividendMaps> = RwSignal::new(DividendMaps::default());
        let lookup = RwSignal::new(AssetBalanceLookupStore::new());
        let data_ops: RwSignal<DataOps> = RwSignal::new(DataOps::default());
        let funds: RwSignal<FundSlot> = RwSignal::new(None);
        let store =
            AssetBalanceCsvStore::new(session, balances, funds, dividends, lookup, data_ops);

        store.open_delete_confirm();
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
