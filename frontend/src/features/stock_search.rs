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
use crate::urls;
use leptos::prelude::*;

#[derive(Clone)]
enum SearchResult {
    Stock(Stock),
    Candidates(String, StockCandidates),
}

#[derive(Clone)]
enum SearchRequest {
    /// 完全コードとしての取得
    Stock(String),
    Selection {
        code: String,
        query: String,
        limit: u16,
    },
    /// 確定の自由入力(Enter・URL)。内容で単数/候補を振り分ける。数値は候補の表示上限
    Query(String, u16),
    /// 入力中の逐次検索・さらに表示。候補だけを返し、1件でも結果へ飛ばさない
    Live(String, u16),
}

impl SearchRequest {
    fn query(&self) -> &str {
        match self {
            Self::Selection { query, .. }
            | Self::Stock(query)
            | Self::Query(query, _)
            | Self::Live(query, _) => query,
        }
    }
}

pub(crate) struct SavedCandidates {
    generation: Generation,
    query: String,
    limit: u16,
    candidates: StockCandidates,
}

#[derive(Clone, Copy)]
pub struct StockSearch {
    saved: StoredValue<Option<SavedCandidates>>,
    pub stock_code: RwSignal<String>,
    response: RwSignal<Option<Result<SearchResult, ApiError>>>,
    request_id: RwSignal<u64>,
    pending: RwSignal<bool>,
    last_request: RwSignal<Option<SearchRequest>>,
    pub candidate_limit: RwSignal<u16>,
    pub has_invalid_code_param: bool,
    fetch_generation: RwSignal<Generation>,
    session: crate::session::SessionStore,
}

impl StockSearch {
    fn new(session: session::SessionStore, initial: String, has_invalid_code_param: bool) -> Self {
        Self {
            saved: use_context::<crate::app::PageStates>()
                .unwrap_or_default()
                .search_candidates,
            stock_code: RwSignal::new(initial),
            response: RwSignal::new(None),
            request_id: RwSignal::new(0),
            pending: RwSignal::new(false),
            last_request: RwSignal::new(None),
            candidate_limit: RwSignal::new(holding::CANDIDATE_PAGE_SIZE),
            has_invalid_code_param,
            fetch_generation: RwSignal::new(session.generation.get_untracked()),
            session,
        }
    }

    pub fn stock_data(&self) -> Option<Stock> {
        match self.result()?.ok()? {
            SearchResult::Stock(stock) => Some(stock),
            SearchResult::Candidates(..) => None,
        }
    }

    fn candidates(&self) -> Option<StockCandidates> {
        match self.result()?.ok()? {
            SearchResult::Stock(_) => None,
            SearchResult::Candidates(_, candidates) => Some(candidates),
        }
    }

    fn candidate_query(&self) -> Option<String> {
        self.response.with(|response| match response {
            Some(Ok(SearchResult::Candidates(query, _))) => Some(query.clone()),
            _ => None,
        })
    }

    fn result(&self) -> Option<Result<SearchResult, ApiError>> {
        (self.session.generation.get() == self.fetch_generation.get())
            .then(|| self.response.get())
            .flatten()
    }

    pub fn error_message(&self) -> Option<String> {
        self.result()?
            .err()
            .filter(|error| !is_not_found(error))
            .map(|error| error.user_message())
    }

    pub fn is_not_found(&self) -> bool {
        self.result()
            .and_then(std::result::Result::err)
            .is_some_and(|error| is_not_found(&error))
    }

    fn search_for(&self, query: String, limit: u16) {
        self.candidate_limit.set(limit);
        self.dispatch_search(SearchRequest::Query(query, limit));
    }

    fn search_by_code(&self, code: String) {
        self.candidate_limit.set(holding::CANDIDATE_PAGE_SIZE);
        self.dispatch_search(SearchRequest::Stock(code));
    }

    fn open_detail(&self, code: String, source: DetailList) {
        match source {
            DetailList::Holdings => self.search_by_code(code),
            DetailList::Results(query, limit) => {
                self.dispatch_search(SearchRequest::Selection { code, query, limit });
            }
        }
    }

