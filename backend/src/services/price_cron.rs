use crate::db::{Bind, Db};
use crate::errors::{ApiError, UpstreamError};
use rust_decimal::{Decimal, prelude::Signed};
use std::str::FromStr;
use std::time::Duration;
use time::{Date, OffsetDateTime};

pub const FETCH_GAP_MS: u64 = 500;

pub fn json_decimal(v: Option<&serde_json::Value>) -> Option<Decimal> {
    match v? {
        serde_json::Value::Number(n) => n
            .as_i64()
            .map(Decimal::from)
            .or_else(|| n.as_f64().and_then(Decimal::from_f64_retain)),
        serde_json::Value::String(s) => Decimal::from_str(s.trim()).ok(),
        _ => None,
    }
}

pub fn f64_price(v: f64) -> Option<Decimal> {
    Decimal::from_f64_retain(v).map(|d| d.round_dp(2).normalize())
}

pub fn check_nav_change(
    nav: Decimal,
    prev_day_change: Decimal,
    percentage_change: Decimal,
) -> Option<&'static str> {
    if nav <= Decimal::ZERO {
        return Some("nav が 0 以下");
    }
    if prev_day_change.signum() != percentage_change.signum() {
        return Some("cmp_prev_day と percentage_change の符号が不一致");
    }
    if prev_day_change.abs() > nav * Decimal::new(2, 1) {
        return Some("前日比が nav の 20% を超える");
    }
    None
}

#[cfg(any(target_arch = "wasm32", test))]
pub fn upstream_status_error(status: u16, body: String) -> ApiError {
    if status == 429 {
        UpstreamError::RateLimited.into()
    } else {
        UpstreamError::Http { status, body }.into()
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "JS から渡るエポックミリ秒は f64 で、整数にする手段は as しかない。範囲外は飽和させて None にする"
)]
pub fn scheduled_time_ms(scheduled_ms: f64) -> Option<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(scheduled_ms as i64) * 1_000_000).ok()
}

pub fn short_failure_reason(error: &ApiError) -> String {
    match error {
        ApiError::Upstream(UpstreamError::Http { status, .. }) => format!("HTTP {status}"),
        ApiError::Upstream(UpstreamError::RateLimited) => "レート制限".to_string(),
        ApiError::Upstream(UpstreamError::Invalid(_)) => "検証エラー".to_string(),
        ApiError::Upstream(UpstreamError::Decode(_)) => "応答の解析に失敗".to_string(),
        #[cfg(target_arch = "wasm32")]
        ApiError::Upstream(UpstreamError::Transport(_)) => "通信エラー".to_string(),
        ApiError::Database(_) => "保存エラー".to_string(),
        _ => "取得エラー".to_string(),
    }
}

pub async fn select_targets(
    pool: &Db,
    targets_sql: &str,
    mark_sql: &str,
    target: Date,
    limit: i64,
) -> Result<Vec<String>, ApiError> {
    let mut tx = pool.begin().await?;
    let codes: Vec<String> =
        crate::db::query(targets_sql, vec![Bind::from(target), Bind::from(limit)])
            .fetch_all::<(String,), _>(&mut tx)
            .await?
            .into_iter()
            .map(|(code,)| code)
            .collect();
    tx.commit().await?;
    if !codes.is_empty() {
        crate::db::query(mark_sql, vec![Bind::from(codes.clone())])
            .execute(pool)
            .await?;
    }
    Ok(codes)
}

pub async fn record_failure(pool: &Db, record_sql: &str, label: &str, code: &str, reason: &str) {
    if let Err(e) = crate::db::query(record_sql, vec![Bind::from(code), Bind::from(reason)])
        .execute(pool)
        .await
    {
        #[cfg(target_arch = "wasm32")]
        worker::console_error!("{}の失敗記録に失敗: cd={}, err={}", label, code, e);
        #[cfg(not(target_arch = "wasm32"))]
        tracing::error!("{}の失敗記録に失敗: cd={}, err={}", label, code, e);
    }
}

pub async fn clear_failure(pool: &Db, clear_sql: &str, label: &str, code: &str) {
    if let Err(e) = crate::db::query(clear_sql, vec![Bind::from(code)])
        .execute(pool)
        .await
    {
        #[cfg(target_arch = "wasm32")]
        worker::console_warn!("{}の失敗記録の削除に失敗: cd={}, err={}", label, code, e);
        #[cfg(not(target_arch = "wasm32"))]
        tracing::warn!("{}の失敗記録の削除に失敗: cd={}, err={}", label, code, e);
    }
}

pub const fn none_succeeded(total: usize, succeeded: usize) -> bool {
    total > 0 && succeeded == 0
}

