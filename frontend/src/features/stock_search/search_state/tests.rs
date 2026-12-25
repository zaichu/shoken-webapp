use super::super::SearchRequest;
use super::*;
use crate::features::asset_balance;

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

/// すべてが同時に届いた状態。ここから1つずつ外して、優先順を確かめる
fn everything(codes: &[&str]) -> SearchResults {
    SearchResults {
        candidates: Some(candidates(codes)),
        opens_single_candidate: true,
        search_error: Some("検索の失敗".to_string()),
        balance_error: Some("保有の失敗".to_string()),
        stock: Some(stock("9905")),
        not_found: true,
        loading: true,
        held: vec![holding()],
    }
}

fn holding() -> HoldingView {
    asset_balance::all_portfolio_views(&[serde_json::from_value(serde_json::json!({
        "id": "00000000-0000-0000-0000-000000000001",
        "user_id": "00000000-0000-0000-0000-000000000002",
        "security_code": "9905",
        "security_name": "架空銘柄",
        "account": "特定",
        "shares": "1",
        "average_purchase_price": "1",
        "total_purchase_amount": "1",
        "current_price": "1",
        "daily_change": "0",
        "created_at": "2026-01-01T00:00:00Z"
    }))
    .expect("asset balance")])
    .remove(0)
}

#[test]
fn body_waits_while_opening_the_single_candidate() {
    let body = everything(&["9905"]).into_body();
    assert!(matches!(body, SearchBody::Loading));
}

#[test]
fn body_shows_candidates_together_with_the_balance_error() {
    let results = SearchResults {
        opens_single_candidate: false,
        ..everything(&["9905", "9906"])
    };
    let SearchBody::Candidates {
        candidates,
        balance_error,
        ..
    } = results.into_body()
    else {
        panic!("候補を出す");
    };
    assert_eq!(candidates.items.len(), 2);
    assert_eq!(balance_error.as_deref(), Some("保有の失敗"));
}

#[test]
fn body_without_candidates_is_not_found_unless_the_balance_failed() {
    let results = SearchResults {
        opens_single_candidate: false,
        search_error: None,
        ..everything(&[])
    };
    assert!(matches!(
        results.clone().into_body(),
        SearchBody::BalanceFailed { stock: Some(_), .. }
    ));
    let results = SearchResults {
        balance_error: None,
        ..results
    };
    assert!(matches!(results.into_body(), SearchBody::NotFound));
}

#[test]
fn body_prefers_errors_then_the_stock_then_the_held_list() {
    let results = SearchResults {
        candidates: None,
        ..everything(&[])
    };
    assert!(matches!(
        results.clone().into_body(),
        SearchBody::SearchFailed(message) if message == "検索の失敗"
    ));
    let results = SearchResults {
        search_error: None,
        ..results
    };
    assert!(matches!(
        results.clone().into_body(),
        SearchBody::BalanceFailed { message, .. } if message == "保有の失敗"
    ));
    let results = SearchResults {
        balance_error: None,
        ..results
    };
    assert!(matches!(results.clone().into_body(), SearchBody::Found(_)));
    let results = SearchResults {
        stock: None,
        ..results
    };
    assert!(matches!(results.clone().into_body(), SearchBody::NotFound));
    let results = SearchResults {
        not_found: false,
        ..results
    };
    assert!(matches!(results.clone().into_body(), SearchBody::Loading));
    let results = SearchResults {
        loading: false,
        ..results
    };
    assert!(matches!(
        results.into_body(),
        SearchBody::HeldList(held) if held.len() == 1
    ));
    assert!(matches!(
        SearchResults::default().into_body(),
        SearchBody::Empty
    ));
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
fn submit_target_prefers_candidate_then_input() {
    assert_eq!(
        resolve_submit_target(Some("9905".to_string()), "架空"),
        SubmitTarget::OpenCandidate("9905".to_string())
    );
    assert_eq!(
        resolve_submit_target(None, "  架空  "),
        SubmitTarget::Search("架空".to_string())
    );
    assert_eq!(resolve_submit_target(None, "   "), SubmitTarget::None);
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
