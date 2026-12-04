use crate::services::encoding;

pub const SENDER_DISPLAY_NAME: &str = "証券Web";

pub fn header_value_safe(value: &str) -> bool {
    !value.is_empty() && !value.bytes().any(|b| b == b'\r' || b == b'\n')
}

pub fn email_safe(email: &str) -> bool {
    if !header_value_safe(email) || email.len() > 254 || email.contains(' ') {
        return false;
    }
    let mut parts = email.split('@');
    matches!(
        (parts.next(), parts.next(), parts.next()),
        (Some(_), Some(_), None)
    )
}

fn encode_subject(subject: &str) -> String {
    if subject.is_ascii() {
        subject.to_string()
    } else {
        format!(
            "=?UTF-8?B?{}?=",
            encoding::base64_encode(subject.as_bytes())
        )
    }
}

pub fn build_message(from: &str, to: &str, subject: &str, body: &str) -> Result<String, String> {
    if !email_safe(from) || !email_safe(to) {
        return Err("宛先の形式が不正です".to_string());
    }
    if !header_value_safe(subject) {
        return Err("件名の形式が不正です".to_string());
    }
    let normalized_body = body
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n");
    let encoded_sender = format!(
        "=?UTF-8?B?{}?=",
        encoding::base64_encode(SENDER_DISPLAY_NAME.as_bytes())
    );
    Ok(format!(
        "From: {encoded_sender} <{from}>\r\nTo: {to}\r\nSubject: {}\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n{normalized_body}\r\n",
        encode_subject(subject)
    ))
}

pub fn reply_code(line: &str) -> Option<u16> {
    line.get(..3)?.parse().ok()
}

pub const fn login_notification_subject() -> &'static str {
    "新しい端末からのログインがありました"
}

pub fn login_notification_body(
    occurred_at: &str,
    place: &str,
    agent: &str,
    logout_url: &str,
) -> String {
    format!(
        "新しい端末または新しい場所からのログインがありました。\n\n日時: {occurred_at}\n場所: {place}\nブラウザ・OS: {agent}\n\n心当たりがない場合は、次のリンクからすべての端末をログアウトしてください(24時間以内・1回限り有効です)。\n{logout_url}\n\nオフでも、ログインの記録は残ります。"
    )
}

pub fn logout_url(frontend_url: &str, token: &str) -> String {
    format!(
        "{}/settings?notify_token={}",
        frontend_url.trim_end_matches('/'),
        token
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn rejects_header_injection() {
        for bad in ["a\r\nBcc: x@example.com", "a\nBcc: x", "\r", "\n"] {
            assert!(!header_value_safe(bad), "{bad:?}");
            assert!(!email_safe(&format!("{bad}@example.com")));
        }
        assert!(email_safe("user@example.com"));
        assert!(!email_safe("not-an-email"));
        assert!(!email_safe("a@b@c.com"));
        assert!(!email_safe("a b@example.com"));
        assert_eq!(
            build_message("a@example.com", "b@example.com", "bad\r\nsubject", "hi").unwrap_err(),
            "件名の形式が不正です"
        );
        assert_eq!(
            build_message("a@example.com", "evil\r\nTo: x", "hi", "body").unwrap_err(),
            "宛先の形式が不正です"
        );
    }

    #[test]
    fn builds_ascii_and_multibyte_subjects() {
        let ascii = build_message("a@example.com", "b@example.com", "hello", "hi").unwrap();
        assert!(ascii.contains("Subject: hello\r\n"));
        let jp = build_message("a@example.com", "b@example.com", "あいう", "本文").unwrap();
        assert!(jp.contains("Subject: =?UTF-8?B?"));
        assert!(jp.contains("Content-Type: text/plain; charset=utf-8"));
        assert!(!jp.contains("宛先"));
    }

    #[test]
    fn from_header_uses_encoded_display_name() {
        let message = build_message("a@example.com", "b@example.com", "hi", "body").unwrap();
        let expected = format!(
            "From: =?UTF-8?B?{}?= <a@example.com>\r\n",
            encoding::base64_encode(SENDER_DISPLAY_NAME.as_bytes())
        );
        assert!(message.starts_with(&expected), "{message}");
        assert_eq!(
            build_message("a\n@example.com", "b@example.com", "hi", "body").unwrap_err(),
            "宛先の形式が不正です"
        );
    }

    #[test]
    fn reply_codes_parse_three_digits_only() {
        assert_eq!(reply_code("220 smtp ready"), Some(220));
        assert_eq!(reply_code("235 ok"), Some(235));
        assert_eq!(reply_code("22"), None);
        assert_eq!(reply_code("abc"), None);
    }

    #[test]
    fn logout_link_points_to_settings_with_token() {
        let url = logout_url("https://app.example/", "tok123");
        assert_eq!(url, "https://app.example/settings?notify_token=tok123");
    }

    #[test]
    fn notification_body_contains_expected_parts() {
        let body = login_notification_body(
            "2026/10/31 16:38 JST",
            "東京都, 日本",
            "Chrome / Windows",
            "https://app/settings?notify_token=x",
        );
        for part in [
            "2026/10/31 16:38 JST",
            "東京都, 日本",
            "Chrome / Windows",
            "https://app/settings?notify_token=x",
            "24時間",
            "1回限り",
        ] {
            assert!(body.contains(part), "{part}");
        }
    }
}
