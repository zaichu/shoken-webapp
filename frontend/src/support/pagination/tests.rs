use super::*;
use crate::api::dto::AssetBalance;
use crate::testing;
use crate::testing::asset_balance;
use std::future::ready;
use std::ops::Range;

fn rows(range: Range<usize>) -> Vec<usize> {
    range.collect()
}

fn collect(
    pages: &[(Range<usize>, i64)],
    per_page: usize,
    max_pages: usize,
) -> ListPage<usize, ()> {
    let calls = std::cell::Cell::new(0);
    let result = testing::block_on(collect_list_pages(per_page, max_pages, |page_no| {
        calls.set(calls.get() + 1);
        assert_eq!(page_no, calls.get());
        let (range, total) = &pages[page_no - 1];
        ready(Ok(PaginatedSearchResponse {
            data: rows(range.clone()),
            total: *total,
            page: i64::try_from(page_no).unwrap_or(i64::MAX),
            per_page: i64::try_from(per_page).unwrap_or(i64::MAX),
            summary: None,
            facets: None,
        }))
    }))
    .unwrap();
    assert_eq!(calls.get(), pages.len());
    result
}

#[test]
fn retries_changed_total_even_when_all_ids_are_unique() {
    let calls = std::cell::Cell::new(0);
    let page = testing::block_on(super::collect_consistent_pages(
        2,
        2,
        AssetBalance::ID,
        |number| {
            let call = calls.get();
            calls.set(call + 1);
            let (range, total) = match (call, number) {
                (0, 1) => (9900..9902, 4),
                (1, 2) => (9902..9903, 3),
                (2, 1) => (9901..9903, 3),
                (3, 2) => (9903..9904, 3),
                _ => panic!("unexpected page {number}"),
            };
            std::future::ready(Ok(asset_balance::balance_page(
                range,
                total,
                Some(call.into()),
            )))
        },
    ))
    .unwrap();
    assert_eq!(calls.get(), 4);
    assert_eq!(page.rows[0].id.as_str(), "id-9901");
    assert_eq!(page.summary.unwrap().total_purchase_amount, 2.into());
}

#[test]
fn repeated_duplicate_returns_only_unique_rows_from_the_retry_without_stale_summary() {
    let calls = std::cell::Cell::new(0);
    let page = testing::block_on(super::collect_consistent_pages(
        2,
        2,
        AssetBalance::ID,
        |number| {
            let start = match (calls.get(), number) {
                (0, 1) => 9900,
                (1, 2) => 9901,
                (2, 1) => 9910,
                (3, 2) => 9911,
                _ => panic!("unexpected page {number}"),
            };
            calls.set(calls.get() + 1);
            std::future::ready(Ok(asset_balance::balance_page(
                start..start + 2,
                4,
                Some(1.into()),
            )))
        },
    ))
    .unwrap();
    assert_eq!(calls.get(), 4);
    let ids: Vec<_> = page.rows.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(ids, ["id-9910", "id-9911", "id-9912"]);
    assert!(page.summary.is_none());
    assert!(!page.truncated);
}

#[test]
fn short_page_below_total_is_retried_but_a_page_cap_is_not() {
    for (size, expected_calls) in [(1, 2), (2, 1)] {
        let calls = std::cell::Cell::new(0);
        let page = testing::block_on(super::collect_consistent_pages(
            2,
            1,
            AssetBalance::ID,
            |_| {
                calls.set(calls.get() + 1);
                std::future::ready(Ok(asset_balance::balance_page(9900..9900 + size, 3, None)))
            },
        ))
        .unwrap();
        assert_eq!(calls.get(), expected_calls);
        assert_eq!(page.truncated, size == 2);
    }
}

#[test]
fn first_short_page_is_the_last_page() {
    let page = collect(&[(0..3, 3)], 1000, 100);
    assert_eq!(page.rows, rows(0..3));
}

#[test]
fn full_page_then_empty_page_stops_even_if_total_is_larger() {
    // API の total が実データより多い場合でも、空ページで必ず終了する
    let page = collect(&[(0..1000, 2500), (0..0, 2500)], 1000, 100);
    assert_eq!(page.rows, rows(0..1000));
}

