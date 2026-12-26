use crate::state::AppState;
use axum::{
    Router,
    routing::{delete, get, post},
};

pub mod admin_logins;
pub mod asset_balances;
pub mod auth;
pub mod csv_import;
pub mod csv_kind_stats;
pub mod dividend_per_share;
pub mod dividends;
pub mod domestic_stocks;
pub mod fund_balances;
pub mod login_history;
pub mod mutual_funds;
pub mod security_performance;
pub mod stocks;

/// 認証系 v1 ルート（auth_limiter 対象）
pub fn auth_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/session",
            get(auth::get_session).delete(auth::delete_session),
        )
        .route(
            "/api/v1/sessions",
            delete(login_history::delete_all_sessions),
        )
        .route("/api/v1/login-history", get(login_history::list_history))
        .route(
            "/api/v1/operation-logs",
            get(login_history::list_operation_logs),
        )
        .route("/api/v1/devices", get(login_history::list_devices))
        .route("/api/v1/devices/{id}", delete(login_history::delete_device))
        .route(
            "/api/v1/notification-settings",
            get(login_history::get_notification_settings)
                .put(login_history::put_notification_settings),
        )
        .route(
            "/api/v1/notification-logout",
            get(login_history::logout_token_info).post(login_history::logout_with_token),
        )
        .route(
            "/api/v1/account-deletion-confirmations",
            post(auth::create_account_deletion_confirmation),
        )
        .route("/api/v1/account", delete(auth::delete_account))
        .route(
            "/api/v1/oauth/google/authorize",
            get(auth::oauth::google_auth),
        )
        .route(
            "/api/v1/oauth/google/callback",
            get(auth::oauth::google_callback),
        )
}

/// データ系 v1 ルート(data_limiter 対象)
pub fn data_routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/admin/logins", get(admin_logins::list))
        .route(
            "/api/v1/security-performance",
            get(security_performance::list),
        )
        .route(
            "/api/v1/dividends",
            get(dividends::list).delete(dividends::delete_all),
        )
        .route(
            "/api/v1/dividend-import-validations",
            post(dividends::validate_import),
        )
        .route(
            "/api/v1/dividend-per-share-estimates",
            post(dividends::estimate_per_share),
        )
        .route(
            "/api/v1/domestic-stock-transactions",
            get(domestic_stocks::list_transactions).delete(domestic_stocks::delete_transactions),
        )
        .route(
            "/api/v1/domestic-stock-import-validations",
            post(domestic_stocks::validate_import),
        )
        .route(
            "/api/v1/mutual-fund-transactions",
            get(mutual_funds::list_transactions).delete(mutual_funds::delete_transactions),
        )
        .route(
            "/api/v1/mutual-fund-import-validations",
            post(mutual_funds::validate_import),
        )
        .route(
            "/api/v1/asset-balances",
            get(asset_balances::list)
                .put(asset_balances::replace)
                .delete(asset_balances::delete_all),
        )
        .route(
            "/api/v1/asset-balance-import-validations",
            post(asset_balances::validate_import),
        )
        .route(
            "/api/v1/fund-balances",
            get(fund_balances::list).delete(fund_balances::delete_all),
        )
        .route(
            "/api/v1/fund-balance-import-validations",
            post(fund_balances::validate_import),
        )
        .route(
            "/api/v1/csv-kinds/stats",
            get(csv_kind_stats::csv_kind_stats),
        )
}

/// 銘柄検索 v1 ルート（stock_search_limiter 対象、未認証）
pub fn stock_search_routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/stocks", get(stocks::search))
        .route("/api/v1/stocks/search", get(stocks::search_candidates))
}