    fn search_live(&self, query: String) {
        if !holding::is_live_searchable(&query) {
            return;
        }
        if self.matches_last_request(&query) {
            return;
        }
        let limit = holding::CANDIDATE_PAGE_SIZE;
        self.candidate_limit.set(limit);
        self.dispatch_search(SearchRequest::Live(query, limit));
    }

    fn matches_last_request(&self, query: &str) -> bool {
        self.last_request.with_untracked(|last| {
            last.as_ref()
                .is_some_and(|request| request.query() == query)
        })
    }

    fn show_more_candidates(&self, query: &str) {
        let next = self
            .candidate_limit
            .get_untracked()
            .saturating_add(holding::CANDIDATE_PAGE_SIZE)
            .min(holding::CANDIDATE_LIMIT_MAX);
        if next <= self.candidate_limit.get_untracked() {
            return;
        }
        self.candidate_limit.set(next);
        self.dispatch_search(SearchRequest::Live(query.to_string(), next));
    }

    fn first_candidate_code(&self) -> Option<String> {
        self.candidates()
            .and_then(|candidates| candidates.items.first().map(|item| item.code.clone()))
    }

    /// 画面に出ている候補が今の入力のものか確かめてから1件目を返す。
    /// 打ち直してまだ取り直していない古い候補を開かないようにする。
    /// 取得中は表示が前の結果のままなので、1件目を開かず確定検索へ回す
    fn fresh_first_candidate_code(&self) -> Option<String> {
        if self.pending.get_untracked() {
            return None;
        }
        search_state::fresh_first_candidate_code(
            false,
            untrack(|| self.candidate_query()).as_deref(),
            &self.stock_code.get_untracked(),
            self.first_candidate_code(),
        )
    }

    /// 確定の検索だけ取得中か。入力中の逐次検索では入力欄を止めない
    fn is_confirm_pending(&self) -> bool {
        search_state::is_confirm_pending(self.pending.get(), self.last_request.get().as_ref())
    }

    /// 失敗したリクエストの種類(単数/候補)を保ったまま再送する
    fn retry_last(&self) {
        if let Some(request) = self.last_request.get_untracked() {
            self.dispatch_search(request);
        }
    }

    fn saved_candidates(&self, query: &str, limit: u16) -> Option<StockCandidates> {
        let generation = self.session.generation.get_untracked();
        self.saved.with_value(|saved| {
            saved
                .as_ref()
                .filter(|saved| {
                    saved.generation == generation && saved.query == query && saved.limit == limit
                })
                .map(|saved| saved.candidates.clone())
        })
    }

    fn dispatch_search(&self, request: SearchRequest) {
        let id = self.request_id.get_untracked() + 1;
        self.request_id.set(id);
        self.pending.set(true);
        let generation = self.session.generation.get_untracked();
        match &request {
            SearchRequest::Live(_, _) | SearchRequest::Selection { .. } => {}
            SearchRequest::Stock(_) => {
                if !matches!(
                    self.last_request.get_untracked(),
                    Some(SearchRequest::Stock(_))
                ) {
                    self.response.set(None);
                }
            }
            SearchRequest::Query(query, limit) => {
                self.response.set(
                    self.saved_candidates(query, *limit)
                        .filter(|items| items.items.len() > 1)
                        .map(|items| Ok(SearchResult::Candidates(query.clone(), items))),
                );
            }
        }
        self.last_request.set(Some(request.clone()));
        if self.stock_code.get_untracked() != request.query() {
            self.stock_code.set(request.query().to_string());
        }
        if let SearchRequest::Selection { code, query, limit } = &request
            && let Some(stock) = self
                .saved_candidates(query, *limit)
                .and_then(|items| items.items.into_iter().find(|item| item.code == *code))
        {
            self.finish_search(id, generation, Ok(SearchResult::Stock(stock)));
            return;
        }
        let search = *self;
        leptos::task::spawn_local(async move {
            let result = self::fetch_search(request).await;
            search.finish_search(id, generation, result);
        });
    }

