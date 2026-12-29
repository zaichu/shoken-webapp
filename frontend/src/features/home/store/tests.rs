use super::*;
use crate::api::dto::{AssetBalance, Dividend, PaginatedSearchResponse};
use crate::support::pagination;
use crate::support::pagination::ListEndpoint;
use crate::testing;
use std::future::ready;

#[test]
fn summary_endpoints_share_the_list_paths() {
    assert_eq!(
        <AssetBalance as ListEndpoint>::PATH,
        "/api/v1/asset-balances"
    );
    assert_eq!(<Dividend as ListEndpoint>::PATH, "/api/v1/dividends");
    assert_eq!(
        <AssetBalance as ListEndpoint>::MAX_PAGES,
        pagination::LIST_MAX_PAGES
    );
    assert_eq!(
        <AssetBalance as ListEndpoint>::PER_PAGE,
        pagination::LIST_PER_PAGE
    );
}

#[test]
fn current_summary_only_returns_the_same_generation() {
    Owner::new().with(|| {
        let generation = Generation::new(1);
        let slot = RwSignal::new(Some((generation, Fetched::Loaded(7u32))));
        assert_eq!(
            super::current_summary(slot, generation),
            Some(Fetched::Loaded(7))
        );
        assert_eq!(super::current_summary(slot, generation.next()), None);
        slot.set(Some((generation, Fetched::Failed)));
        assert_eq!(super::current_summary(slot, generation.next()), None);
        slot.set(None);
        assert_eq!(super::current_summary(slot, generation), None);
    });
}

#[test]
fn summary_fetch_blocks_second_request_while_inflight() {
    let generation = Generation::new(1);
    let mut map = HashMap::new();
    assert_eq!(
        begin_summary_fetch(&mut map, generation, SummaryKind::DividendsPrevious),
        Some(1)
    );
    assert_eq!(
        begin_summary_fetch(&mut map, generation, SummaryKind::DividendsPrevious),
        None,
        "取得中の同じ集計を重ねて要求しない"
    );
    assert_eq!(
        begin_summary_fetch(&mut map, generation, SummaryKind::DividendsCurrent),
        Some(1),
        "別の集計は取得中でも取れる"
    );
    assert!(finish_summary_fetch(
        &mut map,
        generation,
        SummaryKind::DividendsPrevious,
        1
    ));
    assert_eq!(
        begin_summary_fetch(&mut map, generation, SummaryKind::DividendsPrevious),
        Some(2),
        "応答後は再取得できる"
    );
}

#[test]
fn summary_fetch_drops_stale_response() {
    let generation = Generation::new(1);
    let mut map = HashMap::new();
    let rev = begin_summary_fetch(&mut map, generation, SummaryKind::DividendsPrevious).unwrap();
    assert!(finish_summary_fetch(
        &mut map,
        generation,
        SummaryKind::DividendsPrevious,
        rev
    ));
    let next = begin_summary_fetch(&mut map, generation, SummaryKind::DividendsPrevious).unwrap();
    assert!(
        !finish_summary_fetch(&mut map, generation, SummaryKind::DividendsPrevious, rev),
        "古い応答は inflight を下ろさない"
    );
    assert!(
        map.get(&(generation, SummaryKind::DividendsPrevious))
            .is_some_and(|entry| entry.inflight),
        "新しい取得はまだ取得中のまま"
    );
    assert!(finish_summary_fetch(
        &mut map,
        generation,
        SummaryKind::DividendsPrevious,
        next
    ));
    // 別世代のキーは同じ rev でも混ざらない
    let other = Generation::new(2);
    assert_eq!(
        begin_summary_fetch(&mut map, other, SummaryKind::DividendsPrevious),
        Some(1)
    );
}

#[test]
fn clearing_dividends_supersedes_inflight_requests() {
    let _ = any_spawner::Executor::init_futures_executor();
    Owner::new().with(|| {
        let session = SessionStore::new();
        let generation = session.generation.get_untracked();
        let data = super::build_home_overview(session, Holdings::default(), 2026);
        for kind in [
            SummaryKind::DividendsCurrent,
            SummaryKind::DividendsPrevious,
            SummaryKind::Recent,
        ] {
            let start = || {
                data.fetch_state
                    .try_update(|map| super::begin_summary_fetch(map, generation, kind))
                    .flatten()
            };
            let old = start().unwrap();
            data.invalidate_dividends();
            data.fetch_state.update(|map| {
                assert!(!super::finish_summary_fetch(map, generation, kind, old));
            });
            let new = start().expect("保存前の取得を待たずに取り直せる");
            data.fetch_state.update(|map| {
                assert!(!super::finish_summary_fetch(map, generation, kind, old));
                assert!(super::finish_summary_fetch(map, generation, kind, new));
            });
        }
    });
}

