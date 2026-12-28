use super::*;
use crate::api::dto::SessionUser;
use crate::session::SessionStore;

#[test]
fn detail_urls_preserve_the_list_source_and_loaded_limit() {
    let holdings = DetailList::Holdings;
    assert_eq!(DetailList::from_path("/search?code=9905"), holdings);
    assert_eq!(DetailList::from_path("/search?code=9905&query="), holdings);
    assert_eq!(
        DetailList::from_path("/search?code=9905&query=ABCD"),
        DetailList::Results("ABCD".into(), 20)
    );
    assert_eq!(holdings.href("9905"), "/search?code=9905");
    assert!(same_detail_list("/search?code=9905", "/search?code=9906"));
    assert!(!same_detail_list("/search", "/search?code=9906"));

    let results = DetailList::candidates("架空 + A&B", 40);
    let path = results.href("9905");
    assert_eq!(DetailList::from_path(&path), results);
    assert!(same_detail_list(&path, &results.href("9906")));
    assert!(!same_detail_list(&path, &holdings.href("9905")));
    assert!(!same_detail_list(
        &path,
        &DetailList::candidates("架空", 40).href("9906")
    ));
    assert_eq!(
        DetailList::from_path("/search?code=9905&query=99&limit=999"),
        DetailList::Results("99".into(), 100)
    );
}

#[test]
fn submitted_codes_and_names_use_different_search_paths() {
    assert_eq!(super::search_path("9905"), "/search?code=9905");
    assert_eq!(
        super::search_path("架空"),
        format!("/search?query={}", urlencoding::encode("架空"))
    );
}

#[test]
fn single_stock_path_only_for_complete_codes() {
    for query in ["9905", "BRK.B", "993A"] {
        assert!(
            crate::support::list_search::is_single_stock_query(query),
            "{query}"
        );
    }
    for query in ["", "99", "990", "TOYOTA", "架空", "9905 ", " 9905", "AB123"] {
        assert!(
            !crate::support::list_search::is_single_stock_query(query),
            "{query}"
        );
    }
    assert_eq!(super::search_path("99"), "/search?query=99");
    assert_eq!(super::search_path("TOYOTA"), "/search?query=TOYOTA");
}

#[test]
fn single_query_uses_code_path() {
    for query in ["9905", "BRK.B", "993A", "99", "TOYOTA", "AB123", "", "架空"] {
        let single = crate::support::list_search::is_single_stock_query(query);
        if single {
            assert!(crate::support::list_search::is_searchable_code(query));
            assert_eq!(
                super::search_path(query),
                format!("/search?code={}", urlencoding::encode(query))
            );
        } else {
            assert_eq!(
                super::search_path(query),
                format!("/search?query={}", urlencoding::encode(query))
            );
        }
    }
}

#[test]
fn exact_code_hit_compares_normalized_codes() {
    fn stock_with(code: &str) -> super::Stock {
        super::Stock {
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
    assert!(super::is_exact_code_hit("AB12", &stock_with("AB12")));
    assert!(super::is_exact_code_hit("ab12", &stock_with("AB12")));
    assert!(!super::is_exact_code_hit("AB99", &stock_with("AB12")));
    assert!(!super::is_exact_code_hit("9905", &stock_with("AB12")));
}

fn user(id: &str) -> SessionUser {
    SessionUser {
        id: id.to_string(),
        email: format!("{id}@example.com"),
        name: None,
        picture_url: None,
    }
}

#[test]
fn stale_search_result_is_rejected_after_same_or_different_user_login() {
    let owner = Owner::new();
    owner.with(|| {
        for next_user in [user("alice"), user("bob")] {
            let session = SessionStore::new();
            session.user.set(Some(user("alice")));
            let fetch_generation = session.generation.get_untracked();

            session.mark_unauthenticated();
            session.user.set(Some(next_user));

            assert!(!session.is_current(fetch_generation));
        }
    });
}

#[test]
fn search_result_applies_within_the_same_generation() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let generation = session.generation.get_untracked();
        assert!(session.is_current(generation));
    });
}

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

fn search_with(session: SessionStore, value: Result<SearchResult, ApiError>) -> StockSearch {
    let search = StockSearch::new(session, String::new(), false);
    search.response.set(Some(value));
    search
}

