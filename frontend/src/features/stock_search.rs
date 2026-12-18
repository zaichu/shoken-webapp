mod holding;
mod search_state;
mod view;

pub(crate) use view::StockSearchPage;

use crate::api;
use crate::api::dto::StockCandidates;
use crate::api::{ApiClient, ApiError, Stock};
use crate::session;
use crate::session::Generation;
use crate::support::list_search;
use leptos::prelude::*;

#[derive(Clone)]
enum SearchResult {
    Stock(Stock),
    Candidates(StockCandidates),
}

#[derive(Clone)]
enum SearchRequest {
    /// ?code= や候補選択など、完全コードとしての取得
    Stock(String),
    /// 確定の自由入力(検索ボタン・Enter・URL)。内容で単数/候補を振り分ける。数値は候補の表示上限
    Query(String, u16),
    /// 入力中の逐次検索・さらに表示。候補だけを返し、1件でも結果へ飛ばさない
    Live(String, u16),
}

impl SearchRequest {
    fn query(&self) -> &str {
        match self {
            Self::Stock(query) | Self::Query(query, _) | Self::Live(query, _) => query,
        }
    }

    const fn is_live(&self) -> bool {
        matches!(self, Self::Live(_, _))
    }
}

#[derive(Clone, Copy)]
pub struct StockSearch {
    pub stock_code: RwSignal<String>,
    search: Action<SearchRequest, Result<SearchResult, ApiError>>,
    last_request: RwSignal<Option<SearchRequest>>,
    pub candidate_limit: RwSignal<u16>,
    pub has_invalid_code_param: bool,
    fetch_generation: RwSignal<Generation>,
    session: crate::session::SessionStore,
}

impl StockSearch {
    pub fn stock_data(&self) -> Option<Stock> {
        match self.result()?.ok()? {
            SearchResult::Stock(stock) => Some(stock),
            SearchResult::Candidates(_) => None,
        }
    }

    fn candidates(&self) -> Option<StockCandidates> {
        match self.result()?.ok()? {
            SearchResult::Stock(_) => None,
            SearchResult::Candidates(candidates) => Some(candidates),
        }
    }

    fn result(&self) -> Option<Result<SearchResult, ApiError>> {
        self.session
            .is_current(self.fetch_generation.get())
            .then(|| self.search.value().get())
            .flatten()
    }

    pub fn error_message(&self) -> Option<String> {
        self.result()?
            .err()
            .filter(|error| !is_not_found(error))
            .map(|error| error.message())
    }

    pub fn is_not_found(&self) -> bool {
        self.result()
            .and_then(std::result::Result::err)
            .is_some_and(|error| is_not_found(&error))
    }

    fn search_for(&self, query: String) {
        self.candidate_limit.set(holding::CANDIDATE_PAGE_SIZE);
        self.dispatch_search(SearchRequest::Query(query, holding::CANDIDATE_PAGE_SIZE));
    }

    fn search_by_code(&self, code: String) {
        self.dispatch_search(SearchRequest::Stock(code));
    }

    fn search_live(&self, query: String) {
        if !holding::is_live_searchable(&query) {
            return;
        }
        let last = self.last_request.get_untracked();
        let limit = holding::CANDIDATE_PAGE_SIZE;
        let same = last.as_ref().is_some_and(|request| match request {
            SearchRequest::Query(last_query, last_limit)
            | SearchRequest::Live(last_query, last_limit) => {
                last_query == &query && *last_limit == limit
            }
            SearchRequest::Stock(last_code) => last_code == &query,
        });
        if same {
            return;
        }
        self.candidate_limit.set(holding::CANDIDATE_PAGE_SIZE);
        self.dispatch_search(SearchRequest::Live(query, limit));
    }

