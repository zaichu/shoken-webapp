use crate::{
    errors::{ApiError, ErrorResponse},
    extractors::auth::AuthenticatedUser,
    services::security_performance,
    state::AppState,
};
use axum::{Json, extract::State};
use shared::security_performance::SecurityPerformanceResponse;

#[utoipa::path(
    get,
    path = "/api/v1/security-performance",
    operation_id = "v1_security_performance_list",
    tag = "銘柄別損益",
    security(("cookieAuth" = [])),
    responses(
        (status = 200, description = "銘柄別と銘柄・口座別の売却・配当実績と保有額・価格基準日、今年の受渡分の課税対象額と記録開始日", body = SecurityPerformanceResponse),
        (status = 401, description = "ログインが必要です", body = ErrorResponse),
        (status = 429, description = "レート制限を超過", body = ErrorResponse),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    auth_user: AuthenticatedUser,
) -> Result<Json<SecurityPerformanceResponse>, ApiError> {
    Ok(Json(
        security_performance::list(&state.pool, auth_user.id()).await?,
    ))
}