pub(crate) async fn sleep_millis(ms: u64) {
    #[cfg(not(target_arch = "wasm32"))]
    tokio::time::sleep(Duration::from_millis(ms)).await;
    #[cfg(target_arch = "wasm32")]
    worker::Delay::from(Duration::from_millis(ms)).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn json_decimal_reads_number_and_string() {
        assert_eq!(
            json_decimal(Some(&serde_json::Value::from(44943))),
            Some(dec!(44943))
        );
        assert_eq!(
            json_decimal(Some(&serde_json::Value::from(" 44943 "))),
            Some(dec!(44943))
        );
        assert_eq!(json_decimal(Some(&serde_json::Value::from("abc"))), None);
        assert_eq!(json_decimal(Some(&serde_json::Value::Null)), None);
        assert_eq!(json_decimal(None), None);
    }

    #[test]
    fn f64_price_rounds_float_error_to_two_decimals() {
        assert_eq!(f64_price(716.5999755859375), Some(dec!(716.6)));
        assert_eq!(f64_price(3000.0), Some(dec!(3000)));
    }

    #[test]
    fn check_nav_change_matches_fund_rules() {
        assert!(check_nav_change(dec!(0), dec!(369), dec!(0.8)).is_some());
        assert!(check_nav_change(dec!(-10), dec!(369), dec!(0.8)).is_some());
        assert!(check_nav_change(dec!(44943), dec!(369), dec!(-0.8)).is_some());
        assert!(check_nav_change(dec!(44943), dec!(9000), dec!(20.0)).is_some());
        assert!(check_nav_change(dec!(44943), dec!(8988.6), dec!(20.0)).is_none());
        assert!(check_nav_change(dec!(44943), dec!(0), dec!(0)).is_none());
    }

    #[test]
    fn upstream_status_error_maps_429_for_both_feeds() {
        for status_error in [
            upstream_status_error(429, "ignored".to_string()),
            upstream_status_error(429, "other".to_string()),
        ] {
            assert!(matches!(
                status_error,
                ApiError::Upstream(UpstreamError::RateLimited)
            ));
        }
        for status in [403, 404, 500, 503] {
            match upstream_status_error(status, "bad".to_string()) {
                ApiError::Upstream(UpstreamError::Http { status: s, body }) => {
                    assert_eq!(s, status);
                    assert_eq!(body, "bad");
                }
                other => panic!("expected Http error, got {other}"),
            }
        }
    }

    #[test]
    fn short_failure_reason_matches_for_stock_and_fund() {
        let cases: [(ApiError, &str); 4] = [
            (
                ApiError::Upstream(UpstreamError::Http {
                    status: 403,
                    body: "https://example.invalid/secret".to_string(),
                }),
                "HTTP 403",
            ),
            (ApiError::Upstream(UpstreamError::RateLimited), "レート制限"),
            (
                ApiError::Upstream(UpstreamError::Invalid("理由".to_string())),
                "検証エラー",
            ),
            (
                ApiError::Upstream(UpstreamError::Decode(
                    serde_json::from_str::<serde_json::Value>("bad").unwrap_err(),
                )),
                "応答の解析に失敗",
            ),
        ];
        for (error, expected) in cases {
            let stock_reason = short_failure_reason(&error);
            let fund_reason = short_failure_reason(&error);
            assert_eq!(stock_reason, expected);
            assert_eq!(fund_reason, expected);
            assert!(!stock_reason.contains("example.invalid"));
        }
        assert_eq!(
            short_failure_reason(&ApiError::Database(crate::db::DbError::Other(
                "db down".to_string()
            ))),
            "保存エラー"
        );
        assert_eq!(short_failure_reason(&ApiError::NotFound), "取得エラー");
    }

    #[test]
    fn scheduled_time_ms_is_shared_by_both_schedules() {
        let epoch = scheduled_time_ms(0.0).expect("epoch");
        assert_eq!(epoch.unix_timestamp(), 0);
        assert_eq!(scheduled_time_ms(f64::NAN), Some(epoch));
        assert!(scheduled_time_ms(f64::INFINITY).is_none());
        assert!(scheduled_time_ms(f64::NEG_INFINITY).is_none());
        assert!(scheduled_time_ms(-1.0).is_some());
        assert!(crate::services::stock_price::should_refresh_at(f64::NAN));
        assert!(!crate::services::fund_price::should_fund_refresh_at(
            f64::NAN
        ));
        assert!(!crate::services::stock_price::should_refresh_at(
            f64::INFINITY
        ));
        assert!(!crate::services::fund_price::should_fund_refresh_at(
            f64::INFINITY
        ));
    }

    #[test]
    fn none_succeeded_matches_both_all_failed_branches() {
        assert!(!none_succeeded(0, 0));
        assert!(none_succeeded(3, 0));
        assert!(!none_succeeded(3, 1));
        assert!(!none_succeeded(3, 3));
    }
}
