use crate::{session, ui::labels};
use gloo_timers::future::TimeoutFuture;
use serde::{Serialize, de::DeserializeOwned};
use std::cell::Cell;
use std::fmt;
use std::rc::Rc;

const DEFAULT_TIMEOUT_MS: u64 = 30_000;
const DEFAULT_MAX_RETRIES: u32 = 3;
const DEFAULT_RETRY_DELAY_MS: u64 = 1_000;
const DEFAULT_RETRY_DELAY_MULTIPLIER: u64 = 2;

const READ_TIMEOUT_MS: u64 = 10_000;
const READ_MAX_RETRIES: u32 = 1;

const AUTH_TIMEOUT_MS: u64 = 5_000;
const AUTH_MAX_RETRIES: u32 = 1;
const AUTH_RETRY_DELAY_MS: u64 = 500;
const AUTH_RETRY_DELAY_MULTIPLIER: u64 = 1;

/// `TimeoutFuture::new` は u32 ミリ秒。設定値は秒オーダーのため通常は範囲内だが、
/// 範囲外のリトライ遅延が来ても切り捨て(短待ち化)ではなく飽和(最大待ち)に倒す
fn timeout_ms_u32(ms: u64) -> u32 {
    u32::try_from(ms).unwrap_or(u32::MAX)
}

fn extract_server_message(text: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()?
        .get("error")?
        .get("message")?
        .as_str()
        .map(str::to_string)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApiError {
    Network,
    Timeout,
    /// 呼び出し側の継続条件が切れて送信前に中断した(送っていないので再送してよいが、
    /// 中断理由の解消は呼び出し側が管理する)
    Cancelled,
    Http {
        status: u16,
        // 400 ではバリデーション理由が入る。取れない場合は既定文に倒す
        server_message: Option<String>,
    },
    Parse,
    InconsistentList,
}

impl ApiError {
    #[cfg(test)]
    pub const fn http(status: u16) -> Self {
        Self::Http {
            status,
            server_message: None,
        }
    }

    pub const fn is_unauthorized(&self) -> bool {
        matches!(self, Self::Http { status: 401, .. })
    }

    pub const fn is_retryable(&self) -> bool {
        match self {
            Self::Network | Self::Timeout => true,
            Self::Http { status, .. } => *status >= 500,
            Self::Cancelled | Self::Parse | Self::InconsistentList => false,
        }
    }

    pub const fn is_server_error(&self) -> bool {
        matches!(self, Self::Http { status, .. } if *status >= 500)
    }

    pub fn user_message(&self) -> String {
        match self {
            Self::Network => labels::API_CHECK_NETWORK.to_string(),
            Self::Timeout => labels::API_RETRY_TIMEOUT.to_string(),
            Self::Cancelled => labels::API_CANCELLED.to_string(),
            Self::Parse | Self::InconsistentList => labels::API_DATA_LOAD_FAILED.to_string(),
            Self::Http { status, .. } => match status {
                400 => labels::API_CHECK_INPUT.to_string(),
                401 => labels::API_LOGIN_REQUIRED.to_string(),
                403 => labels::API_FORBIDDEN.to_string(),
                404 => labels::API_NOT_FOUND_DETAIL.to_string(),
                500 | 502..=504 => labels::API_SERVER_RETRY.to_string(),
                _ => labels::api_status_error(*status),
            },
        }
    }

    // エラーバッジ用の生文言。user_message() の案内文とは別系統で、HTTP 既定文に直す
    pub fn message(&self) -> String {
        match self {
            Self::Network => labels::API_NETWORK_ERROR.to_string(),
            Self::Timeout => labels::API_TIMEOUT.to_string(),
            Self::Cancelled => labels::API_CANCELLED.to_string(),
            Self::Parse => labels::API_PARSE_FAILED.to_string(),
            Self::InconsistentList => labels::API_DATA_LOAD_FAILED.to_string(),
            Self::Http {
                status,
                server_message,
            } => match status {
                400 => server_message
                    .clone()
                    .unwrap_or_else(|| labels::API_BAD_REQUEST.to_string()),
                401 => labels::API_UNAUTHORIZED.to_string(),
                403 => labels::API_ACCESS_DENIED.to_string(),
                404 => labels::API_NOT_FOUND.to_string(),
                500 | 502..=504 => labels::API_SERVER_ERROR.to_string(),
                _ => labels::api_status_error(*status),
            },
        }
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.user_message())
    }
}

