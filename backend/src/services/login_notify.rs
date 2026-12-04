pub mod message;
pub mod notify;
pub mod sender;
pub mod tokens;

pub use super::encoding::base64_encode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

pub use message::{
    SENDER_DISPLAY_NAME, build_message, email_safe, header_value_safe, login_notification_body,
    login_notification_subject, logout_url, reply_code,
};
pub use notify::maybe_notify_on_login;
#[cfg(target_arch = "wasm32")]
pub use sender::WorkerSmtpSender;
pub use sender::{FailingSender, MailSender, NoopSender};
pub use tokens::{
    consume_token, get_setting, issue_token, peek_token, prune_old_tokens_and_views,
    recent_send_count, set_setting, token_hash,
};

pub const MAX_SENDS_PER_HOUR: i64 = 3;
pub const SEND_TIMEOUT_SECS: u64 = 5;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct NotificationSettingsResponse {
    pub login_notify_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdateNotificationSettingsRequest {
    pub login_notify_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LogoutTokenInfoResponse {
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LogoutWithTokenRequest {
    pub token: String,
}
