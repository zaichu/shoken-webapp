use crate::api::dto::StockCandidates;

use super::SearchRequest;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SearchBodyKind {
    SingleCandidateJump,
    Candidates,
    SearchFailed,
    BalanceFailed,
    Found,
    NotFound,
    InitialWithHoldings,
    InitialEmpty,
    Loading,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent flags from separate fetches, checked in priority order; grouping them into enums would move that order into the caller"
)]
pub(crate) struct SearchBodyInput {
    pub has_candidates: bool,
    pub candidates_empty: bool,
    pub is_single_candidate_jump: bool,
    pub has_search_error: bool,
    pub has_balance_error: bool,
    pub has_stock_data: bool,
    pub is_not_found: bool,
    pub is_loading: bool,
    pub has_held_views: bool,
}

pub(crate) const fn resolve_search_body_kind(input: SearchBodyInput) -> SearchBodyKind {
    if input.has_candidates {
        if input.is_single_candidate_jump {
            return SearchBodyKind::SingleCandidateJump;
        }
        if !input.candidates_empty {
            return SearchBodyKind::Candidates;
        }
        if !input.has_balance_error {
            // ?code= 直開きでマスタ未収録の保有銘柄を出せるよう、候補0件でも NotFound 扱いにする
            return SearchBodyKind::NotFound;
        }
    }
    if input.has_search_error {
        SearchBodyKind::SearchFailed
    } else if input.has_balance_error {
        SearchBodyKind::BalanceFailed
    } else if input.has_stock_data {
        SearchBodyKind::Found
    } else if input.is_not_found {
        SearchBodyKind::NotFound
    } else if !input.is_loading {
        if input.has_held_views {
            SearchBodyKind::InitialWithHoldings
        } else {
            SearchBodyKind::InitialEmpty
        }
    } else {
        SearchBodyKind::Loading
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
        Some(SearchRequest::Stock(_) | SearchRequest::Query(_, _))
    )
}

pub(crate) const fn is_confirm_pending(pending: bool, request: Option<&SearchRequest>) -> bool {
    pending && is_confirm_request(request)
}

pub(crate) fn is_single_candidate_jump(
    request: Option<&SearchRequest>,
    candidates: &StockCandidates,
) -> bool {
    super::single_candidate_code(request, candidates).is_some()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SubmitTarget {
    None,
    OpenCandidate(String),
    Search(String),
}

pub(crate) fn resolve_submit_target(
    confirm_pending: bool,
    first_candidate: Option<String>,
    current_input: &str,
) -> SubmitTarget {
    if confirm_pending {
        return SubmitTarget::None;
    }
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
    last_request_query: Option<&str>,
    current_input: &str,
    first_candidate: Option<String>,
) -> Option<String> {
    if is_pending {
        return None;
    }
    let query = last_request_query?;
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