#[test]
fn settle_summary_keeps_displayed_value_on_refresh_error() {
    let generation = Generation::new(1);
    let error = || -> Result<u32, ApiError> { Err(ApiError::http(500)) };
    // 裏再取得の失敗では表示済みの値を消さない(書き戻さない)
    let current = (generation, Fetched::Loaded(260_000u32));
    assert_eq!(settle_summary(Some(&current), generation, error()), None);
    // 初回の失敗は従来どおり失敗として書く(「一部の集計を取得できませんでした」が出る)
    assert_eq!(
        settle_summary::<u32>(None, generation, error()),
        Some((generation, Fetched::Failed))
    );
    assert_eq!(
        settle_summary(
            Some(&(generation, Fetched::<u32>::Failed)),
            generation,
            error()
        ),
        Some((generation, Fetched::Failed))
    );
    // 別世代の成功値は今の世代の失敗を隠さない
    assert_eq!(
        settle_summary(
            Some(&(Generation::new(0), Fetched::Loaded(1u32))),
            generation,
            error()
        ),
        Some((generation, Fetched::Failed))
    );
    // 成功は常に書く
    assert_eq!(
        settle_summary(Some(&current), generation, Ok(1)),
        Some((generation, Fetched::Loaded(1)))
    );
}

#[test]
fn refresh_failed_ignores_other_generations() {
    let generation = Generation::new(1);
    let other = Generation::new(2);
    let mut map = HashMap::new();
    let failed = || SummaryFetch {
        failed: true,
        ..SummaryFetch::default()
    };
    map.insert((other, SummaryKind::DividendsPrevious), failed());
    assert_eq!(
        super::failed_kinds(&map, generation, false, false, false),
        Vec::<SummaryKind>::new()
    );
    map.insert((generation, SummaryKind::Recent), failed());
    assert_ne!(
        super::failed_kinds(&map, generation, false, false, false),
        Vec::<SummaryKind>::new()
    );
}

#[test]
fn failed_kinds_lists_failed_in_display_order() {
    let generation = Generation::new(1);
    let map = HashMap::new();
    assert_eq!(
        super::failed_kinds(&map, generation, true, false, true),
        vec![SummaryKind::Assets, SummaryKind::Estimates]
    );
    assert_eq!(
        super::failed_kinds(&map, Generation::new(2), false, false, false),
        Vec::<SummaryKind>::new()
    );
}

#[test]
fn summary_kind_labels_use_the_glossary() {
    use crate::ui::labels;
    assert_eq!(SummaryKind::Assets.label(), labels::DOMESTIC_STOCK);
    assert_eq!(SummaryKind::Funds.label(), labels::MUTUAL_FUND);
    assert_eq!(
        SummaryKind::DividendsCurrent.label(),
        labels::HOME_PARTIAL_THIS_YEAR_DIVIDEND
    );
    assert_eq!(
        SummaryKind::DividendsPrevious.label(),
        labels::HOME_PARTIAL_PREVIOUS_DIVIDEND
    );
    assert_eq!(SummaryKind::Recent.label(), labels::HOME_RECENT_DIVIDENDS);
    assert_eq!(SummaryKind::Estimates.label(), labels::ANNUAL_DIVIDEND_HEAD);
}

