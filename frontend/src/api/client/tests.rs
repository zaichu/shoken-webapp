use super::*;
use crate::ui::labels;

#[test]
fn retryable_errors() {
    assert!(ApiError::Network.is_retryable());
    assert!(ApiError::Timeout.is_retryable());
    assert!(ApiError::http(500).is_retryable());
    assert!(ApiError::http(503).is_retryable());
    assert!(!ApiError::http(400).is_retryable());
    assert!(!ApiError::http(401).is_retryable());
    assert!(!ApiError::http(403).is_retryable());
    assert!(!ApiError::http(404).is_retryable());
    // 呼び出し側の継続条件による中断はサーバーの応答ではないので再送しない
    assert!(!ApiError::Cancelled.is_retryable());
    assert!(!ApiError::Parse.is_retryable());
}

#[test]
fn unauthorized_detection() {
    assert!(ApiError::http(401).is_unauthorized());
    assert!(!ApiError::http(403).is_unauthorized());
    assert!(!ApiError::Network.is_unauthorized());
}

#[test]
fn user_message_maps_status_to_text() {
    assert_eq!(ApiError::http(401).user_message(), "ログインが必要です");
    assert_eq!(
        ApiError::http(404).user_message(),
        "指定されたリソースが見つかりません"
    );
    assert_eq!(
        ApiError::http(500).user_message(),
        "サーバーエラーが発生しました。しばらくしてから再度お試しください"
    );
    assert_eq!(
        ApiError::Network.user_message(),
        "ネットワーク接続を確認してください"
    );
    assert_eq!(
        ApiError::http(400).user_message(),
        "入力内容を確認してください"
    );
    assert_eq!(
        ApiError::http(403).user_message(),
        "このリソースへのアクセス権限がありません"
    );
    assert_eq!(
        ApiError::http(418).user_message(),
        "エラーが発生しました (ステータス: 418)"
    );
    assert_eq!(ApiError::Parse.user_message(), labels::API_DATA_LOAD_FAILED);
}

#[test]
fn display_uses_user_message() {
    for error in [
        ApiError::Network,
        ApiError::Timeout,
        ApiError::Parse,
        ApiError::http(404),
    ] {
        assert_eq!(format!("{error}"), error.user_message());
    }
}

#[test]
fn base_url_comes_from_build_env_or_empty() {
    assert_eq!(
        ApiClient::base_url(),
        option_env!("SHOKEN_WEBAPI_URL").unwrap_or("")
    );
}

#[test]
fn with_max_retries_overrides_only_retry_count() {
    let client = ApiClient::auth_client().with_max_retries(7);
    assert_eq!(client.max_retries, 7);
    assert_eq!(client.timeout_ms, AUTH_TIMEOUT_MS);
    assert_eq!(client.retry_delay_ms, AUTH_RETRY_DELAY_MS);
}

#[test]
fn with_timeout_ms_overrides_only_timeout() {
    let client = ApiClient::auth_client().with_timeout_ms(7_000);
    assert_eq!(client.timeout_ms, 7_000);
    assert_eq!(client.max_retries, AUTH_MAX_RETRIES);
    assert_eq!(client.retry_delay_ms, AUTH_RETRY_DELAY_MS);
}

#[test]
fn message_maps_variant_and_status_to_text() {
    for (error, expected) in [
        (ApiError::Network, "ネットワークエラーが発生しました"),
        (ApiError::Timeout, "リクエストがタイムアウトしました"),
        (ApiError::Parse, "応答の解析に失敗しました"),
        (ApiError::http(400), "リクエストが不正です"),
        (
            ApiError::Http {
                status: 400,
                server_message: Some("CSVファイル（.csv）のみアップロードできます".to_string()),
            },
            "CSVファイル（.csv）のみアップロードできます",
        ),
        (ApiError::http(401), "認証が必要です"),
        (ApiError::http(403), "アクセスが拒否されました"),
        (ApiError::http(404), "リソースが見つかりません"),
        (ApiError::http(500), "サーバーエラーが発生しました"),
        (ApiError::http(503), "サーバーエラーが発生しました"),
        (
            ApiError::http(501),
            "エラーが発生しました (ステータス: 501)",
        ),
        (
            ApiError::http(418),
            "エラーが発生しました (ステータス: 418)",
        ),
    ] {
        assert_eq!(error.message(), expected);
    }
}

