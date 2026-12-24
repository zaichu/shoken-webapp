use super::super::{SearchRequest, StockSearch, holding};
use crate::session::SessionStore;
use any_spawner::Executor;
use leptos::prelude::*;

#[test]
fn short_input_invalidates_the_pending_request_when_composition_ends() {
    let _ = Executor::init_futures_executor();
    Owner::new().with(|| {
        let session = SessionStore::new();
        let search = StockSearch::new(session, "架".to_string(), false);
        search.last_request.set(Some(SearchRequest::Live(
            "架空".to_string(),
            holding::CANDIDATE_PAGE_SIZE,
        )));
        search.pending.set(true);
        let id = search.request_id.get_untracked();
        let composing = RwSignal::new(true);
        super::watch_live_search(search, composing, RwSignal::new(0));
        Executor::poll_local();
        assert!(search.pending.get_untracked());
        composing.set(false);
        Executor::poll_local();
        assert!(!search.pending.get_untracked());
        assert!(search.last_request.get_untracked().is_none());
        search.finish_search(
            id,
            session.generation.get_untracked(),
            Err(crate::api::ApiError::http(400)),
        );
        assert!(search.error_message().is_none());
    });
}

#[test]
fn a_confirmed_single_character_query_can_load_more_candidates() {
    let _ = Executor::init_futures_executor();
    Owner::new().with(|| {
        let search = StockSearch::new(SessionStore::new(), "架".to_string(), false);
        search.last_request.set(Some(SearchRequest::Query(
            "架".to_string(),
            holding::CANDIDATE_PAGE_SIZE,
        )));
        super::watch_live_search(search, RwSignal::new(false), RwSignal::new(0));
        Executor::poll_local();
        assert!(search.matches_last_request("架"));
        search.show_more_candidates("架");
        assert!(search.pending.get_untracked());
        assert_eq!(
            search.candidate_limit.get_untracked(),
            holding::CANDIDATE_PAGE_SIZE * 2
        );
    });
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
