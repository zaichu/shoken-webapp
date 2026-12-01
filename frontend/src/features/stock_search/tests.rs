use super::*;
use crate::api::dto::SessionUser;
use crate::session::SessionStore;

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

fn search_with(
    value: Option<Result<SearchResult, ApiError>>,
) -> Action<super::SearchRequest, Result<SearchResult, ApiError>> {
    Action::new_local_with_value(value, |request: &super::SearchRequest| {
        let request = request.clone();
        async move {
            Ok(match request {
                super::SearchRequest::Stock(code) => SearchResult::Stock(stock(&code)),
                super::SearchRequest::Query(query, _) | super::SearchRequest::Live(query, _) => {
                    SearchResult::Stock(stock(&query))
                }
            })
        }
    })
}

#[test]
fn candidate_response_keeps_items_and_total_without_selecting_a_stock() {
    let owner = Owner::new();
    owner.with(|| {
        for items in [vec![], vec![stock("9904"), stock("9905")]] {
            let session = SessionStore::new();
            let generation = session.generation.get_untracked();
            let candidate_count = items.len();
            let search = StockSearch {
                stock_code: RwSignal::new("架空".to_string()),
                search: search_with(Some(Ok(SearchResult::Candidates(StockCandidates {
                    items,
                    total: if candidate_count == 0 { 0 } else { 25 },
                    truncated: candidate_count > 0,
                })))),
                has_invalid_code_param: false,
                last_request: RwSignal::new(None),
                candidate_limit: RwSignal::new(super::holding::CANDIDATE_PAGE_SIZE),
                fetch_generation: RwSignal::new(generation),
                session,
            };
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

        let ok = StockSearch {
            stock_code: RwSignal::new(String::new()),
            search: search_with(Some(Ok(SearchResult::Stock(stock("9904"))))),
            has_invalid_code_param: false,
            last_request: RwSignal::new(None),
            candidate_limit: RwSignal::new(super::holding::CANDIDATE_PAGE_SIZE),
            fetch_generation: RwSignal::new(generation),
            session,
        };
        ok.search_for("9904".to_string());
        assert_eq!(ok.stock_code.get_untracked(), "9904");
        assert_eq!(
            ok.stock_data().map(|stock| stock.code),
            Some("9904".to_string())
        );
        assert!(ok.error_message().is_none());
        ok.fetch_generation.set(generation.next());
        assert!(ok.stock_data().is_none());
        assert!(ok.error_message().is_none());

        let err = StockSearch {
            stock_code: RwSignal::new(String::new()),
            search: search_with(Some(Err(ApiError::Http {
                status: 400,
                server_message: Some("取得失敗".to_string()),
            }))),
            has_invalid_code_param: false,
            last_request: RwSignal::new(None),
            candidate_limit: RwSignal::new(super::holding::CANDIDATE_PAGE_SIZE),
            fetch_generation: RwSignal::new(generation),
            session,
        };
        assert!(err.stock_data().is_none());
        assert_eq!(err.error_message().as_deref(), Some("取得失敗"));
        assert!(!err.is_not_found());
        err.fetch_generation.set(generation.next());
        assert!(err.error_message().is_none());

        let not_found = StockSearch {
            stock_code: RwSignal::new(String::new()),
            search: search_with(Some(Err(ApiError::http(404)))),
            has_invalid_code_param: false,
            last_request: RwSignal::new(None),
            candidate_limit: RwSignal::new(super::holding::CANDIDATE_PAGE_SIZE),
            fetch_generation: RwSignal::new(generation),
            session,
        };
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
fn single_candidate_jump_only_for_single_item_query_search() {
    let query_request = super::SearchRequest::Query("架空".to_string(), 20);
    assert_eq!(
        super::single_candidate_code(Some(&query_request), &candidates_with(&["9905"])),
        Some("9905".to_string())
    );
    assert_eq!(
        super::single_candidate_code(Some(&query_request), &candidates_with(&[])),
        None
    );
    assert_eq!(
        super::single_candidate_code(Some(&query_request), &candidates_with(&["9905", "9906"])),
        None
    );
    let stock_request = super::SearchRequest::Stock("9905".to_string());
    assert_eq!(
        super::single_candidate_code(Some(&stock_request), &candidates_with(&["9905"])),
        None
    );
    let live_request = super::SearchRequest::Live("架空".to_string(), 20);
    assert_eq!(
        super::single_candidate_code(Some(&live_request), &candidates_with(&["9905"])),
        None
    );
    assert_eq!(
        super::single_candidate_code(None, &candidates_with(&["9905"])),
        None
    );
}
