use utoipa::openapi::path::{ParameterBuilder, ParameterIn};
use utoipa::openapi::security::{ApiKey, ApiKeyValue, SecurityScheme};
use utoipa::openapi::{Content, Ref, RefOr, Required, ResponseBuilder};
use utoipa::{OpenApi, PartialSchema};

use crate::{
    errors::{ErrorDetails, ErrorResponse},
    handlers,
    models::{
        asset_balance::{AssetBalance, BulkCreateAssetBalanceRequest},
        common::{BulkCreateResponse, MessageResponse},
        csv_import::{CsvPreviewResponse, CsvRowError, CsvUploadForm, CsvUploadResponse},
        dividend::Dividend,
        dividend_cache::{
            DividendPerShareBatchRequest, DividendPerShareBatchResponse, DividendPerShareItem,
        },
        domestic_stock::DomesticStock,
        fund_balance::{FundBalance, FundBalanceSummary},
        mutualfund::Mutualfund,
        stock::Stock,
        user::UserResponse,
    },
    services::login_event::{
        DeviceEntry, DeviceListResponse, LoginHistoryEntry, LoginHistoryListResponse,
    },
    services::login_notify::{
        LogoutTokenInfoResponse, LogoutWithTokenRequest, NotificationSettingsResponse,
        UpdateNotificationSettingsRequest,
    },
    services::operation_log::{OperationLogEntry, OperationLogListResponse},
};
use shared::csv_kind_stats::{CsvKindStat, CsvKindStatsResponse};
use shared::domain::FundNavStatus;
use shared::security_performance::{
    AccountPerformance, Holding, SecurityKind, SecurityPerformance, SecurityPerformanceResponse,
};

#[derive(OpenApi)]
#[openapi(
    paths(
        handlers::v1::auth::get_session,
        handlers::v1::admin_logins::list,
        handlers::v1::security_performance::list,
        handlers::v1::auth::delete_session,
        handlers::v1::auth::delete_account,
        handlers::v1::auth::create_account_deletion_confirmation,
        handlers::v1::login_history::list_history,
        handlers::v1::login_history::list_operation_logs,
        handlers::v1::login_history::list_devices,
        handlers::v1::login_history::delete_device,
        handlers::v1::login_history::delete_all_sessions,
        handlers::v1::login_history::get_notification_settings,
        handlers::v1::login_history::put_notification_settings,
        handlers::v1::login_history::logout_token_info,
        handlers::v1::login_history::logout_with_token,
        handlers::v1::auth::oauth::google_auth,
        handlers::v1::auth::oauth::google_callback,
        handlers::v1::stocks::search,
        handlers::v1::stocks::search_candidates,
        handlers::v1::dividends::list,
        handlers::v1::dividends::delete_all,
        handlers::v1::dividends::validate_import,
        handlers::v1::dividends::import,
        handlers::v1::dividends::estimate_per_share,
        handlers::v1::domestic_stocks::list_transactions,
        handlers::v1::domestic_stocks::delete_transactions,
        handlers::v1::domestic_stocks::validate_import,
        handlers::v1::domestic_stocks::import,
        handlers::v1::mutual_funds::list_transactions,
        handlers::v1::mutual_funds::delete_transactions,
        handlers::v1::mutual_funds::validate_import,
        handlers::v1::mutual_funds::import,
        handlers::v1::asset_balances::list,
        handlers::v1::asset_balances::replace,
        handlers::v1::asset_balances::delete_all,
        handlers::v1::asset_balances::validate_import,
        handlers::v1::asset_balances::import,
        handlers::v1::fund_balances::list,
        handlers::v1::fund_balances::delete_all,
        handlers::v1::fund_balances::validate_import,
        handlers::v1::fund_balances::import,
        handlers::v1::csv_kind_stats::csv_kind_stats,
    ),
    components(
        schemas(
            Dividend,
            DomesticStock,
            Mutualfund,
            AssetBalance,
            FundBalance,
            FundBalanceSummary,
            FundNavStatus,
            Holding,
            SecurityKind,
            AccountPerformance,
            SecurityPerformance,
            SecurityPerformanceResponse,
            BulkCreateAssetBalanceRequest,
            Stock,
            UserResponse,
            handlers::v1::auth::SessionResponse,
            BulkCreateResponse,
            MessageResponse,
            CsvUploadForm,
            CsvUploadResponse,
            CsvPreviewResponse,
            CsvRowError,
            CsvKindStat,
            CsvKindStatsResponse,
            LoginHistoryEntry,
            LoginHistoryListResponse,
            OperationLogEntry,
            OperationLogListResponse,
            DeviceEntry,
            DeviceListResponse,
            NotificationSettingsResponse,
            UpdateNotificationSettingsRequest,
            LogoutTokenInfoResponse,
            LogoutWithTokenRequest,
            DividendPerShareBatchRequest,
            DividendPerShareItem,
            DividendPerShareBatchResponse,
            ErrorResponse,
            ErrorDetails,
        )
    ),
    modifiers(&SecurityAddon),
    info(
        title = "Shoken WebApp API",
        version = "0.1.0",
        description = "証券管理Webアプリ APIドキュメント",
    ),
)]
pub struct ApiDoc;

