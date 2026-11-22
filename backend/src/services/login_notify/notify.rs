use crate::db::Db;
use crate::models::user::User;
use crate::services::login_event::{ClientInfo, LoginOutcome};
#[cfg(any(target_arch = "wasm32", test))]
use time::OffsetDateTime;

#[cfg(any(target_arch = "wasm32", test))]
fn display_place(client: &ClientInfo) -> String {
    shared::login_display::format_place(client.country.as_deref(), client.region.as_deref())
}

#[cfg(any(target_arch = "wasm32", test))]
fn display_agent(client: &ClientInfo) -> String {
    shared::login_display::format_agent(client.browser.as_deref(), client.os.as_deref())
}

#[cfg(any(target_arch = "wasm32", test))]
fn format_occurred_jst(now: OffsetDateTime) -> String {
    let shifted = now + time::Duration::hours(9);
    let date = shifted
        .format(time::macros::format_description!(
            "[year]/[month]/[day] [hour]:[minute]"
        ))
        .unwrap_or_default();
    format!("{date} JST")
}

pub async fn maybe_notify_on_login(
    pool: &Db,
    gmail_user: Option<&str>,
    gmail_pass: Option<&str>,
    frontend_url: &str,
    user: &User,
    outcome: LoginOutcome,
    client: &ClientInfo,
) {
    #[cfg(target_arch = "wasm32")]
    {
        use super::message::{
            build_message, email_safe, login_notification_body, login_notification_subject,
            logout_url,
        };
        use super::sender::{MailSender, WorkerSmtpSender, send_with_timeout};
        use super::tokens::{get_setting, issue_token, recent_send_count};
        use super::{MAX_SENDS_PER_HOUR, SEND_TIMEOUT_SECS};

        if outcome == LoginOutcome::Success {
            return;
        }
        let enabled = get_setting(pool, user.id).await.unwrap_or(true);
        if !enabled {
            return;
        }
        if !email_safe(&user.email) {
            worker::console_error!("login_notify skip: 宛先の形式が不正です");
            return;
        }
        let (Some(smtp_user), Some(smtp_pass)) = (gmail_user, gmail_pass) else {
            worker::console_log!("login_notify skip: 送信設定がありません");
            return;
        };
        match recent_send_count(pool, user.id).await {
            Ok(count) if count >= MAX_SENDS_PER_HOUR => {
                worker::console_log!("login_notify skip: 頻度の上限に達しました");
                return;
            }
            Err(e) => {
                worker::console_error!("login_notify skip: 頻度の確認に失敗: {e}");
                return;
            }
            _ => {}
        }
        let token = match issue_token(pool, user.id).await {
            Ok(token) => token,
            Err(e) => {
                worker::console_error!("login_notify skip: トークンの発行に失敗: {e}");
                return;
            }
        };
        let occurred = format_occurred_jst(time::OffsetDateTime::now_utc());
        let body = login_notification_body(
            &occurred,
            &display_place(client),
            &display_agent(client),
            &logout_url(frontend_url, &token),
        );
        let message =
            match build_message(smtp_user, &user.email, login_notification_subject(), &body) {
                Ok(message) => message,
                Err(e) => {
                    worker::console_error!("login_notify skip: 送信内容の組み立てに失敗: {e}");
                    return;
                }
            };
        let sender = WorkerSmtpSender {
            smtp_user: smtp_user.to_string(),
            smtp_pass: smtp_pass.to_string(),
        };
        let timeout = worker::send::SendFuture::new(worker::Delay::from(
            std::time::Duration::from_secs(SEND_TIMEOUT_SECS),
        ));
        match send_with_timeout(sender.send_raw(smtp_user, &user.email, &message), timeout).await {
            Ok(()) => worker::console_log!("login_notify sent"),
            Err(e) => worker::console_error!("login_notify failed: {e}"),
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (
            pool,
            gmail_user,
            gmail_pass,
            frontend_url,
            user,
            outcome,
            client,
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn display_helpers_use_shared_japanese_labels() {
        let full = ClientInfo {
            country: Some("JP".to_string()),
            region: Some("Tokyo".to_string()),
            browser: Some("chrome".to_string()),
            os: Some("windows".to_string()),
        };
        assert_eq!(display_place(&full), "東京都, 日本");
        assert_eq!(display_agent(&full), "Chrome / Windows");
        assert_eq!(
            display_place(&full),
            shared::login_display::format_place(Some("JP"), Some("Tokyo"))
        );
        assert_eq!(
            display_agent(&full),
            shared::login_display::format_agent(Some("chrome"), Some("windows"))
        );
        assert_eq!(display_place(&ClientInfo::default()), "—");
        assert_eq!(display_agent(&ClientInfo::default()), "—");
    }

    #[test]
    fn occurred_uses_jst_with_zone() {
        let utc = OffsetDateTime::parse(
            "2026-10-31T07:38:00Z",
            &time::format_description::well_known::Rfc3339,
        )
        .unwrap();
        assert_eq!(format_occurred_jst(utc), "2026/10/31 16:38 JST");
        assert_eq!(
            shared::login_display::format_iso_utc_as_jst_with_zone("2026-10-31T07:38:00Z"),
            Some("2026/10/31 16:38 JST".to_string())
        );
    }
}
