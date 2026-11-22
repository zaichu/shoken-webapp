#[cfg(target_arch = "wasm32")]
use crate::services::encoding;
#[cfg(any(target_arch = "wasm32", test))]
use futures_util::future::{self, Either};
#[cfg(any(target_arch = "wasm32", test))]
use std::future::Future;

#[allow(async_fn_in_trait)]
pub trait MailSender {
    fn send_raw(
        &self,
        from: &str,
        to: &str,
        message: &str,
    ) -> impl Future<Output = Result<(), String>>;
}

pub struct NoopSender;

impl MailSender for NoopSender {
    fn send_raw(
        &self,
        _from: &str,
        _to: &str,
        _message: &str,
    ) -> impl Future<Output = Result<(), String>> {
        std::future::ready(Ok(()))
    }
}

pub struct FailingSender;

impl MailSender for FailingSender {
    fn send_raw(
        &self,
        _from: &str,
        _to: &str,
        _message: &str,
    ) -> impl Future<Output = Result<(), String>> {
        std::future::ready(Err("送信に失敗しました".to_string()))
    }
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) async fn send_with_timeout<F, T>(send: F, timeout: T) -> Result<(), String>
where
    F: Future<Output = Result<(), String>>,
    T: Future<Output = ()>,
{
    match future::select(Box::pin(send), Box::pin(timeout)).await {
        Either::Left((result, _)) => result,
        Either::Right(((), _)) => Err("タイムアウトしました".to_string()),
    }
}

#[cfg(target_arch = "wasm32")]
pub struct WorkerSmtpSender {
    pub smtp_user: String,
    pub smtp_pass: String,
}

#[cfg(target_arch = "wasm32")]
impl MailSender for WorkerSmtpSender {
    async fn send_raw(&self, from: &str, to: &str, message: &str) -> Result<(), String> {
        send_via_gmail(&self.smtp_user, &self.smtp_pass, from, to, message).await
    }
}

