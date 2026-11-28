mod holding;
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
    /// 自由入力。内容で単数/候補を振り分ける
    Query(String),
}

impl SearchRequest {
    fn query(&self) -> &str {
        match self {
            Self::Stock(query) | Self::Query(query) => query,
        }
    }
}

#[derive(Clone, Copy)]
pub struct StockSearch {
    pub stock_code: RwSignal<String>,
    search: Action<SearchRequest, Result<SearchResult, ApiError>>,
    last_request: RwSignal<Option<SearchRequest>>,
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
        self.dispatch_search(SearchRequest::Query(query));
    }

    fn search_by_code(&self, code: String) {
        self.dispatch_search(SearchRequest::Stock(code));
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
        self.stock_code.set(request.query().to_string());
        self.fetch_generation
            .set(self.session.generation.get_untracked());
        self.search.dispatch(request);
    }
}

const fn is_not_found(error: &ApiError) -> bool {
    matches!(error, ApiError::Http { status: 404, .. })
}

/// 単数APIで直接引くのは完全なコードらしい入力だけにする。
/// 英字を含む断片や4桁未満の数字は候補検索に回す(単数APIは完全一致のみのため)
fn is_single_stock_query(query: &str) -> bool {
    if query.is_empty() {
        return false;
    }
    if !query.chars().all(|c| c.is_ascii_alphanumeric() || c == '.') {
        return false;
    }
    if query.contains('.') {
        // ドット付き(BRK.Bなど)は完全コードの可能性があるため単数APIへ
        return true;
    }
    if query.chars().any(|c| c.is_ascii_alphabetic()) {
        // 英字を含む4桁は実在コードの可能性があるため単数APIを先に試す
        return query.len() == 4;
    }
    query.chars().all(|c| c.is_ascii_digit()) && query.len() >= 4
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
                // ?code= や候補選択など明示的なコード指定は単数APIで直接引く。
                // 見つからなければ候補に切り替える。候補が空なら
                // holding付きのNotFoundになり未収録の保有銘柄も辿れる
                SearchRequest::Stock(code) => match api::fetch_stock(&code).await {
                    ok @ Ok(_) => ok.map(SearchResult::Stock),
                    Err(error) if is_not_found(&error) => ApiClient::read_client()
                        .get_json::<StockCandidates>("/api/v1/stocks/search", &[("query", &code)])
                        .await
                        .map(SearchResult::Candidates),
                    Err(error) => Err(error),
                },
                SearchRequest::Query(query) if is_single_stock_query(&query) => {
                    // 完全一致らしい入力は単数APIを先に試し、外れたら候補にフォールバックする
                    match api::fetch_stock(&query).await {
                        ok @ Ok(_) => ok.map(SearchResult::Stock),
                        Err(error) if is_not_found(&error) => ApiClient::read_client()
                            .get_json::<StockCandidates>(
                                "/api/v1/stocks/search",
                                &[("query", &query)],
                            )
                            .await
                            .map(SearchResult::Candidates),
                        Err(error) => Err(error),
                    }
                }
                SearchRequest::Query(query) => ApiClient::read_client()
                    .get_json::<StockCandidates>("/api/v1/stocks/search", &[("query", &query)])
                    .await
                    .map(SearchResult::Candidates),
            }
        }
    });
    let stock_search = StockSearch {
        stock_code,
        search,
        last_request: RwSignal::new(None),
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
    let key = if is_single_stock_query(query) {
        "code"
    } else {
        "query"
    };
    format!("/search?{key}={}", urlencoding::encode(query))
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

#[cfg(test)]
mod tests;