    fn finish_search(
        &self,
        id: u64,
        generation: Generation,
        mut result: Result<SearchResult, ApiError>,
    ) {
        if self.request_id.try_get_untracked() != Some(id) || !self.session.is_current(generation) {
            return;
        }
        if let Ok(SearchResult::Candidates(_, candidates)) = &result
            && let Some(request) = self.last_request.get_untracked()
        {
            let (query, limit) = match &request {
                SearchRequest::Live(query, limit)
                | SearchRequest::Query(query, limit)
                | SearchRequest::Selection { query, limit, .. } => (query.clone(), *limit),
                SearchRequest::Stock(code) => (code.clone(), holding::CANDIDATE_PAGE_SIZE),
            };
            self.saved.set_value(Some(SavedCandidates {
                generation,
                query,
                limit,
                candidates: candidates.clone(),
            }));
            if let SearchRequest::Selection { code, .. } = request {
                let Some(stock) = candidates.items.iter().find(|item| item.code == code) else {
                    let search = *self;
                    leptos::task::spawn_local(async move {
                        let result = self::fetch_exact_stock(&code).await;
                        search.finish_search(id, generation, result);
                    });
                    return;
                };
                result = Ok(SearchResult::Stock(stock.clone()));
            }
        }
        self.fetch_generation.set(generation);
        self.response.set(Some(result));
        self.pending.set(false);
    }

    /// 候補1件の名前検索は結果へ置き換える(履歴は残さない)。戻るで検索前に戻れる
    fn show_single_candidate(&self, stock: Stock) {
        let Some(current) = use_context::<crate::app::CurrentPath>() else {
            return;
        };
        current.replace(format!("/search?code={}", urlencoding::encode(&stock.code)));
        self.stock_code.set(stock.code.clone());
        self.last_request
            .set(Some(SearchRequest::Stock(stock.code.clone())));
        self.response.set(Some(Ok(SearchResult::Stock(stock))));
        if let Some(window) = web_sys::window() {
            crate::app::scroll_top(&window);
        }
    }

    /// 銘柄の詳細を見ている途中の検索では、その銘柄の履歴を残すため置き換えない
    fn keep_query_in_history(&self) {
        if !self::url_stock_code().is_empty() {
            return;
        }
        let Some(current) = use_context::<crate::app::CurrentPath>() else {
            return;
        };
        let Some(candidates) = untrack(|| self.candidates()) else {
            return;
        };
        self.last_request.with_untracked(|request| {
            if let Some(path) = self::returnable_path(request.as_ref(), &candidates) {
                current.replace(path);
            }
        });
    }

    /// 検索をやめたら検索語を履歴から外し、詳細から戻ったときに保有一覧を出す。
    /// 銘柄コードは、打ち替えて検索したあと元の銘柄へ戻れるよう、欄が空のときだけ外す
    fn forget_search_in_history(is_empty: bool) {
        let Some(current) = use_context::<crate::app::CurrentPath>() else {
            return;
        };
        let forget = if self::url_stock_code().is_empty() {
            self::read_query_value("query").is_some()
        } else {
            is_empty
        };
        if forget {
            current.replace("/search".to_string());
        }
    }