#[test]
fn late_responses_cannot_finish_a_new_search_or_restore_cleared_candidates() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        let generation = session.generation.get_untracked();
        let search = StockSearch::new(session, String::new(), false);
        search.search_live("架空".to_string());
        let first = search.request_id.get_untracked();
        search.clear_search();
        search.search_live("架空".to_string());
        let latest = search.request_id.get_untracked();
        let candidates = || {
            Ok(SearchResult::Candidates(
                "架空".into(),
                self::candidates_with(&["9906"]),
            ))
        };
        search.finish_search(first, generation, candidates());
        assert!(search.pending.get_untracked());
        assert!(search.candidates().is_none());
        search.finish_search(latest, generation, candidates());
        search.finish_search(first, generation, Err(ApiError::http(400)));
        assert_eq!(search.fresh_first_candidate_code().as_deref(), Some("9906"));

        search.search_for("架空".to_string(), 20);
        assert!(search.is_confirm_pending());
        assert!(search.candidates().is_none());
        let confirm = search.request_id.get_untracked();
        search.clear_search();
        search.finish_search(confirm, generation, candidates());
        assert!(!search.is_confirm_pending());
        assert!(search.candidates().is_none());
    });
}

#[test]
fn candidate_response_keeps_items_and_total_without_selecting_a_stock() {
    let owner = Owner::new();
    owner.with(|| {
        for items in [vec![], vec![stock("9904"), stock("9905")]] {
            let session = SessionStore::new();
            let generation = session.generation.get_untracked();
            let candidate_count = items.len();
            let search = self::search_with(
                session,
                Ok(SearchResult::Candidates(
                    "架空".into(),
                    StockCandidates {
                        items,
                        total: if candidate_count == 0 { 0 } else { 25 },
                        truncated: candidate_count > 0,
                    },
                )),
            );
            let candidates = search.candidates().unwrap();
            assert_eq!(candidates.items.len(), candidate_count);
            assert_eq!(candidates.total, if candidate_count == 0 { 0 } else { 25 });
            assert_eq!(candidates.truncated, candidate_count > 0);
            assert!(search.stock_data().is_none());
            assert!(search.error_message().is_none());
            search.fetch_generation.set(generation.next());
            assert!(search.candidates().is_none());
        }
    });
}

#[test]
fn stock_data_and_error_message_follow_result_and_generation() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let generation = session.generation.get_untracked();

        let ok = self::search_with(session, Ok(SearchResult::Stock(self::stock("9904"))));
        assert_eq!(
            ok.stock_data().map(|stock| stock.code),
            Some("9904".to_string())
        );
        assert!(ok.error_message().is_none());
        ok.fetch_generation.set(generation.next());
        assert!(ok.stock_data().is_none());
        assert!(ok.error_message().is_none());
        ok.search_for("9904".to_string(), 20);
        assert_eq!(ok.stock_code.get_untracked(), "9904");
        assert!(ok.pending.get_untracked());

        let err = self::search_with(
            session,
            Err(ApiError::Http {
                status: 400,
                server_message: Some("取得失敗".to_string()),
            }),
        );
        assert!(err.stock_data().is_none());
        assert_eq!(
            err.error_message(),
            Some(ApiError::http(400).user_message())
        );
        assert!(!err.is_not_found());
        err.fetch_generation.set(generation.next());
        assert!(err.error_message().is_none());

        let not_found = self::search_with(session, Err(ApiError::http(404)));
        assert!(not_found.stock_data().is_none());
        assert!(not_found.error_message().is_none());
        assert!(not_found.is_not_found());
        not_found.fetch_generation.set(generation.next());
        assert!(!not_found.is_not_found());
    });
}

fn candidates_with(codes: &[&str]) -> StockCandidates {
    StockCandidates {
        items: codes.iter().map(|code| stock(code)).collect(),
        total: codes.len() as u64,
        truncated: false,
    }
}

#[test]
fn selecting_a_result_keeps_the_search_term_separate_from_the_stock_code() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        let generation = session.generation.get_untracked();
        let search = StockSearch::new(session, "9905".into(), false);
        let list = DetailList::candidates("架空", 20);
        search.open_detail("9905".into(), list.clone());
        search.finish_search(
            search.request_id.get_untracked(),
            generation,
            Ok(SearchResult::Candidates(
                "架空".into(),
                candidates_with(&["9905", "9906"]),
            )),
        );
        assert_eq!(search.stock_code.get_untracked(), "架空");
        assert_eq!(search.stock_data().unwrap().code, "9905");
        search.open_detail("9906".into(), list);
        assert_eq!(search.stock_code.get_untracked(), "架空");
        assert_eq!(search.stock_data().unwrap().code, "9906");
        search.open_detail("9905".into(), DetailList::Holdings);
        assert_eq!(search.stock_code.get_untracked(), "9905");
    });
}