#[test]
fn client_profiles_have_expected_defaults() {
    let default = ApiClient::default_client();
    assert_eq!(default.timeout_ms, 30_000);
    assert_eq!(default.max_retries, 3);
    let read = ApiClient::read_client();
    assert_eq!(read.timeout_ms, 10_000);
    assert_eq!(read.max_retries, 1);
    let auth = ApiClient::auth_client();
    assert_eq!(auth.timeout_ms, 5_000);
    assert_eq!(auth.max_retries, 1);
    assert_eq!(auth.retry_delay_ms, 500);
    assert_eq!(auth.retry_multiplier, 1);
}

#[test]
fn url_building() {
    let client = ApiClient::new(String::new(), 1, 0, 1, 1);
    assert_eq!(client.url("/api/v1/session", &[]), "/api/v1/session");
    assert_eq!(
        client.url("/api/v1/stocks", &[("query", "9905")]),
        "/api/v1/stocks?query=9905"
    );
    let prefixed = ApiClient::new("https://example.test".to_string(), 1, 0, 1, 1);
    assert_eq!(
        prefixed.url("/api/v1/session", &[]),
        "https://example.test/api/v1/session"
    );
}

#[test]
fn timeout_conversion_saturates_out_of_range() {
    assert_eq!(timeout_ms_u32(1_000), 1_000);
    assert_eq!(timeout_ms_u32(u64::from(u32::MAX)), u32::MAX);
    assert_eq!(timeout_ms_u32(u64::from(u32::MAX) + 1), u32::MAX);
    assert_eq!(timeout_ms_u32(u64::MAX), u32::MAX);
}

fn retry_test_client(max_retries: u32, retry_delay_ms: u64, retry_multiplier: u64) -> ApiClient {
    ApiClient::new(
        String::new(),
        1_000,
        max_retries,
        retry_delay_ms,
        retry_multiplier,
    )
}