#[test]
fn estimates_follow_current_balances_and_distinguish_partial_failure() {
    let _ = any_spawner::Executor::init_futures_executor();
    Owner::new().with(|| {
        let session = SessionStore::new();
        let generation = session.generation.get_untracked();
        let holdings = Holdings::default();
        let data = super::build_home_overview(session, holdings, 2026);
        let estimates = |generation| {
            data.estimates(data.assets(generation).as_ref(), data.funds(generation).as_ref())
        };
        assert!(estimates(generation).is_none());
        holdings.balances.set(Some((generation, Err(String::new()))));
        assert!(matches!(estimates(generation), Some(Fetched::Failed)));
        holdings.balances.set(Some((generation, Ok(LoadedAssetBalances {
            rows: vec![crate::testing::asset_balance::balance_row(9904)],
            total: 1,
            summary: None,
            truncated: false,
        }))));
        assert!(estimates(generation).is_none());
        holdings.dividends.set(DividendMaps {
            responded: true,
            ..DividendMaps::default()
        });
        assert!(estimates(generation).is_none());
        holdings.funds.set(Some((generation, Err(String::new()))));
        assert!(matches!(estimates(generation), Some(Fetched::Failed)));
        holdings.funds.set(Some((generation, Ok(LoadedFundBalances {
            rows: vec![],
            total: 0,
            summary: None,
            truncated: false,
        }))));
        assert!(matches!(estimates(generation), Some(Fetched::Loaded(_))));
        holdings.dividends.set(DividendMaps {
            responded: true,
            stock_failed: true,
            ..DividendMaps::default()
        });
        assert!(matches!(estimates(generation), Some(Fetched::Failed)));
        holdings.dividends.update(|maps| maps.fund_distributions.total = 7000.into());
        assert!(matches!(estimates(generation), Some(Fetched::Loaded(maps)) if maps.fund_distributions.total == 7000.into()));
        assert!(estimates(generation.next()).is_none());
    });
}

// 年次配当の集計が依存する全ページ取得の挙動。`fetch_dividend_year` は
// 全ページの行をそのまま返すので、ここでは行の結合だけを固定する
fn year_rows(pages: &[(Vec<usize>, i64)]) -> Result<Vec<usize>, ApiError> {
    testing::block_on(pagination::collect_list_pages(
        pagination::LIST_PER_PAGE,
        pagination::LIST_MAX_PAGES,
        |page_no| {
            let (rows, total) = &pages[page_no - 1];
            ready(Ok(PaginatedSearchResponse {
                data: rows.clone(),
                total: *total,
                page: i64::try_from(page_no).unwrap_or(i64::MAX),
                per_page: i64::try_from(pagination::LIST_PER_PAGE).unwrap_or(i64::MAX),
                summary: None::<()>,
                facets: None,
            }))
        },
    ))
    .map(|page| page.rows)
}

#[test]
fn dividend_year_joins_multiple_pages_in_order() {
    let full: Vec<usize> = (0..pagination::LIST_PER_PAGE).collect();
    let rest: Vec<usize> = (pagination::LIST_PER_PAGE..pagination::LIST_PER_PAGE + 3).collect();
    let total = i64::try_from(pagination::LIST_PER_PAGE + 3).unwrap_or(i64::MAX);
    let rows = year_rows(&[(full, total), (rest, total)]).expect("fetch");
    assert_eq!(rows, (0..pagination::LIST_PER_PAGE + 3).collect::<Vec<_>>());
}

#[test]
fn dividend_year_empty_returns_no_rows() {
    let rows = year_rows(&[(Vec::new(), 0)]).expect("fetch");
    assert_eq!(rows, Vec::<usize>::new());
}

#[test]
fn dividend_year_mid_page_error_fails_whole_fetch() {
    let calls = std::cell::Cell::new(0);
    let result: Result<Vec<usize>, ApiError> = testing::block_on(async {
        pagination::collect_list_pages(
            pagination::LIST_PER_PAGE,
            pagination::LIST_MAX_PAGES,
            |page_no| {
                calls.set(calls.get() + 1);
                if page_no == 1 {
                    ready(Ok(PaginatedSearchResponse {
                        data: (0..pagination::LIST_PER_PAGE).collect(),
                        total: i64::try_from(pagination::LIST_PER_PAGE).unwrap_or(i64::MAX) + 1,
                        page: 1,
                        per_page: i64::try_from(pagination::LIST_PER_PAGE).unwrap_or(i64::MAX),
                        summary: None::<()>,
                        facets: None,
                    }))
                } else {
                    ready(Err(ApiError::http(500)))
                }
            },
        )
        .await
        .map(|page| page.rows)
    });
    assert!(matches!(result, Err(ApiError::Http { .. })));
    assert_eq!(calls.get(), 2, "失敗したページ以降は要求しない");
}