#[test]
fn only_the_latest_candidates_with_matching_query_limit_and_generation_are_restored() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = Owner::new();
    owner.with(|| {
        provide_context(crate::app::PageStates::default());
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let generation = session.generation.get_untracked();
        let new_search = || StockSearch::new(session, String::new(), false);
        let restore = |query: &str, limit| {
            let search = new_search();
            search.search_for(query.to_string(), limit);
            assert!(search.is_confirm_pending());
            search
        };
        let result = |code| {
            Ok(SearchResult::Candidates(
                "架空".into(),
                candidates_with(&["9905", code]),
            ))
        };
        let first = new_search();
        first.search_live("架空".to_string());
        first.finish_search(first.request_id.get_untracked(), generation, result("9906"));
        let detail = new_search();
        detail.search_by_code("9905".to_string());
        detail.finish_search(
            detail.request_id.get_untracked(),
            generation,
            Ok(SearchResult::Stock(stock("9905"))),
        );
        assert!(restore("別名", 20).candidates().is_none());
        assert!(restore("架空", 40).candidates().is_none());
        let back = restore("架空", 20);
        assert_eq!(back.candidates().unwrap().items[1].code, "9906");
        back.finish_search(back.request_id.get_untracked(), generation, result("9907"));
        assert_eq!(back.candidates().unwrap().items[1].code, "9907");
        back.show_more_candidates("架空");
        back.finish_search(back.request_id.get_untracked(), generation, result("9908"));
        assert!(restore("架空", 20).candidates().is_none());
        let more = restore("架空", 40);
        assert_eq!(more.candidates().unwrap().items[1].code, "9908");

        session.mark_unauthenticated();
        session.user.set(Some(user("bob")));
        assert!(more.candidates().is_none());
        assert!(restore("架空", 40).candidates().is_none());
        let other = restore("別名", 20);
        other.finish_search(
            other.request_id.get_untracked(),
            session.generation.get_untracked(),
            result("9909"),
        );
        more.finish_search(more.request_id.get_untracked(), generation, result("9910"));
        assert_eq!(
            restore("別名", 20).candidates().unwrap().items[1].code,
            "9909"
        );
    });
}

#[test]
fn single_candidate_jump_only_for_single_item_query_search() {
    let single_code = |request: Option<&super::SearchRequest>, candidates: &StockCandidates| {
        super::single_candidate(request, candidates).map(|stock| stock.code.clone())
    };
    let query_request = super::SearchRequest::Query("架空".to_string(), 20);
    assert_eq!(
        single_code(Some(&query_request), &candidates_with(&["9905"])),
        Some("9905".to_string())
    );
    assert_eq!(
        single_code(Some(&query_request), &candidates_with(&[])),
        None
    );
    assert_eq!(
        single_code(Some(&query_request), &candidates_with(&["9905", "9906"])),
        None
    );
    let stock_request = super::SearchRequest::Stock("9905".to_string());
    assert_eq!(
        single_code(Some(&stock_request), &candidates_with(&["9905"])),
        None
    );
    let live_request = super::SearchRequest::Live("架空".to_string(), 20);
    assert_eq!(
        single_code(Some(&live_request), &candidates_with(&["9905"])),
        None
    );
    assert_eq!(single_code(None, &candidates_with(&["9905"])), None);
}

#[test]
fn only_a_live_name_search_with_choices_is_kept_for_going_back() {
    let live = |query: &str| super::SearchRequest::Live(query.to_string(), 20);
    let two = candidates_with(&["9905", "9906"]);
    assert_eq!(
        super::returnable_path(Some(&live("架空")), &two),
        Some(super::search_path("架空"))
    );
    let more = super::SearchRequest::Live("架空".to_string(), 40);
    assert_eq!(
        super::returnable_path(Some(&more), &two),
        Some(format!("{}&limit=40", super::search_path("架空")))
    );
    assert_eq!(super::returnable_path(Some(&live("9905")), &two), None);
    assert_eq!(
        super::returnable_path(Some(&live("架空")), &candidates_with(&["9905"])),
        None
    );
    let confirmed = super::SearchRequest::Query("架空".to_string(), 20);
    assert_eq!(super::returnable_path(Some(&confirmed), &two), None);
}

#[test]
fn more_candidates_are_offered_only_up_to_the_api_limit() {
    let candidates = |count: u16, truncated| StockCandidates {
        items: (0..count).map(|code| stock(&code.to_string())).collect(),
        total: 101,
        truncated,
    };
    assert!(super::holding::has_more_candidates(&candidates(80, true)));
    assert!(!super::holding::has_more_candidates(&candidates(100, true)));
    assert!(!super::holding::has_more_candidates(&candidates(80, false)));
}