#[test]
fn server_message_extraction_keeps_backend_message() {
    assert_eq!(
        extract_server_message(r#"{"error":{"message":"入力内容を確認してください"}}"#),
        Some("入力内容を確認してください".to_string())
    );
    assert_eq!(
        extract_server_message(r#"{"error":{"message":"oops","code":400}}"#),
        Some("oops".to_string())
    );
    for body in [
        "",
        "not json",
        "[]",
        "{}",
        r#"{"error":{}}"#,
        r#"{"error":{"message":42}}"#,
        r#"{"error":{"message":null}}"#,
        r#"{"message":"入力内容を確認してください"}"#,
    ] {
        assert_eq!(extract_server_message(body), None);
    }
}

#[test]
fn execute_returns_success_without_wait() {
    let client = retry_test_client(3, 1_000, 2);
    let calls = std::cell::Cell::new(0);
    let waits = std::cell::RefCell::new(Vec::new());
    let result = crate::testing::block_on(client.execute_with(
        || {
            calls.set(calls.get() + 1);
            std::future::ready(Ok("ok".to_string()))
        },
        |ms| {
            waits.borrow_mut().push(ms);
            std::future::ready(())
        },
    ));
    assert_eq!(result.unwrap(), "ok");
    assert_eq!(calls.get(), 1);
    assert!(waits.borrow().is_empty());
}

#[test]
fn execute_retries_retryable_errors_then_returns_body() {
    for error in [
        ApiError::Network,
        ApiError::Timeout,
        ApiError::http(500),
        ApiError::http(503),
    ] {
        let client = retry_test_client(3, 1_000, 2);
        let calls = std::cell::Cell::new(0);
        let waits = std::cell::RefCell::new(Vec::new());
        let result = crate::testing::block_on(client.execute_with(
            || {
                calls.set(calls.get() + 1);
                if calls.get() == 1 {
                    std::future::ready(Err(error.clone()))
                } else {
                    std::future::ready(Ok("ok".to_string()))
                }
            },
            |ms| {
                waits.borrow_mut().push(ms);
                std::future::ready(())
            },
        ));
        assert_eq!(result.unwrap(), "ok");
        assert_eq!(calls.get(), 2);
        assert_eq!(*waits.borrow(), vec![1_000]);
    }
}

#[test]
fn execute_stops_immediately_for_non_retryable_errors() {
    for error in [
        ApiError::http(400),
        ApiError::http(401),
        ApiError::http(403),
        ApiError::http(404),
        ApiError::http(418),
        ApiError::Cancelled,
        ApiError::Parse,
    ] {
        let client = retry_test_client(3, 1_000, 2);
        let calls = std::cell::Cell::new(0);
        let waits = std::cell::RefCell::new(Vec::new());
        let result = crate::testing::block_on(client.execute_with(
            || {
                calls.set(calls.get() + 1);
                std::future::ready(Err(error.clone()))
            },
            |ms| {
                waits.borrow_mut().push(ms);
                std::future::ready(())
            },
        ));
        assert_eq!(result.unwrap_err(), error);
        assert_eq!(calls.get(), 1);
        assert!(waits.borrow().is_empty());
    }
}

#[test]
fn execute_preserves_unauthorized_without_retry() {
    let unauthorized = ApiError::Http {
        status: 401,
        server_message: Some("認証が必要です".to_string()),
    };
    let client = retry_test_client(3, 1_000, 2);
    let calls = std::cell::Cell::new(0);
    let waits = std::cell::RefCell::new(Vec::new());
    let result = crate::testing::block_on(client.execute_with(
        || {
            calls.set(calls.get() + 1);
            std::future::ready(Err(unauthorized.clone()))
        },
        |ms| {
            waits.borrow_mut().push(ms);
            std::future::ready(())
        },
    ));
    assert_eq!(result.unwrap_err(), unauthorized);
    assert_eq!(calls.get(), 1);
    assert!(waits.borrow().is_empty());
}

#[test]
fn execute_gives_up_after_max_retries() {
    let client = retry_test_client(2, 1_000, 2);
    let calls = std::cell::Cell::new(0);
    let waits = std::cell::RefCell::new(Vec::new());
    let result = crate::testing::block_on(client.execute_with(
        || {
            calls.set(calls.get() + 1);
            std::future::ready(Err(ApiError::Network))
        },
        |ms| {
            waits.borrow_mut().push(ms);
            std::future::ready(())
        },
    ));
    assert_eq!(result.unwrap_err(), ApiError::Network);
    assert_eq!(calls.get(), 3);
    assert_eq!(*waits.borrow(), vec![1_000, 2_000]);
}

#[test]
fn execute_does_not_retry_when_retries_disabled() {
    let client = retry_test_client(0, 1_000, 2);
    let calls = std::cell::Cell::new(0);
    let waits = std::cell::RefCell::new(Vec::new());
    let result = crate::testing::block_on(client.execute_with(
        || {
            calls.set(calls.get() + 1);
            std::future::ready(Err(ApiError::http(500)))
        },
        |ms| {
            waits.borrow_mut().push(ms);
            std::future::ready(())
        },
    ));
    assert_eq!(result.unwrap_err(), ApiError::http(500));
    assert_eq!(calls.get(), 1);
    assert!(waits.borrow().is_empty());
}

#[test]
fn execute_waits_longer_on_each_retry() {
    let client = retry_test_client(5, 1_000, 2);
    let failures = std::cell::Cell::new(3);
    let waits = std::cell::RefCell::new(Vec::new());
    let result = crate::testing::block_on(client.execute_with(
        || {
            if failures.get() > 0 {
                failures.set(failures.get() - 1);
                std::future::ready(Err(ApiError::Network))
            } else {
                std::future::ready(Ok("ok".to_string()))
            }
        },
        |ms| {
            waits.borrow_mut().push(ms);
            std::future::ready(())
        },
    ));
    assert_eq!(result.unwrap(), "ok");
    assert_eq!(*waits.borrow(), vec![1_000, 2_000, 4_000]);

    let steady = retry_test_client(5, 500, 1);
    let failures = std::cell::Cell::new(2);
    let waits = std::cell::RefCell::new(Vec::new());
    let result = crate::testing::block_on(steady.execute_with(
        || {
            if failures.get() > 0 {
                failures.set(failures.get() - 1);
                std::future::ready(Err(ApiError::Timeout))
            } else {
                std::future::ready(Ok("ok".to_string()))
            }
        },
        |ms| {
            waits.borrow_mut().push(ms);
            std::future::ready(())
        },
    ));
    assert_eq!(result.unwrap(), "ok");
    assert_eq!(*waits.borrow(), vec![500, 500]);
}
