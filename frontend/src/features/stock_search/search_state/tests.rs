use super::super::SearchRequest;
use super::*;
use crate::api::dto::Stock;
use crate::api::dto::StockCandidates;

fn stock(code: &str) -> Stock {
    Stock {
        code: code.to_string(),
        name: "テスト".to_string(),
        date: String::new(),
        market_category: String::new(),
        industry_category_33: None,
        industry_category_17: None,
        size_category: None,
        current_price: None,
        prev_close: None,
        price_as_of: None,
    }
}

fn candidates(codes: &[&str]) -> StockCandidates {
    StockCandidates {
        items: codes.iter().map(|code| stock(code)).collect(),
        total: codes.len() as u64,
        truncated: false,
    }
}

fn base_input() -> SearchBodyInput {
    SearchBodyInput {
        has_candidates: false,
        candidates_empty: false,
        is_single_candidate_jump: false,
        has_search_error: false,
        has_balance_error: false,
        has_stock_data: false,
        is_not_found: false,
        is_loading: false,
        has_held_views: false,
    }
}

#[test]
fn body_kind_prefers_single_candidate_jump() {
    let kind = resolve_search_body_kind(SearchBodyInput {
        has_candidates: true,
        candidates_empty: false,
        is_single_candidate_jump: true,
        has_search_error: true,
        has_balance_error: true,
        has_stock_data: true,
        is_not_found: true,
        is_loading: true,
        has_held_views: true,
    });
    assert_eq!(kind, SearchBodyKind::SingleCandidateJump);
}

#[test]
fn body_kind_shows_candidates_when_not_jump_and_not_empty() {
    let kind = resolve_search_body_kind(SearchBodyInput {
        has_candidates: true,
        candidates_empty: false,
        is_single_candidate_jump: false,
        has_search_error: false,
        has_balance_error: false,
        has_stock_data: false,
        is_not_found: false,
        is_loading: false,
        has_held_views: false,
    });
    assert_eq!(kind, SearchBodyKind::Candidates);
}

#[test]
fn body_kind_empty_candidates_becomes_not_found_when_balance_ok() {
    let kind = resolve_search_body_kind(SearchBodyInput {
        has_candidates: true,
        candidates_empty: true,
        is_single_candidate_jump: false,
        has_search_error: false,
        has_balance_error: false,
        has_stock_data: false,
        is_not_found: false,
        is_loading: false,
        has_held_views: true,
    });
    assert_eq!(kind, SearchBodyKind::NotFound);
}

#[test]
fn body_kind_empty_candidates_falls_through_to_balance_error() {
    let kind = resolve_search_body_kind(SearchBodyInput {
        has_candidates: true,
        candidates_empty: true,
        is_single_candidate_jump: false,
        has_search_error: false,
        has_balance_error: true,
        has_stock_data: false,
        is_not_found: false,
        is_loading: false,
        has_held_views: false,
    });
    assert_eq!(kind, SearchBodyKind::BalanceFailed);
}

#[test]
fn body_kind_orders_search_error_balance_found_not_found_initial_loading() {
    assert_eq!(
        resolve_search_body_kind(SearchBodyInput {
            has_search_error: true,
            has_balance_error: true,
            has_stock_data: true,
            is_not_found: true,
            is_loading: true,
            ..base_input()
        }),
        SearchBodyKind::SearchFailed
    );
    assert_eq!(
        resolve_search_body_kind(SearchBodyInput {
            has_search_error: true,
            ..base_input()
        }),
        SearchBodyKind::SearchFailed
    );
    assert_eq!(
        resolve_search_body_kind(SearchBodyInput {
            has_balance_error: true,
            has_stock_data: true,
            is_not_found: false,
            ..base_input()
        }),
        SearchBodyKind::BalanceFailed
    );
    assert_eq!(
        resolve_search_body_kind(SearchBodyInput {
            has_balance_error: true,
            is_not_found: true,
            ..base_input()
        }),
        SearchBodyKind::BalanceFailed
    );
    assert_eq!(
        resolve_search_body_kind(SearchBodyInput {
            has_stock_data: true,
            is_not_found: true,
            is_loading: true,
            ..base_input()
        }),
        SearchBodyKind::Found
    );
    assert_eq!(
        resolve_search_body_kind(SearchBodyInput {
            is_not_found: true,
            is_loading: true,
            ..base_input()
        }),
        SearchBodyKind::NotFound
    );
    assert_eq!(
        resolve_search_body_kind(SearchBodyInput {
            has_held_views: true,
            ..base_input()
        }),
        SearchBodyKind::InitialWithHoldings
    );
    assert_eq!(
        resolve_search_body_kind(base_input()),
        SearchBodyKind::InitialEmpty
    );
    assert_eq!(
        resolve_search_body_kind(SearchBodyInput {
            is_loading: true,
            ..base_input()
        }),
        SearchBodyKind::Loading
    );
}