    fn show_more_candidates(&self) {
        let query = self.last_request.get_untracked().map_or_else(
            || self.stock_code.get_untracked().trim().to_string(),
            |request| request.query().to_string(),
        );
        if query.is_empty() {
            return;
        }
        let next = self
            .candidate_limit
            .get_untracked()
            .saturating_add(holding::CANDIDATE_PAGE_SIZE)
            .min(holding::CANDIDATE_LIMIT_MAX);
        if next <= self.candidate_limit.get_untracked() {
            return;
        }
        self.candidate_limit.set(next);
        self.dispatch_search(SearchRequest::Live(query, next));
    }

    fn first_candidate_code(&self) -> Option<String> {
        self.candidates()
            .and_then(|candidates| candidates.items.first().map(|item| item.code.clone()))
    }

    /// 画面に出ている候補が今の入力のものか確かめてから1件目を返す。
    /// 打ち直してまだ取り直していない古い候補を開かないようにする。
    /// 取得中は表示が前の結果のままなので、1件目を開かず確定検索へ回す
    fn fresh_first_candidate_code(&self) -> Option<String> {
        if self.search.pending().get_untracked() {
            return None;
        }
        let query = self.last_request.get_untracked()?;
        if query.query().trim() != self.stock_code.get_untracked().trim() {
            return None;
        }
        self.first_candidate_code()
    }

    /// 確定の検索だけ取得中か。入力中の逐次検索では入力欄を止めない
    fn is_confirm_pending(&self) -> bool {
        self.search.pending().get()
            && self
                .last_request
                .get()
                .as_ref()
                .is_some_and(|request| !request.is_live())
    }

    /// 失敗したリクエストの種類(単数/候補)を保ったまま再送する
    fn retry_last(&self) {
        if let Some(request) = self.last_request.get_untracked() {
            self.dispatch_search(request);
        }
    }

    fn dispatch_search(&self, request: SearchRequest) {
        // Action::input() は完了後に消えるため再試行用に保持する
        self.last_request.set(Some(request.clone()));
        if self.stock_code.get_untracked() != request.query() {
            self.stock_code.set(request.query().to_string());
        }
        self.fetch_generation
            .set(self.session.generation.get_untracked());
        self.search.dispatch(request);
    }
}

const fn is_not_found(error: &ApiError) -> bool {
    matches!(error, ApiError::Http { status: 404, .. })
}

/// 単数APIの結果が要求したコード自身かを確かめる。
/// 名前部分一致で別銘柄が返ったときは候補検索へ回す
fn is_exact_code_hit(query: &str, stock: &Stock) -> bool {
    stock.code == shared::normalize::normalize_security_code(query)
}

async fn fetch_exact_or_candidates(query: String, limit: u16) -> Result<SearchResult, ApiError> {
    match api::fetch_stock(&query).await {
        Ok(stock) if is_exact_code_hit(&query, &stock) => Ok(SearchResult::Stock(stock)),
        Err(error) if !is_not_found(&error) => Err(error),
        _ => ApiClient::read_client()
            .get_json::<StockCandidates>(
                "/api/v1/stocks/search",
                &[
                    ("query", query.as_str()),
                    ("limit", limit.to_string().as_str()),
                ],
            )
            .await
            .map(SearchResult::Candidates),
    }
}

