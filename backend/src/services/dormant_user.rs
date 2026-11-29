use time::{Date, OffsetDateTime};

fn scheduled_run(scheduled_ms: f64) -> Option<OffsetDateTime> {
    crate::services::price_cron::scheduled_time_ms(scheduled_ms)
        .filter(|time| time.hour() == 3 && time.minute() == 0)
}

fn warning_body(deletion_date: Date) -> String {
    format!(
        "最終ログインから180日以上経過しました。\n\
         {deletion_date}（UTC）以降に、アカウントと保存データを削除予定です。\n\
         削除を希望しない場合は、予定日より前に再ログインしてください。"
    )
}

fn admin_addresses(config: &crate::config::Config) -> Vec<String> {
    config
        .admin_emails
        .as_deref()
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

#[cfg(target_arch = "wasm32")]
pub(crate) use worker_job::run;

#[cfg(target_arch = "wasm32")]
// ネイティブの変異テストからは Workers の SMTP・Fetch を実行できない。
#[cfg_attr(test, mutants::skip)]
mod worker_job {
    use std::time::Duration;

    use time::{Date, OffsetDateTime, format_description::well_known::Rfc3339};
    use uuid::Uuid;
    use worker::{Delay, Error, Fetch, Headers, Method, Request, RequestInit, RequestRedirect};

    use crate::cron_log::{self, CronTimer};
    use crate::db::{self, Bind, DbError, FromRow};
    use crate::services::login_notify::{self, MailSender, WorkerSmtpSender};
    use crate::state::AppState;

    struct Candidate {
        id: Uuid,
        email: String,
        deletion_date: Date,
    }

    impl FromRow for Candidate {
        fn from_row(row: &db::Row) -> Result<Self, DbError> {
            Ok(Self {
                id: row.try_get("user_id")?,
                email: row.try_get("email")?,
                deletion_date: row.try_get("deletion_date")?,
            })
        }
    }

    pub(crate) async fn run(state: &AppState, scheduled_ms: f64) -> Result<Option<usize>, Error> {
        let Some(scheduled_at) = super::scheduled_run(scheduled_ms) else {
            return Ok(None);
        };
        let admins = super::admin_addresses(&state.config);
        let timer = CronTimer::start();
        let deleted = db::query_scalar::<i64>(
            "SELECT public.prune_dormant_users_v2($1)",
            vec![Bind::from(admins.clone())],
        )
        .fetch_one(&state.pool)
        .await
        .map_err(|_| Error::RustError("休眠ユーザー削除に失敗".into()))?;
        let deleted = usize::try_from(deleted).unwrap_or(usize::MAX);
        let mut warned = 0;
        if let (Some(user), Some(password)) = (
            state
                .secrets
                .gmail_user
                .as_deref()
                .filter(|s| !s.is_empty()),
            state
                .secrets
                .gmail_app_password
                .as_deref()
                .filter(|s| !s.is_empty()),
        ) {
            let sender = WorkerSmtpSender {
                smtp_user: user.to_owned(),
                smtp_pass: password.to_owned(),
            };
            let mut cursor = None;
            loop {
                match warn_next(state, &admins, cursor, &sender).await {
                    Ok(Some((id, sent))) => {
                        cursor = Some(id);
                        warned += usize::from(sent);
                    }
                    Ok(None) => break,
                    Err(_) => {
                        worker::console_error!("cron dormant_users: 予告処理のDB操作に失敗");
                        break;
                    }
                }
            }
        }
        let count = warned.saturating_add(deleted);
        if count == 0 {
            return Ok(None);
        }
        worker::console_log!(
            "{}",
            cron_log::format_dormant_user_counts(warned, deleted, timer.elapsed_ms())
        );
        if let Some(url) = state.secrets.discord_admin_webhook.as_deref()
            && notify_discord(url, scheduled_at, warned, deleted)
                .await
                .is_err()
        {
            worker::console_error!("cron dormant_users: Discord通知に失敗");
        }
        Ok(Some(count))
    }

    async fn warn_next(
        state: &AppState,
        admins: &[String],
        cursor: Option<Uuid>,
        sender: &WorkerSmtpSender,
    ) -> Result<Option<(Uuid, bool)>, DbError> {
        let mut tx = state.pool.begin().await?;
        // SMTP の応答まで行をロックし、重複起動と同時ログインを直列化する。
        let candidate = db::query(
            "SELECT user_id, email, deletion_date FROM public.dormant_warning_candidate_v2($1, $2)",
            vec![Bind::from(admins.to_vec()), Bind::opt(cursor)],
        )
        .fetch_optional::<Candidate, _>(&mut tx)
        .await?;
        let Some(Candidate {
            id,
            email,
            deletion_date,
        }) = candidate
        else {
            tx.rollback().await?;
            return Ok(None);
        };
        if send_warning(sender, &email, deletion_date).await.is_err() {
            tx.rollback().await?;
            worker::console_error!("cron dormant_users: 予告メール送信に失敗");
            return Ok(Some((id, false)));
        }
        let recorded = db::query_scalar::<bool>(
            "SELECT public.record_dormant_warning_v2($1, $2)",
            vec![Bind::from(admins.to_vec()), Bind::from(id)],
        )
        .fetch_one(&mut tx)
        .await?;
        tx.commit().await?;
        Ok(Some((id, recorded)))
    }

    async fn send_warning(
        sender: &WorkerSmtpSender,
        to: &str,
        deletion_date: Date,
    ) -> Result<(), String> {
        let from = &sender.smtp_user;
        let message = login_notify::build_message(
            from,
            to,
            "休眠アカウントの削除予告",
            &super::warning_body(deletion_date),
        )?;
        login_notify::sender::send_with_timeout(
            sender.send_raw(from, to, &message),
            Delay::from(Duration::from_secs(login_notify::SEND_TIMEOUT_SECS)),
        )
        .await
    }

    async fn notify_discord(
        url: &str,
        scheduled_at: OffsetDateTime,
        warned: usize,
        deleted: usize,
    ) -> Result<(), ()> {
        let timestamp = scheduled_at.format(&Rfc3339).map_err(|_| ())?;
        let body = serde_json::json!({
            "content": format!("{timestamp}\n予告送信 {warned}件\n削除 {deleted}件")
        });
        let headers = Headers::new();
        headers
            .set("Content-Type", "application/json")
            .map_err(|_| ())?;
        let mut init = RequestInit::new();
        init.with_method(Method::Post)
            .with_redirect(RequestRedirect::Error)
            .with_headers(headers)
            .with_body(Some(body.to_string().into()));
        let request = Request::new_with_init(url, &init).map_err(|_| ())?;
        let response = Fetch::Request(request).send().await.map_err(|_| ())?;
        (200..300)
            .contains(&response.status_code())
            .then_some(())
            .ok_or(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn runs_once_daily_at_0300_utc() {
        assert!(scheduled_run(10_800_000.0).is_some());
        assert!(scheduled_run(10_740_000.0).is_none());
        assert!(scheduled_run(10_860_000.0).is_none());
        assert!(scheduled_run(14_400_000.0).is_none());
    }

    #[test]
    fn warning_gives_deletion_date_and_how_to_keep_account() {
        let body = warning_body(date!(2026 - 12 - 29));
        assert!(body.contains("2026-12-29"));
        assert!(body.contains("再ログイン"));
    }

    #[test]
    fn admin_configuration_matches_existing_ascii_case_rules() {
        let config = crate::config::Config {
            admin_emails: Some(" ADMIN@example.invalid, , staff@example.invalid ".into()),
            ..Default::default()
        };
        let admins = admin_addresses(&config);
        for address in [
            "Admin@example.invalid",
            "staff@example.invalid",
            "other@example.invalid",
        ] {
            assert_eq!(
                admins.contains(&address.to_ascii_lowercase()),
                config.is_admin_email(address)
            );
        }
    }
}
