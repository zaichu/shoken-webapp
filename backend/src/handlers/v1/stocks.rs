use crate::errors::{ApiError, ErrorResponse};
use crate::models::common;
use crate::models::stock::{Stock, StockCandidates};
use crate::services::stock as stock_service;
use crate::state::AppState;
use axum::{
    extract::{Query, State, rejection::QueryRejection},
    http::StatusCode,
    response::{IntoResponse, Json},
};
use serde::Deserialize;
use utoipa::ToSchema;
use validator::{Validate, ValidationErrors};

/// 銘柄検索クエリパラメータ（v1）
#[derive(Debug, Deserialize, ToSchema)]
pub struct StockSearchQuery {
    /// 銘柄コードまたは銘柄名（1〜100文字）
    pub query: String,
}

impl Validate for StockSearchQuery {
    fn validate(&self) -> Result<(), ValidationErrors> {
        validate_query(&self.query)
    }
}

fn validate_query(query: &str) -> Result<(), ValidationErrors> {
    let mut errors = ValidationErrors::new();
    // 上限100は銘柄マスタの名前の上限に合わせる。
    common::validate_length_field(&mut errors, "query", query, Some(1), Some(100));
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn invalid_query(errors: &ValidationErrors) -> ApiError {
    ApiError::Validation(format!("{errors}").replace('\n', ", "))
}

/// 銘柄情報を検索（v1: クエリパラメータ）
#[utoipa::path(
    get,
    path = "/api/v1/stocks",
    operation_id = "v1_stock_search",
    params(
        ("query" = String, Query, min_length = 1, max_length = 100, description = "銘柄コードまたは銘柄名")
    ),
    responses(
        (status = 200, description = "銘柄情報を返す", body = Stock),
        (status = 400, description = "検索クエリが不正", body = ErrorResponse),
        (status = 404, description = "銘柄が見つからない", body = ErrorResponse),
        (status = 429, description = "リクエストが多すぎる", body = ErrorResponse),
    )
)]
pub async fn search(
    State(state): State<AppState>,
    query: Result<Query<StockSearchQuery>, QueryRejection>,
) -> Result<impl IntoResponse, ApiError> {
    // 抽出失敗(query欠落・型不正)もJSONのErrorResponseで返す
    let Query(params) =
        query.map_err(|_| ApiError::Validation("検索条件が不正です".to_string()))?;
    params.validate().map_err(|errors| invalid_query(&errors))?;
    let stock = stock_service::search(&state.pool, &params.query).await?;
    Ok((StatusCode::OK, Json(stock)))
}

const MAX_CANDIDATES: u16 = 100;
const DEFAULT_CANDIDATES: u16 = 20;

#[derive(Deserialize)]
pub struct StockCandidatesQuery {
    query: String,
    limit: Option<u16>,
}

#[utoipa::path(
    get,
    path = "/api/v1/stocks/search",
    operation_id = "v1_stock_search_candidates",
    params(
        ("query" = String, Query, min_length = 1, max_length = 100, description = "銘柄コードの先頭または銘柄名の一部"),
        ("limit" = Option<u16>, Query, minimum = 1, maximum = 100, description = "候補の表示上限（既定20）")
    ),
    responses(
        (status = 200, description = "候補と総件数を返す", body = StockCandidates),
        (status = 400, description = "検索クエリが不正", body = ErrorResponse),
        (status = 429, description = "リクエストが多すぎる", body = ErrorResponse),
    )
)]
pub async fn search_candidates(
    State(state): State<AppState>,
    query: Result<Query<StockCandidatesQuery>, QueryRejection>,
) -> Result<Json<StockCandidates>, ApiError> {
    // 抽出失敗(query欠落・型不正)もJSONのErrorResponseで返す
    let Query(params) =
        query.map_err(|_| ApiError::Validation("検索条件が不正です".to_string()))?;
    validate_query(&params.query).map_err(|errors| invalid_query(&errors))?;
    let limit = params.limit.unwrap_or(DEFAULT_CANDIDATES);
    if !(1..=MAX_CANDIDATES).contains(&limit) {
        return Err(ApiError::Validation(format!(
            "limit は1〜{MAX_CANDIDATES}で指定してください"
        )));
    }
    let candidates = stock_service::search_candidates(&state.pool, &params.query, limit).await?;
    Ok(Json(candidates))
}

#[cfg(test)]
mod tests;