impl std::error::Error for ApiError {}

enum RequestBody {
    None,
    Json(String),
    Form(web_sys::FormData),
}

#[derive(Clone, Debug)]
pub struct ApiClient {
    base_url: String,
    expected_user_id: Option<String>,
    timeout_ms: u64,
    max_retries: u32,
    retry_delay_ms: u64,
    retry_multiplier: u64,
}

impl ApiClient {
    pub fn new(
        base_url: String,
        timeout_ms: u64,
        max_retries: u32,
        retry_delay_ms: u64,
        retry_multiplier: u64,
    ) -> Self {
        Self {
            base_url,
            expected_user_id: session::current_user_id(),
            timeout_ms,
            max_retries,
            retry_delay_ms,
            retry_multiplier,
        }
    }

    // API 接続先の正本は index.html の shoken-api-origin meta(session-probe.js と共通)。
    // 本番は prepare-dist.mjs が _headers の CSP connect-src の値を埋め、
    // ローカル開発では空のまま = 同一オリジン(trunk のプロキシが /api を受ける)
    #[cfg(target_arch = "wasm32")]
    pub fn base_url() -> String {
        web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| {
                document
                    .query_selector("meta[name=\"shoken-api-origin\"]")
                    .ok()
                    .flatten()
            })
            .and_then(|meta| meta.get_attribute("content"))
            .unwrap_or_default()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn base_url() -> String {
        option_env!("SHOKEN_WEBAPI_URL").unwrap_or("").to_string()
    }

    pub fn default_client() -> Self {
        Self::new(
            Self::base_url(),
            DEFAULT_TIMEOUT_MS,
            DEFAULT_MAX_RETRIES,
            DEFAULT_RETRY_DELAY_MS,
            DEFAULT_RETRY_DELAY_MULTIPLIER,
        )
    }

    pub fn read_client() -> Self {
        Self::new(
            Self::base_url(),
            READ_TIMEOUT_MS,
            READ_MAX_RETRIES,
            DEFAULT_RETRY_DELAY_MS,
            DEFAULT_RETRY_DELAY_MULTIPLIER,
        )
    }

    pub fn auth_client() -> Self {
        Self::new(
            Self::base_url(),
            AUTH_TIMEOUT_MS,
            AUTH_MAX_RETRIES,
            AUTH_RETRY_DELAY_MS,
            AUTH_RETRY_DELAY_MULTIPLIER,
        )
    }

    pub fn with_max_retries(&self, max_retries: u32) -> Self {
        Self {
            max_retries,
            ..self.clone()
        }
    }

    pub fn with_timeout_ms(&self, timeout_ms: u64) -> Self {
        Self {
            timeout_ms,
            ..self.clone()
        }
    }

    fn url(&self, path: &str, query: &[(&str, &str)]) -> String {
        let mut url = format!("{}{}", self.base_url, path);
        if !query.is_empty() {
            let encoded: Vec<String> = query
                .iter()
                .map(|(key, value)| {
                    format!(
                        "{}={}",
                        urlencoding::encode(key),
                        urlencoding::encode(value)
                    )
                })
                .collect();
            url.push(if url.contains('?') { '&' } else { '?' });
            url.push_str(&encoded.join("&"));
        }
        url
    }

