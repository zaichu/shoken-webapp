//! Workers 側の Google OAuth 実装。
//! HTTP は `worker::Fetch`、ID トークン検証は tokeninfo エンドポイントに委譲する
//! （JWKS 署名検証と同じ iss/aud/exp/nonce 検査は validate_tokeninfo_claims で行う）。

use worker::{Fetch, Headers, Method, Request, RequestInit, wasm_bindgen::JsValue};

use crate::errors::{ApiError, ConfigError, UpstreamError};
use crate::models::user::GoogleUserInfo;

use super::google_common::{GoogleOAuthClient, url_encode, validate_tokeninfo_claims};

const TOKEN_EXCHANGE: &str = "token_exchange";
const TOKENINFO: &str = "tokeninfo";

// wasm には tracing の出力先がない。応答や URL には認可コードとトークンが含まれるため、
// 段階と HTTP ステータスだけを出す
fn log_failure(stage: &str, reason: &str) {
    worker::console_error!("google login: {stage} {reason}");
}

/// 認可コードを ID トークンに交換する（POST https://oauth2.googleapis.com/token）。
/// レスポンスの生値（access_token 等）をログ・エラーに載せないよう、
/// 失敗は一律 `UpstreamError::OAuth` に丸める
async fn exchange_code_for_id_token(
    client: &GoogleOAuthClient,
    code: &str,
    pkce_verifier: &str,
) -> Result<String, ApiError> {
    let body = [
        ("code", code),
        ("client_id", client.client_id.as_str()),
        ("client_secret", client.client_secret.as_str()),
        ("redirect_uri", client.redirect_uri.as_str()),
        ("grant_type", "authorization_code"),
        ("code_verifier", pkce_verifier),
    ]
    .iter()
    .map(|(k, v)| format!("{}={}", url_encode(k), url_encode(v)))
    .collect::<Vec<_>>()
    .join("&");

    let headers = Headers::new();
    headers
        .set("Content-Type", "application/x-www-form-urlencoded")
        .map_err(|_| UpstreamError::OAuth("Googleトークン交換エラー"))?;
    let mut init = RequestInit::new();
    init.with_method(Method::Post)
        .with_headers(headers)
        .with_body(Some(JsValue::from_str(&body)));

    let request = Request::new_with_init(&client.token_url, &init)
        .map_err(|_| UpstreamError::OAuth("Googleトークン交換エラー"))?;
    // axum ハンドラは Future: Send が必要なため、JsFuture 系の待ち合わせは SendFuture で包む
    let fetch = Fetch::Request(request);
    let mut response = worker::send::SendFuture::new(fetch.send())
        .await
        .inspect_err(|_| log_failure(TOKEN_EXCHANGE, "unreachable"))
        .map_err(UpstreamError::Transport)?;
    if !(200..300).contains(&response.status_code()) {
        log_failure(
            TOKEN_EXCHANGE,
            &format!("status={}", response.status_code()),
        );
        // エラー応答の本文にはトークン等が含まれ得るため読まない
        return Err(UpstreamError::OAuth("Googleトークン交換エラー").into());
    }
    let json: serde_json::Value = worker::send::SendFuture::new(response.json())
        .await
        .inspect_err(|_| log_failure(TOKEN_EXCHANGE, "invalid_body"))
        .map_err(|_| UpstreamError::OAuth("Googleトークン交換エラー"))?;
    json.get("id_token")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| {
            log_failure(TOKEN_EXCHANGE, "id_token_missing");
            ApiError::OAuth("Google IDトークンがありません".into())
        })
}

/// tokeninfo エンドポイントで ID トークンを検証しクレームを返す
async fn fetch_tokeninfo_claims(
    client: &GoogleOAuthClient,
    id_token: &str,
) -> Result<serde_json::Value, ApiError> {
    let url = format!("{}?id_token={}", client.tokeninfo_url, url_encode(id_token));
    let parsed_url = url::Url::parse(&url).map_err(ConfigError::UrlParse)?;
    let fetch = Fetch::Url(parsed_url);
    let mut response = worker::send::SendFuture::new(fetch.send())
        .await
        .inspect_err(|_| log_failure(TOKENINFO, "unreachable"))
        .map_err(UpstreamError::Transport)?;
    if !(200..300).contains(&response.status_code()) {
        log_failure(TOKENINFO, &format!("status={}", response.status_code()));
        return Err(ApiError::OAuth("Google IDトークン検証エラー".into()));
    }
    worker::send::SendFuture::new(response.json())
        .await
        .inspect_err(|_| log_failure(TOKENINFO, "invalid_body"))
        .map_err(|_| ApiError::OAuth("Google IDトークン検証エラー".into()))
}

/// Google OAuth コードを検証し、ユーザー情報を返す（DB への反映は呼び出し側が行う）
pub async fn verify_code_with_google(
    oauth_client: &GoogleOAuthClient,
    code: &str,
    pkce_verifier: &str,
    nonce: &str,
) -> Result<GoogleUserInfo, ApiError> {
    let id_token = exchange_code_for_id_token(oauth_client, code, pkce_verifier).await?;
    let claims = fetch_tokeninfo_claims(oauth_client, &id_token).await?;
    let now_unix = worker::Date::now().as_millis() / 1000;
    let now_unix = i64::try_from(now_unix).unwrap_or(i64::MAX);
    validate_tokeninfo_claims(&claims, &oauth_client.client_id, nonce, now_unix)
        .inspect_err(|_| log_failure("claims", "rejected"))
}