pub fn use_stock_search() -> StockSearch {
    let (code_param, has_invalid_code_param) = read_code_param();
    let mut initial = code_param.clone();
    let initial_is_code = !initial.is_empty();
    if initial.is_empty() && !has_invalid_code_param {
        initial = read_query_value("query")
            .unwrap_or_default()
            .trim()
            .to_string();
    }
    let session = session::use_session();
    let stock_code = RwSignal::new(initial.clone());
    let fetch_generation = RwSignal::new(session.generation.get_untracked());
    let search = Action::new_unsync(move |request: &SearchRequest| {
        let request = request.clone();
        async move {
            match request {
                // 明示的なコード指定(?code=・候補選択)は単数APIで直接引く。
                // コード不一致・404は候補に切り替える。候補が空なら
                // holding付きのNotFoundになり未収録の保有銘柄も辿れる
                SearchRequest::Stock(code) => {
                    fetch_exact_or_candidates(code, holding::CANDIDATE_PAGE_SIZE).await
                }
                SearchRequest::Query(query, limit)
                    if list_search::is_single_stock_query(&query) =>
                {
                    fetch_exact_or_candidates(query, limit).await
                }
                SearchRequest::Query(query, limit) | SearchRequest::Live(query, limit) => {
                    ApiClient::read_client()
                        .get_json::<StockCandidates>(
                            "/api/v1/stocks/search",
                            &[
                                ("query", query.as_str()),
                                ("limit", limit.to_string().as_str()),
                            ],
                        )
                        .await
                        .map(SearchResult::Candidates)
                }
            }
        }
    });
    let stock_search = StockSearch {
        stock_code,
        search,
        last_request: RwSignal::new(None),
        candidate_limit: RwSignal::new(holding::CANDIDATE_PAGE_SIZE),
        has_invalid_code_param,
        fetch_generation,
        session,
    };
    if !initial.is_empty() {
        if initial_is_code {
            stock_search.search_by_code(initial);
        } else {
            stock_search.search_for(initial);
        }
    }
    stock_search
}

fn read_code_param() -> (String, bool) {
    let raw = read_query_value("code").unwrap_or_default();
    if raw.is_empty() {
        return (String::new(), false);
    }
    let trimmed = raw.trim().to_string();
    if trimmed.is_empty() {
        return (String::new(), false);
    }
    if list_search::is_searchable_code(&trimmed) {
        (trimmed, false)
    } else {
        (String::new(), true)
    }
}

fn read_query_value(key: &str) -> Option<String> {
    let window = web_sys::window()?;
    let search = window.location().search().ok()?;
    let query = search.strip_prefix('?')?;
    for pair in query.split('&') {
        let mut parts = pair.splitn(2, '=');
        if parts.next() == Some(key) {
            let raw = parts.next().unwrap_or("").replace('+', " ");
            return urlencoding::decode(&raw)
                .ok()
                .map(std::borrow::Cow::into_owned);
        }
    }
    None
}

pub(crate) fn url_stock_code() -> String {
    read_code_param().0
}

fn search_path(query: &str) -> String {
    let key = if list_search::is_single_stock_query(query) {
        "code"
    } else {
        "query"
    };
    format!("/search?{key}={}", urlencoding::encode(query))
}

/// 名前などで確定検索して候補が1件だけのとき、一覧を出さず銘柄の結果へ進む。
/// ?code= に置き換えるためコードだけ返す。入力中の逐次検索・コード指定では一覧を残す
fn single_candidate_code(
    request: Option<&SearchRequest>,
    candidates: &StockCandidates,
) -> Option<String> {
    if !matches!(request, Some(SearchRequest::Query(_, _))) {
        return None;
    }
    let [item] = candidates.items.as_slice() else {
        return None;
    };
    Some(item.code.clone())
}

fn navigate_to_search(query: &str) -> bool {
    let Some(current) = use_context::<crate::app::CurrentPath>() else {
        return false;
    };
    let path = search_path(query);
    if current.0.get_untracked() == path {
        return false;
    }
    let Some(history) = web_sys::window().and_then(|window| window.history().ok()) else {
        return false;
    };
    if history
        .push_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&path))
        .is_err()
    {
        return false;
    }
    current.0.set(path);
    true
}

/// 候補1件の名前検索は結果へ置き換える(履歴は残さない)。
/// 戻るで検索前に戻れる。置き換え後は再マウントで ?code= の取得が走る
fn replace_to_search_code(code: &str) {
    let Some(current) = use_context::<crate::app::CurrentPath>() else {
        return;
    };
    let path = format!("/search?code={}", urlencoding::encode(code));
    if current.0.get_untracked() == path {
        return;
    }
    let Some(window) = web_sys::window() else {
        return;
    };
    let Ok(history) = window.history() else {
        return;
    };
    if history
        .replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&path))
        .is_err()
    {
        return;
    }
    current.0.set(path);
    crate::app::scroll_top(&window);
    crate::app::focus_main(&window);
}

#[cfg(test)]
mod tests;