#[cfg(target_arch = "wasm32")]
async fn send_via_gmail(
    smtp_user: &str,
    smtp_pass: &str,
    from: &str,
    to: &str,
    message: &str,
) -> Result<(), String> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    async fn read_reply(
        stream: &mut tokio::io::BufReader<worker::Socket>,
    ) -> Result<String, String> {
        loop {
            let mut buf = String::new();
            let n = stream
                .read_line(&mut buf)
                .await
                .map_err(|e| format!("SMTP read 失敗: {e}"))?;
            if n == 0 {
                return Err("SMTP 接続が切断されました".to_string());
            }
            let last = buf.trim_end().to_string();
            if last.len() >= 4 && last.as_bytes()[3] == b' ' {
                return super::message::reply_code(&last)
                    .as_ref()
                    .is_some_and(|code| (200..400).contains(code))
                    .then_some(last)
                    .ok_or_else(|| "SMTP 応答が不正です".to_string());
            }
        }
    }
    async fn write_cmd(
        stream: &mut tokio::io::BufReader<worker::Socket>,
        cmd: &str,
    ) -> Result<(), String> {
        stream
            .get_mut()
            .write_all(cmd.as_bytes())
            .await
            .map_err(|e| format!("SMTP write 失敗: {e}"))?;
        stream
            .get_mut()
            .flush()
            .await
            .map_err(|e| format!("SMTP write 失敗: {e}"))?;
        Ok(())
    }
    let socket = worker::Socket::builder()
        .secure_transport(worker::SecureTransport::On)
        .connect("smtp.gmail.com", 465)
        .map_err(|e| format!("SMTP connect 失敗: {e:?}"))?;
    let mut stream = tokio::io::BufReader::new(socket);
    let greeting = read_reply(&mut stream).await?;
    if !greeting.starts_with("220") {
        return Err("SMTP 応答が不正です".to_string());
    }
    write_cmd(&mut stream, "EHLO localhost\r\n").await?;
    let ehlo = read_reply(&mut stream).await?;
    if !ehlo.starts_with("250") {
        return Err("SMTP 応答が不正です".to_string());
    }
    write_cmd(&mut stream, "AUTH LOGIN\r\n").await?;
    let auth = read_reply(&mut stream).await?;
    if !auth.starts_with("334") {
        return Err("SMTP 応答が不正です".to_string());
    }
    write_cmd(
        &mut stream,
        &format!("{}\r\n", encoding::base64_encode(smtp_user.as_bytes())),
    )
    .await?;
    let user_reply = read_reply(&mut stream).await?;
    if !user_reply.starts_with("334") {
        return Err("SMTP 応答が不正です".to_string());
    }
    write_cmd(
        &mut stream,
        &format!("{}\r\n", encoding::base64_encode(smtp_pass.as_bytes())),
    )
    .await?;
    let pass_reply = read_reply(&mut stream).await?;
    if !pass_reply.starts_with("235") {
        return Err("SMTP 応答が不正です".to_string());
    }
    write_cmd(&mut stream, &format!("MAIL FROM:<{from}>\r\n")).await?;
    let mail = read_reply(&mut stream).await?;
    if !mail.starts_with("250") {
        return Err("SMTP 応答が不正です".to_string());
    }
    write_cmd(&mut stream, &format!("RCPT TO:<{to}>\r\n")).await?;
    let rcpt = read_reply(&mut stream).await?;
    if !(rcpt.starts_with("250") || rcpt.starts_with("251")) {
        return Err("SMTP 応答が不正です".to_string());
    }
    write_cmd(&mut stream, "DATA\r\n").await?;
    let data = read_reply(&mut stream).await?;
    if !data.starts_with("354") {
        return Err("SMTP 応答が不正です".to_string());
    }
    write_cmd(&mut stream, &format!("{message}\r\n.\r\n")).await?;
    let sent = read_reply(&mut stream).await?;
    if !sent.starts_with("250") {
        return Err("SMTP 応答が不正です".to_string());
    }
    let _ = write_cmd(&mut stream, "QUIT\r\n").await;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::super::message;
    use super::*;

    #[tokio::test]
    async fn noop_sender_accepts_valid_message() {
        let message =
            message::build_message("a@example.com", "b@example.com", "hi", "body").unwrap();
        NoopSender
            .send_raw("a@example.com", "b@example.com", &message)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn failing_sender_reports_error_without_panic() {
        let message =
            message::build_message("a@example.com", "b@example.com", "hi", "body").unwrap();
        assert!(
            FailingSender
                .send_raw("a@example.com", "b@example.com", &message)
                .await
                .is_err()
        );
    }

    struct HangingSender;

    impl MailSender for HangingSender {
        async fn send_raw(&self, _from: &str, _to: &str, _message: &str) -> Result<(), String> {
            futures_util::future::pending::<Result<(), String>>().await
        }
    }

    #[tokio::test]
    async fn send_timeout_fires_before_hanging_sender_resolves() {
        let err = super::send_with_timeout(
            HangingSender.send_raw("a@example.com", "b@example.com", "hi"),
            futures_util::future::ready(()),
        )
        .await
        .expect_err("応答のない送信はタイムアウトで打ち切られること");
        assert!(err.contains("タイムアウト"), "{err}");
    }

    #[tokio::test]
    async fn send_result_passes_through_when_sender_responds_first() {
        let message =
            message::build_message("a@example.com", "b@example.com", "hi", "body").unwrap();
        super::send_with_timeout(
            NoopSender.send_raw("a@example.com", "b@example.com", &message),
            futures_util::future::pending(),
        )
        .await
        .expect("応答した送信は成功すること");
        assert!(
            super::send_with_timeout(
                FailingSender.send_raw("a@example.com", "b@example.com", &message),
                futures_util::future::pending(),
            )
            .await
            .is_err(),
            "送信の失敗はタイムアウト待ちに隠されずに返ること"
        );
    }
}