#[test]
fn exact_per_page_rows_matching_total_stops_without_extra_request() {
    // ちょうど per_page 件なら total 到達で終了し、空ページの取得を省く
    let page = collect(&[(0..1000, 1000)], 1000, 100);
    assert_eq!(page.rows, rows(0..1000));
}

#[test]
fn joins_more_than_two_pages_in_order() {
    let page = collect(
        &[(0..1000, 2300), (1000..2000, 2300), (2000..2300, 2300)],
        1000,
        100,
    );
    assert_eq!(page.rows, rows(0..2300));
}

#[test]
fn empty_first_page_is_not_truncated() {
    let page = collect(&[(0..0, 0)], 1000, 100);
    assert!(!page.truncated);
    assert_eq!(page.rows, [] as [usize; 0]);
}

#[test]
fn natural_end_before_max_pages_is_not_truncated() {
    let page = collect(&[(0..3, 3)], 1000, 100);
    assert!(!page.truncated);
}

#[test]
fn truncation_depends_on_last_page_fullness_and_total() {
    for (name, last_page, total, want_truncated, want_rows) in [
        ("cap_reached_with_full_pages", 3..6, 100, true, rows(0..6)),
        ("one_row_over_the_cap", 3..6, 7, true, rows(0..6)),
        ("empty_last_page_at_cap", 0..0, 100, false, rows(0..3)),
        ("reaching_total_exactly_at_cap", 3..6, 6, false, rows(0..6)),
        ("short_last_page_at_cap", 3..5, 100, false, rows(0..5)),
    ] {
        let page = collect(&[(0..3, total), (last_page, total)], 3, 2);
        assert_eq!(page.truncated, want_truncated, "{name}");
        assert_eq!(page.rows, want_rows, "{name}");
    }
}

#[test]
fn total_comes_from_pushed_pages() {
    assert_eq!(collect(&[(0..3, 7), (3..5, 5)], 3, 2).total, Some(5));
    assert_eq!(collect(&[(0..3, 7), (3..5, -1)], 3, 2).total, Some(7));
    assert_eq!(collect(&[(0..0, -1)], 3, 2).total, None);
}

#[test]
fn unknown_total_stops_at_a_short_page_or_the_cap() {
    let page = collect(&[(0..3, -1), (3..6, -1)], 3, 2);
    assert_eq!(page.rows, rows(0..6));
    assert_eq!(page.total, None);
    assert!(page.truncated);
    assert!(!collect(&[(0..3, -1), (3..4, -1)], 3, 2).truncated);
}

#[test]
fn zero_page_cap_still_fetches_the_first_page() {
    assert!(collect(&[(0..3, 4)], 3, 0).truncated);
    assert!(!collect(&[(0..3, 3)], 3, 0).truncated);
}

#[test]
fn huge_total_saturates_instead_of_truncating() {
    let page = collect(&[(0..3, i64::MAX), (3..6, i64::MAX)], 3, 2);
    assert_eq!(
        page.total,
        Some(usize::try_from(i64::MAX).unwrap_or(usize::MAX))
    );
    assert!(page.truncated);
}

#[test]
fn full_page_means_more_for_limit_offset_lists() {
    assert!(page_is_full(10, 10));
    assert!(!page_is_full(9, 10));
    assert!(!page_is_full(0, 10));
}

#[test]
fn total_based_more_button_needs_successful_first_load_and_remaining_rows() {
    assert!(!has_more_by_total(false, 50, Some(64)));
    assert!(!has_more_by_total(true, 50, None));
    assert!(has_more_by_total(true, 50, Some(64)));
    assert!(!has_more_by_total(true, 64, Some(64)));
    assert!(!has_more_by_total(true, 70, Some(64)));
    assert!(!has_more_by_total(true, usize::MAX, Some(i64::MAX)));
    assert!(!loaded_count_is_below_total(i128::MAX, i64::MAX));
}
