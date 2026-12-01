#[test]
fn search_body_state_prefers_search_error_first() {
    assert_eq!(
        super::resolve_search_body_state(true, true, true, true, true),
        super::SearchBodyState::SearchFailed
    );
    assert_eq!(
        super::resolve_search_body_state(true, false, false, false, false),
        super::SearchBodyState::SearchFailed
    );
}

#[test]
fn search_body_state_prefers_balance_error_over_result() {
    assert_eq!(
        super::resolve_search_body_state(false, true, true, false, false),
        super::SearchBodyState::BalanceFailed
    );
    assert_eq!(
        super::resolve_search_body_state(false, true, false, true, false),
        super::SearchBodyState::BalanceFailed
    );
}

#[test]
fn search_body_state_orders_found_not_found_initial_loading() {
    assert_eq!(
        super::resolve_search_body_state(false, false, true, true, true),
        super::SearchBodyState::Found
    );
    assert_eq!(
        super::resolve_search_body_state(false, false, false, true, true),
        super::SearchBodyState::NotFound
    );
    assert_eq!(
        super::resolve_search_body_state(false, false, false, false, false),
        super::SearchBodyState::Initial
    );
    assert_eq!(
        super::resolve_search_body_state(false, false, false, false, true),
        super::SearchBodyState::Loading
    );
}

fn stock(code: &str, name: &str) -> crate::api::dto::Stock {
    crate::api::dto::Stock {
        code: code.to_string(),
        name: name.to_string(),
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

fn candidates(total: u64, truncated: bool, codes: &[&str]) -> crate::api::dto::StockCandidates {
    crate::api::dto::StockCandidates {
        items: codes.iter().map(|code| stock(code, "架空")).collect(),
        total,
        truncated,
    }
}

#[test]
fn status_announces_truncated_candidates_with_total_count() {
    let message =
        super::search_status_message(Some(&candidates(25, true, &["9905", "9906"])), None, false)
            .unwrap();
    assert_eq!(message, crate::ui::labels::count(25));
}

#[test]
fn status_announces_plain_count_for_short_candidate_list() {
    let message =
        super::search_status_message(Some(&candidates(2, false, &["9905", "9906"])), None, false)
            .unwrap();
    assert_eq!(message, crate::ui::labels::count(2));
}

#[test]
fn status_announces_single_stock_as_one_result() {
    let found = stock("9905", "架空ゲーム");
    let message = super::search_status_message(None, Some(&found), false).unwrap();
    assert_eq!(message, crate::ui::labels::count(1));
}

#[test]
fn status_announces_not_found_and_stays_silent_without_results() {
    let message = super::search_status_message(None, None, true).unwrap();
    assert_eq!(message, crate::ui::labels::count(0));
    let empty_candidates =
        super::search_status_message(Some(&candidates(0, false, &[])), None, false).unwrap();
    assert_eq!(empty_candidates, crate::ui::labels::count(0));
    assert!(super::search_status_message(None, None, false).is_none());
}