#[test]
fn focus_result_requires_confirm_request_and_visible_result() {
    let base = FocusResultInput {
        is_loading: false,
        is_confirm_request: true,
        is_single_candidate_jump: false,
        has_status: true,
        has_error: false,
        has_candidates: false,
    };
    assert!(should_focus_search_result(base));
    assert!(!should_focus_search_result(FocusResultInput {
        is_loading: true,
        ..base
    }));
    assert!(!should_focus_search_result(FocusResultInput {
        is_confirm_request: false,
        ..base
    }));
    assert!(!should_focus_search_result(FocusResultInput {
        is_single_candidate_jump: true,
        ..base
    }));
    assert!(!should_focus_search_result(FocusResultInput {
        has_status: false,
        has_error: false,
        has_candidates: false,
        ..base
    }));
    assert!(should_focus_search_result(FocusResultInput {
        has_status: false,
        has_error: true,
        ..base
    }));
    assert!(should_focus_search_result(FocusResultInput {
        has_status: false,
        has_candidates: true,
        ..base
    }));
}

#[test]
fn confirm_request_matches_stock_and_query_only() {
    assert!(is_confirm_request(Some(&SearchRequest::Stock(
        "9905".to_string()
    ))));
    assert!(is_confirm_request(Some(&SearchRequest::Query(
        "架空".to_string(),
        20
    ))));
    assert!(!is_confirm_request(Some(&SearchRequest::Live(
        "架空".to_string(),
        20
    ))));
    assert!(!is_confirm_request(None));
}

#[test]
fn confirm_pending_only_for_pending_confirm_request() {
    let stock = SearchRequest::Stock("9905".to_string());
    let query = SearchRequest::Query("架空".to_string(), 20);
    let live = SearchRequest::Live("架空".to_string(), 20);
    assert!(is_confirm_pending(true, Some(&stock)));
    assert!(is_confirm_pending(true, Some(&query)));
    assert!(!is_confirm_pending(true, Some(&live)));
    assert!(!is_confirm_pending(false, Some(&stock)));
    assert!(!is_confirm_pending(true, None));
}

#[test]
fn single_candidate_jump_only_for_single_query_item() {
    let query = SearchRequest::Query("架空".to_string(), 20);
    assert!(is_single_candidate_jump(
        Some(&query),
        &candidates(&["9905"])
    ));
    assert!(!is_single_candidate_jump(
        Some(&query),
        &candidates(&["9905", "9906"])
    ));
    assert!(!is_single_candidate_jump(
        Some(&SearchRequest::Live("架空".to_string(), 20)),
        &candidates(&["9905"])
    ));
}

#[test]
fn submit_target_prefers_pending_guard_then_candidate_then_input() {
    assert_eq!(
        resolve_submit_target(true, Some("9905".to_string()), "架空"),
        SubmitTarget::None
    );
    assert_eq!(
        resolve_submit_target(false, Some("9905".to_string()), "架空"),
        SubmitTarget::OpenCandidate("9905".to_string())
    );
    assert_eq!(
        resolve_submit_target(false, None, "  架空  "),
        SubmitTarget::Search("架空".to_string())
    );
    assert_eq!(
        resolve_submit_target(false, None, "   "),
        SubmitTarget::None
    );
}

#[test]
fn fresh_candidate_code_requires_non_pending_matching_query() {
    assert_eq!(
        fresh_first_candidate_code(false, Some("架空"), "架空", Some("9905".to_string())),
        Some("9905".to_string())
    );
    assert_eq!(
        fresh_first_candidate_code(true, Some("架空"), "架空", Some("9905".to_string())),
        None
    );
    assert_eq!(
        fresh_first_candidate_code(false, Some("別"), "架空", Some("9905".to_string())),
        None
    );
    assert_eq!(
        fresh_first_candidate_code(false, None, "架空", Some("9905".to_string())),
        None
    );
    assert_eq!(
        fresh_first_candidate_code(false, Some("架空"), "架空", None),
        None
    );
}

#[test]
fn live_search_schedule_and_stale_checks_match_current_guards() {
    assert!(should_schedule_live_search(false, "99"));
    assert!(!should_schedule_live_search(true, "99"));
    assert!(!should_schedule_live_search(false, "9"));

    assert!(!is_live_search_stale(1, 1, false, "9905", "9905"));
    assert!(is_live_search_stale(1, 2, false, "9905", "9905"));
    assert!(is_live_search_stale(1, 1, true, "9905", "9905"));
    assert!(is_live_search_stale(1, 1, false, "9906", "9905"));
}