    fn clear_search(&self) {
        self.request_id.update(|id| *id += 1);
        self.last_request.set(None);
        self.response.set(None);
        self.pending.set(false);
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

async fn fetch_exact_stock(query: &str) -> Result<SearchResult, ApiError> {
    let stock = api::fetch_stock(query).await?;
    if is_exact_code_hit(query, &stock) {
        Ok(SearchResult::Stock(stock))
    } else {
        Err(ApiError::Http {
            status: 404,
            server_message: None,
        })
    }
}

async fn fetch_exact_or_candidates(query: String, limit: u16) -> Result<SearchResult, ApiError> {
    match self::fetch_exact_stock(&query).await {
        Err(error) if is_not_found(&error) => ApiClient::read_client()
            .get_json::<StockCandidates>(
                "/api/v1/stocks/search",
                &[
                    ("query", query.as_str()),
                    ("limit", limit.to_string().as_str()),
                ],
            )
            .await
            .map(|candidates| SearchResult::Candidates(query, candidates)),
        result => result,
    }
}

async fn fetch_search(request: SearchRequest) -> Result<SearchResult, ApiError> {
    match request {
        SearchRequest::Stock(code) => {
            self::fetch_exact_or_candidates(code, holding::CANDIDATE_PAGE_SIZE).await
        }
        SearchRequest::Query(query, limit) if list_search::is_single_stock_query(&query) => {
            self::fetch_exact_or_candidates(query, limit).await
        }
        SearchRequest::Selection { query, limit, .. }
        | SearchRequest::Query(query, limit)
        | SearchRequest::Live(query, limit) => ApiClient::read_client()
            .get_json::<StockCandidates>(
                "/api/v1/stocks/search",
                &[
                    ("query", query.as_str()),
                    ("limit", limit.to_string().as_str()),
                ],
            )
            .await
            .map(|candidates| SearchResult::Candidates(query, candidates)),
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
    let stock_search = StockSearch::new(
        session::use_session(),
        initial.clone(),
        has_invalid_code_param,
    );
    if !initial.is_empty() {
        if initial_is_code {
            stock_search.open_detail(
                initial,
                DetailList::from_path(&crate::app::current_location()),
            );
        } else {
            stock_search.search_for(initial, candidate_limit(&crate::app::current_location()));
        }
    }
    stock_search
}

fn candidate_limit(path: &str) -> u16 {
    urls::tab_query_value(path, "limit")
        .and_then(|limit| limit.parse::<u16>().ok())
        .unwrap_or(holding::CANDIDATE_PAGE_SIZE)
        .clamp(holding::CANDIDATE_PAGE_SIZE, holding::CANDIDATE_LIMIT_MAX)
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
    urls::tab_query_value(&crate::app::current_location(), key)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DetailList {
    Holdings,
    Results(String, u16),
}

impl DetailList {
    fn candidates(query: &str, limit: u16) -> Self {
        if query.is_empty() {
            Self::Holdings
        } else {
            Self::Results(query.to_string(), limit)
        }
    }

    fn from_path(path: &str) -> Self {
        let query = urls::tab_query_value(path, "query").unwrap_or_default();
        Self::candidates(query.trim(), candidate_limit(path))
    }

    fn href(&self, code: &str) -> String {
        let mut path = format!("/search?code={}", urlencoding::encode(code));
        if let Self::Results(query, limit) = self {
            use std::fmt::Write;
            let _ = write!(path, "&query={}", urlencoding::encode(query));
            if *limit > holding::CANDIDATE_PAGE_SIZE {
                let _ = write!(path, "&limit={limit}");
            }
        }
        path
    }
}

pub(crate) fn same_detail_list(from: &str, to: &str) -> bool {
    [from, to].iter().all(|path| {
        crate::app::pathname_of(path) == "/search"
            && urls::tab_query_value(path, "code")
                .is_some_and(|code| list_search::is_searchable_code(&code))
    }) && DetailList::from_path(from) == DetailList::from_path(to)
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
/// 入力中の逐次検索・コード指定では一覧を残す
const fn single_candidate<'a>(
    request: Option<&SearchRequest>,
    candidates: &'a StockCandidates,
) -> Option<&'a Stock> {
    if !matches!(request, Some(SearchRequest::Query(_, _))) {
        return None;
    }
    let [item] = candidates.items.as_slice() else {
        return None;
    };
    Some(item)
}

/// 逐次検索・さらに表示の候補から詳細へ進むとき、戻る操作で同じ候補へ帰れる URL。
/// 1件だけのときは戻っても詳細へ進んでしまうため残さない
fn returnable_path(
    request: Option<&SearchRequest>,
    candidates: &StockCandidates,
) -> Option<String> {
    match request {
        Some(SearchRequest::Live(query, limit))
            if candidates.items.len() > 1 && !list_search::is_single_stock_query(query) =>
        {
            let path = self::search_path(query);
            Some(if *limit > holding::CANDIDATE_PAGE_SIZE {
                format!("{path}&limit={limit}")
            } else {
                path
            })
        }
        _ => None,
    }
}

fn navigate_to_search(query: &str, origin: Option<String>) -> bool {
    navigate_to_path(search_path(query), origin)
}

fn navigate_to_path(path: String, origin: Option<String>) -> bool {
    let Some(current) = use_context::<crate::app::CurrentPath>() else {
        return false;
    };
    if current.url.get_untracked() == path {
        return false;
    }
    crate::app::push_url(&path, origin);
    current.navigate(path);
    true
}

#[cfg(test)]
mod tests;
