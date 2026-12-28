use crate::{
    errors::{ApiError, ErrorResponse},
    extractors::auth::AuthenticatedUser,
    models::common::SearchQueryParams,
    services::security_performance,
    state::AppState,
};
use axum::{
    Json,
    extract::{Query, State},
};
use shared::security_performance::SecurityPerformanceResponse;

#[utoipa::path(
    get,
    path = "/api/v1/security-performance",
    operation_id = "v1_security_performance_list",
    tag = "銘柄別損益",
    params(
        ("year" = Option<i32>, Query, description = "年（YYYY）"),
        ("year_month" = Option<String>, Query, description = "年月（YYYY-MM）"),
        ("date" = Option<String>, Query, description = "単日（YYYY-MM-DD）"),
        ("date_from" = Option<String>, Query, description = "開始日（YYYY-MM-DD、当日を含む）"),
        ("date_to" = Option<String>, Query, description = "終了日（YYYY-MM-DD、当日を含む）"),
    ),
    security(("cookieAuth" = [])),
    responses(
        (status = 200, description = "銘柄・口座別の全期間の実績と保有、記録年、今年と翌年の課税対象額。指定期間に売却（約定日）か配当（入金日）がある行に period を追加。売却なしは realized_pnl_after_tax が null。暦年の指定時には受渡年の課税対象額 selected_year_tax を追加", body = SecurityPerformanceResponse),
        (status = 400, description = "期間の指定が不正", body = ErrorResponse),
        (status = 401, description = "ログインが必要です", body = ErrorResponse),
        (status = 429, description = "レート制限を超過", body = ErrorResponse),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    auth_user: AuthenticatedUser,
    Query(params): Query<SearchQueryParams>,
) -> Result<Json<SecurityPerformanceResponse>, ApiError> {
    Ok(Json(
        security_performance::list_for_period(&state.pool, auth_user.id(), &params).await?,
    ))
}