/// CSV アップロード系 v1 ルート（csv_limiter 対象）
pub fn csv_upload_routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/dividend-imports", post(dividends::import))
        .route(
            "/api/v1/domestic-stock-imports",
            post(domestic_stocks::import),
        )
        .route("/api/v1/mutual-fund-imports", post(mutual_funds::import))
        .route(
            "/api/v1/asset-balance-imports",
            post(asset_balances::import),
        )
        .route("/api/v1/fund-balance-imports", post(fund_balances::import))
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        crate::state::Secrets,
        axum::{
            body::Body,
            http::{Method, Request, StatusCode},
        },
        std::sync::Arc,
        tower::ServiceExt,
    };

    fn make_test_state() -> AppState {
        let pool = crate::db::connect_pool_lazy("postgresql://user:password@localhost/test_db", 1)
            .expect("pool");
        AppState {
            pool,
            secrets: Arc::new(Secrets {
                jquants_api_key: None,
                google_client_id: None,
                google_client_secret: None,
                frontend_url: "http://localhost:8080".to_string(),
                gmail_user: None,
                gmail_app_password: None,
            }),
            config: Arc::new(crate::config::Config::default()),
            google_oauth: None,
            jquants_client: None,
        }
    }

    #[tokio::test]
    async fn security_performance_rejects_anonymous() {
        let router = data_routes().with_state(make_test_state());
        assert_eq!(
            check_status(router, Method::GET, "/api/v1/security-performance").await,
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn admin_logins_rejects_anonymous() {
        let router = data_routes().with_state(make_test_state());
        assert_eq!(
            check_status(router, Method::GET, "/api/v1/admin/logins").await,
            StatusCode::UNAUTHORIZED
        );
    }

    async fn check_status(router: axum::Router, method: Method, uri: &str) -> StatusCode {
        router
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(uri)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    }

    /// DELETE /api/v1/account はセッションがあっても確認 cookie がない場合 400 を返す
    #[tokio::test]
    async fn test_delete_account_requires_confirmation_cookie() {
        let router = auth_routes().with_state(make_test_state());
        let response = router
            .oneshot(
                Request::builder()
                    .method(Method::DELETE)
                    .uri("/api/v1/account")
                    .header(
                        "cookie",
                        format!("__Host-session_token={}", uuid::Uuid::new_v4()),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    /// DELETE /api/v1/account は確認 cookie の値が UUID でない場合 400 を返す
    #[tokio::test]
    async fn test_delete_account_rejects_invalid_confirmation_cookie_uuid() {
        let router = auth_routes().with_state(make_test_state());
        let response = router
            .oneshot(
                Request::builder()
                    .method(Method::DELETE)
                    .uri("/api/v1/account")
                    .header(
                        "cookie",
                        format!(
                            "__Host-session_token={}; account_delete_confirmation=not-a-uuid",
                            uuid::Uuid::new_v4()
                        ),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    /// GET /api/v1/stocks?query=... は未認証でも認証エラーにしない
    #[tokio::test]
    async fn test_v1_stocks_search_allows_anonymous() {
        let router = stock_search_routes().with_state(make_test_state());
        let status = check_status(router, Method::GET, "/api/v1/stocks?query=").await;
        assert_ne!(status, StatusCode::UNAUTHORIZED);
        assert_ne!(status, StatusCode::NOT_FOUND);
        assert_ne!(status, StatusCode::METHOD_NOT_ALLOWED);
    }

    #[tokio::test]
    async fn stock_candidates_route_validates_anonymous_queries() {
        let router = stock_search_routes().with_state(make_test_state());
        let status = check_status(router, Method::GET, "/api/v1/stocks/search?query=").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    /// 本番ルートに POST /api/v1/stocks が存在しないことを固定する
    /// (銘柄マスタは共有データのため、API からの書き込み経路を持たない)
    #[tokio::test]
    async fn test_v1_stocks_post_rejected_in_production_routes() {
        let router = auth_routes()
            .merge(data_routes())
            .merge(stock_search_routes())
            .merge(csv_upload_routes())
            .with_state(make_test_state());

        let status = check_status(router.clone(), Method::POST, "/api/v1/stocks").await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);

        let response = router
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/stocks")
                    .header(
                        "cookie",
                        format!("__Host-session_token={}", uuid::Uuid::new_v4()),
                    )
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    }
}