pub struct SecurityAddon;

impl utoipa::Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "cookieAuth",
                SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new("__Host-session_token"))),
            );
            let header = ParameterBuilder::new()
                .name(shared::common::EXPECTED_USER_HEADER)
                .parameter_in(ParameterIn::Header)
                .required(Required::False)
                .description(Some("操作開始時の利用者 ID"))
                .schema(Some(shared::value::UserId::schema()))
                .build();
            components
                .parameters
                .insert("ExpectedUserId".into(), header.into());
        }
        let mismatch = ResponseBuilder::new()
            .description("操作開始時の利用者と認証済みの利用者が一致しません")
            .content(
                "application/json",
                Content::new(Some(Ref::from_schema_name("ErrorResponse"))),
            )
            .build();
        for (path, item) in &mut openapi.paths.paths {
            if path == "/api/v1/session" {
                continue;
            }
            for operation in [
                &mut item.get,
                &mut item.post,
                &mut item.put,
                &mut item.delete,
            ]
            .into_iter()
            .flatten()
            .filter(|op| op.security.is_some())
            {
                operation
                    .parameters
                    .get_or_insert_default()
                    .push(RefOr::Ref(Ref::new(
                        "#/components/parameters/ExpectedUserId",
                    )));
                operation
                    .responses
                    .responses
                    .insert("412".into(), mismatch.clone().into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_doc_matches_checked_in_contract() {
        let expected: serde_json::Value =
            serde_json::from_str(include_str!("../../docs/openapi.json"))
                .expect("OpenAPI の正本が読み取れる");
        let actual = serde_json::to_value(ApiDoc::openapi()).expect("OpenAPI がシリアライズできる");
        assert_eq!(actual, expected);
    }

    #[test]
    fn asset_balance_list_accepts_an_optional_account_query() {
        let doc = serde_json::to_value(ApiDoc::openapi()).unwrap();
        let params = doc["paths"]["/api/v1/asset-balances"]["get"]["parameters"]
            .as_array()
            .unwrap();
        let account = params
            .iter()
            .find(|param| param["name"] == "account")
            .expect("口座区分で絞り込める");
        assert_eq!(account["in"], "query");
        assert_eq!(account["required"], false);
        assert_eq!(account["schema"]["type"], "string");
    }

    #[test]
    fn protected_operations_document_the_optional_user_header() {
        let doc = serde_json::to_value(ApiDoc::openapi()).unwrap();
        let delete = &doc["paths"]["/api/v1/asset-balances"]["delete"];
        let param = &delete["parameters"][0];
        let header = param["$ref"].as_str().map_or(param, |reference| {
            doc.pointer(reference.trim_start_matches('#')).unwrap()
        });
        assert_eq!(header["name"], "x-expected-user-id");
        assert_eq!(header["in"], "header");
        assert_eq!(header["required"], false);
        assert!(delete["responses"]["412"].is_object());
        assert!(doc["paths"]["/api/v1/session"]["get"]["responses"]["412"].is_null());
    }

    #[test]
    fn api_doc_registers_cookie_auth_scheme() {
        let doc = serde_json::to_value(ApiDoc::openapi()).expect("OpenAPI がシリアライズできる");
        let scheme = &doc["components"]["securitySchemes"]["cookieAuth"];
        assert_eq!(scheme["type"], "apiKey");
        assert_eq!(scheme["in"], "cookie");
        assert_eq!(scheme["name"], "__Host-session_token");
    }

    #[test]
    fn all_responses_have_description() {
        let doc = serde_json::to_value(ApiDoc::openapi()).expect("OpenAPI がシリアライズできる");
        let mut missing = Vec::new();
        for (path, item) in doc["paths"].as_object().expect("paths はオブジェクト") {
            for (method, operation) in item.as_object().expect("path item はオブジェクト") {
                for (status, response) in operation["responses"]
                    .as_object()
                    .expect("responses はオブジェクト")
                {
                    if response["description"].as_str().is_none_or(str::is_empty) {
                        missing.push(format!("{} {} {}", method.to_uppercase(), path, status));
                    }
                }
            }
        }
        assert!(
            missing.is_empty(),
            "description がないレスポンスがあります:\n{}",
            missing.join("\n")
        );
    }
}
