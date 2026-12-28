use crate::api::dto::{Stock, StockCandidates};
use crate::features::asset_balance::HoldingView;

use super::SearchRequest;

#[derive(Clone, PartialEq)]
pub(crate) enum SearchBody {
    Loading,
    Candidates {
        candidates: StockCandidates,
        held: Vec<HoldingView>,
        balance_error: Option<String>,
    },
    SearchFailed(String),
    BalanceFailed {
        message: String,
        stock: Option<Stock>,
    },
    Found(Stock),
    NotFound,
    HeldList(Vec<HoldingView>),
    Empty,
}

#[derive(Clone, Default)]
pub(crate) struct SearchResults {
    pub(crate) candidates: Option<StockCandidates>,
    /// 候補が1件だけで、その銘柄の画面へ移る途中
    pub(crate) opens_single_candidate: bool,
    pub(crate) search_error: Option<String>,
    pub(crate) balance_error: Option<String>,
    pub(crate) stock: Option<Stock>,
    pub(crate) not_found: bool,
    pub(crate) loading: bool,
    pub(crate) held: Vec<HoldingView>,
}

impl SearchResults {
    pub(crate) fn into_body(self) -> SearchBody {
        if let Some(candidates) = self.candidates {
            if self.opens_single_candidate {
                return SearchBody::Loading;
            }
            if !candidates.items.is_empty() {
                return SearchBody::Candidates {
                    candidates,
                    held: self.held,
                    balance_error: self.balance_error,
                };
            }
            if self.balance_error.is_none() {
                // ?code= 直開きでマスタ未収録の保有銘柄を出せるよう、候補0件でも NotFound 扱いにする
                return SearchBody::NotFound;
            }
        }
        if let Some(message) = self.search_error {
            SearchBody::SearchFailed(message)
        } else if let Some(message) = self.balance_error {
            SearchBody::BalanceFailed {
                message,
                stock: self.stock,
            }
        } else if let Some(stock) = self.stock {
            SearchBody::Found(stock)
        } else if self.not_found {
            SearchBody::NotFound
        } else if self.loading {
            SearchBody::Loading
        } else if self.held.is_empty() {
            SearchBody::Empty
        } else {
            SearchBody::HeldList(self.held)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent flags from separate fetches, checked in priority order; grouping them into enums would move that order into the caller"
)]
pub(crate) struct FocusResultInput {
    pub is_loading: bool,
    pub is_confirm_request: bool,
    pub is_single_candidate_jump: bool,
    pub has_status: bool,
    pub has_error: bool,
    pub has_candidates: bool,
}

pub(crate) const fn should_focus_search_result(input: FocusResultInput) -> bool {
    if input.is_loading {
        return false;
    }
    if !input.is_confirm_request {
        // 逐次検索の完了では入力フォーカスを奪わない
        return false;
    }
    if input.is_single_candidate_jump {
        return false;
    }
    input.has_status || input.has_error || input.has_candidates
}

pub(crate) const fn is_confirm_request(request: Option<&SearchRequest>) -> bool {
    matches!(
        request,
        Some(
            SearchRequest::Stock(_) | SearchRequest::Selection { .. } | SearchRequest::Query(_, _)
        )
    )
}

pub(crate) const fn is_confirm_pending(pending: bool, request: Option<&SearchRequest>) -> bool {
    pending && is_confirm_request(request)
}

pub(crate) const fn is_single_candidate_jump(
    request: Option<&SearchRequest>,
    candidates: &StockCandidates,
) -> bool {
    super::single_candidate(request, candidates).is_some()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SubmitTarget {
    None,
    OpenCandidate(String),
    Search(String),
}

pub(crate) fn resolve_submit_target(
    first_candidate: Option<String>,
    current_input: &str,
) -> SubmitTarget {
    if let Some(code) = first_candidate {
        return SubmitTarget::OpenCandidate(code);
    }
    let query = current_input.trim();
    if query.is_empty() {
        SubmitTarget::None
    } else {
        SubmitTarget::Search(query.to_string())
    }
}

pub(crate) fn fresh_first_candidate_code(
    is_pending: bool,
    candidate_query: Option<&str>,
    current_input: &str,
    first_candidate: Option<String>,
) -> Option<String> {
    if is_pending {
        return None;
    }
    let query = candidate_query?;
    if query.trim() != current_input.trim() {
        return None;
    }
    first_candidate
}

pub(crate) fn should_schedule_live_search(is_composing: bool, trimmed: &str) -> bool {
    !is_composing && super::holding::is_live_searchable(trimmed)
}

pub(crate) fn is_live_search_stale(
    expected_version: u32,
    current_version: u32,
    is_composing: bool,
    current_input_trimmed: &str,
    trimmed: &str,
) -> bool {
    current_version != expected_version || is_composing || current_input_trimmed != trimmed
}

#[cfg(test)]
mod tests;
