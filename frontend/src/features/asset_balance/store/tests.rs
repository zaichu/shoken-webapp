use super::*;
use crate::api::ApiError;
use crate::api::dto::AssetBalanceListResponse;
use crate::features::asset_balance::store::DataOps;
use crate::features::dividend_per_share::DividendMaps;
use crate::session::SessionStore;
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

        let new_row = balance_row(9904);
        let holdings = Holdings {
            balances,
            dividends,
            ..Holdings::default()
        };
        let codes = holdings.apply_loaded_asset_balances(
            generation,
            LoadedAssetBalances {
                rows: vec![new_row],
                total: 1,
                summary: None,
                truncated: false,
            },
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
    });
}

#[test]
fn exhausted_retries_end_pending_without_losing_known_estimates() {
    Owner::new().with(|| {
        let holdings = Holdings::default();
        holdings.dividends.set(DividendMaps {
            responded: true,
            status: HashMap::from([
                ("9904".into(), "pending".into()),
                ("9905".into(), "zero".into()),
            ]),
            per_share: HashMap::from([("9905".into(), 0.0)]),
            ..DividendMaps::default()
        });
        holdings.settle_dividends(
            Generation::default(),
            false,
            dividend_per_share::DividendPollResult {
                fund_distributions: dividend_per_share::FundDistributions::default(),
                stock_received: true,
                failed: true,
            },
        );
        let maps = holdings.dividends.get_untracked();
        assert!(!maps.status.contains_key("9904"));
        assert_eq!(maps.per_share.get("9905"), Some(&0.0));
    });
}

#[test]
fn failed_stock_estimate_uses_funds_initially_and_keeps_the_displayed_forecast_on_refresh() {
    Owner::new().with(|| {
        let holdings = Holdings::default();
        let generation = Generation::default();
        let stocks = || LoadedAssetBalances {
            rows: vec![balance_row(9904)],
            total: 1,
            summary: None,
            truncated: false,
        };
        let failure = || dividend_per_share::DividendPollResult {
            fund_distributions: dividend_per_share::FundDistributions {
                total: 7000.into(),
                ..Default::default()
            },
            stock_received: false,
            failed: true,
        };
        holdings.apply_loaded_asset_balances(generation, stocks());
        holdings.settle_dividends(generation, false, failure());
        let initial = holdings.dividends.get_untracked();
        assert!(initial.responded && initial.stock_failed);
        assert_eq!(initial.fund_distributions.total, 7000.into());

        holdings.dividends.set(DividendMaps {
            per_share: HashMap::from([("9904".to_string(), 50.0)]),
            responded: true,
            ..DividendMaps::default()
        });
        holdings.apply_loaded_asset_balances(generation, stocks());
        holdings.settle_dividends(generation, false, failure());
        assert_eq!(
            holdings.dividends.get_untracked().per_share.get("9904"),
            Some(&50.0)
        );
        assert!(holdings.data_ops.with_untracked(|ops| ops.dividend_failed));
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
        super::set_slot_error(
            funds,
            generation,
            &ApiError::http(500),
            ops,
            BalanceKind::Fund,
        );
        let slot = funds.get_untracked();
        assert!(super::list_error(generation, &slot).is_none());
        assert_eq!(
            super::resolve_fund_balance(generation, &slot).unwrap().rows,
            [row]
        );
        assert!(ops.with_untracked(|ops| ops.refresh_error().is_some()));
    });
}

#[test]
fn list_error_keeps_cached_rows_and_reports_refresh_error() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        let generation = session.generation.get_untracked();
        let holdings = Holdings::default();
        let balances = holdings.balances;
        let data_ops = holdings.data_ops;
        balances.set(Some((
            generation,
            Ok(LoadedAssetBalances {
                rows: vec![balance_row(9904)],
                total: 1,
                summary: None,
                truncated: false,
            }),
        )));
        data_ops.update(|ops| ops.begin_fetch(BalanceKind::Stock));
        let rev = data_ops.with_untracked(|ops| ops.list_rev);

        holdings.finish(
            session,
            generation,
            BalanceKind::Stock,
            rev,
            balances,
            Err(ApiError::http(500)),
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
            data_ops.with_untracked(DataOps::refresh_error),
            Some(ApiError::http(500).message())
        );
    });
}

#[test]
fn list_error_without_cache_sets_error_slot() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        let generation = session.generation.get_untracked();
        let holdings = Holdings::default();
        let balances = holdings.balances;
        let data_ops = holdings.data_ops;
        data_ops.update(|ops| ops.begin_fetch(BalanceKind::Stock));
        let rev = data_ops.with_untracked(|ops| ops.list_rev);

        holdings.finish(
            session,
            generation,
            BalanceKind::Stock,
            rev,
            balances,
            Err(ApiError::http(401)),
        );

        assert!(matches!(
            balances.get_untracked(),
            Some((cached, Err(_))) if cached == generation
        ));
        assert!(data_ops.with_untracked(|ops| ops.refresh_error().is_none()));
    });
}

#[test]
fn list_error_from_stale_fetch_is_dropped() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        let generation = session.generation.get_untracked();
        let holdings = Holdings::default();
        let balances = holdings.balances;
        let data_ops = holdings.data_ops;
        data_ops.update(|ops| ops.begin_fetch(BalanceKind::Stock));
        let stale_rev = data_ops.with_untracked(|ops| ops.list_rev);
        data_ops.update(|ops| ops.begin_fetch(BalanceKind::Stock));

        holdings.finish(
            session,
            generation,
            BalanceKind::Stock,
            stale_rev,
            balances,
            Err(ApiError::http(500)),
        );

        assert!(balances.get_untracked().is_none());
        assert!(data_ops.with_untracked(|ops| ops.refresh_error().is_none()));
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
        polling: true,
        inflight: std::collections::HashSet::from([(BalanceKind::Stock, 2)]),
        refresh_errors: HashMap::from([(BalanceKind::Stock, "x".to_string())]),
        dividend_failed: true,
    };
    ops.reset();
    assert_eq!(ops.list_rev, 3);
    assert_eq!(ops.poll_rev, 4);
    assert!(!ops.polling);
    assert!(ops.inflight.is_empty());
    assert!(ops.refresh_error().is_none());
    assert!(!ops.dividend_failed);
}