    async fn send_once(
        &self,
        method: &str,
        path: &str,
        query: &[(&str, &str)],
        body: &RequestBody,
    ) -> Result<String, ApiError> {
        let expected = match path {
            "/api/v1/session"
            | "/api/v1/stocks"
            | "/api/v1/stocks/search"
            | "/api/v1/notification-logout" => None,
            _ => Some(
                self.expected_user_id
                    .as_deref()
                    .ok_or(ApiError::Cancelled)?,
            ),
        };
        let controller = web_sys::AbortController::new().map_err(|_| ApiError::Network)?;
        let signal = controller.signal();
        let timed_out = Rc::new(Cell::new(false));
        let timer_flag = Rc::clone(&timed_out);
        let timeout_ms = self.timeout_ms;
        leptos::task::spawn_local(async move {
            TimeoutFuture::new(timeout_ms_u32(timeout_ms)).await;
            timer_flag.set(true);
            controller.abort();
        });

        let url = self.url(path, query);
        let parsed_method: http::Method = method.parse().map_err(|_| ApiError::Network)?;
        let mut builder = gloo_net::http::RequestBuilder::new(&url)
            .method(parsed_method)
            .credentials(web_sys::RequestCredentials::Include)
            .abort_signal(Some(signal.as_ref()));
        if let Some(id) = expected {
            builder = builder.header(shared::common::EXPECTED_USER_HEADER, id);
        }
        let request = match body {
            RequestBody::None => builder.build().map_err(|_| ApiError::Network)?,
            RequestBody::Json(json) => builder
                .header("Content-Type", "application/json")
                .body(json)
                .map_err(|_| ApiError::Network)?,
            RequestBody::Form(form) => builder.body(form).map_err(|_| ApiError::Network)?,
        };
        let response = request.send().await.map_err(|_| {
            if timed_out.get() {
                ApiError::Timeout
            } else {
                ApiError::Network
            }
        })?;
        if !response.ok() {
            let status = response.status();
            if status == http::StatusCode::PRECONDITION_FAILED.as_u16()
                && let Some(id) = expected
            {
                session::on_user_mismatch(id);
            }
            let server_message = response
                .text()
                .await
                .ok()
                .and_then(|text| extract_server_message(&text));
            return Err(ApiError::Http {
                status,
                server_message,
            });
        }
        response.text().await.map_err(|_| ApiError::Network)
    }

    const fn retry_delay(&self, attempt: u32) -> u64 {
        self.retry_delay_ms
            .saturating_mul(self.retry_multiplier.saturating_pow(attempt))
    }

    async fn execute_with<S, Fut, W, WFut>(&self, mut send: S, sleep: W) -> Result<String, ApiError>
    where
        S: FnMut() -> Fut,
        Fut: std::future::Future<Output = Result<String, ApiError>>,
        W: Fn(u64) -> WFut,
        WFut: std::future::Future,
    {
        let mut attempt = 0;
        loop {
            match send().await {
                Ok(text) => return Ok(text),
                Err(error) if attempt < self.max_retries && error.is_retryable() => {
                    sleep(self.retry_delay(attempt)).await;
                    attempt += 1;
                }
                Err(error) => return Err(error),
            }
        }
    }

    async fn execute(
        &self,
        method: &str,
        path: &str,
        query: &[(&str, &str)],
        body: RequestBody,
    ) -> Result<String, ApiError> {
        self.execute_with(
            || self.send_once(method, path, query, &body),
            |ms| TimeoutFuture::new(timeout_ms_u32(ms)),
        )
        .await
    }

    pub async fn get_json<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, ApiError> {
        let text = self.execute("GET", path, query, RequestBody::None).await?;
        serde_json::from_str(&text).map_err(|_| ApiError::Parse)
    }

    pub async fn delete_empty(&self, path: &str) -> Result<(), ApiError> {
        self.execute("DELETE", path, &[], RequestBody::None)
            .await
            .map(|_| ())
    }

    pub async fn post_json<B: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, ApiError> {
        let json = serde_json::to_string(body).map_err(|_| ApiError::Parse)?;
        let text = self
            .execute("POST", path, &[], RequestBody::Json(json))
            .await?;
        serde_json::from_str(&text).map_err(|_| ApiError::Parse)
    }

    pub async fn put_json<B: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, ApiError> {
        let json = serde_json::to_string(body).map_err(|_| ApiError::Parse)?;
        let text = self
            .execute("PUT", path, &[], RequestBody::Json(json))
            .await?;
        serde_json::from_str(&text).map_err(|_| ApiError::Parse)
    }

    pub async fn post_multipart<T: DeserializeOwned>(
        &self,
        path: &str,
        form: &web_sys::FormData,
    ) -> Result<T, ApiError> {
        let text = self
            .execute("POST", path, &[], RequestBody::Form(form.clone()))
            .await?;
        serde_json::from_str(&text).map_err(|_| ApiError::Parse)
    }
}

#[cfg(test)]
mod tests;
