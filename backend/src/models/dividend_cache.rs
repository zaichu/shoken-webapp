use rust_decimal::Decimal;
use serde::Serialize;
use shared::{dividend_per_share::DividendCacheStatus, value::SecurityCode};
use time::OffsetDateTime;

pub use shared::dividend_per_share::{
    DividendPerShareBatchRequest, DividendPerShareBatchResponse, DividendPerShareItem,
};

/// 配当キャッシュレコード
///
/// status × stale_at 整合ルール（is_stale / 再取得対象の判定基準）
/// | status  | stale_at    | is_stale | 再取得? | 理由                         |
/// |---------|-------------|----------|---------|------------------------------|
/// | pending | NULL        | false    | No      | 取得中のため再取得しない     |
/// | ok      | future      | false    | No      | 有効データ                   |
/// | ok      | NULL / past | true     | Yes     | stale（再取得待ち）          |
/// | zero    | future      | false    | No      | 配当なし（有効）             |
/// | zero    | NULL / past | true     | Yes     | stale（再取得待ち）          |
/// | error   | NULL        | true     | Yes     | 即再取得対象                 |
/// | error   | future      | false    | No      | 429 cooldown 中は再取得しない |
#[derive(Debug, Clone, Serialize)]
pub struct DividendCache {
    pub security_code: SecurityCode,
    pub dividend_per_share: Option<Decimal>,
    /// ok: 有配当、zero: ゼロ配当、error: 取得失敗、pending: 未取得/更新待ち
    pub status: DividendCacheStatus,
    #[serde(with = "time::serde::rfc3339::option")]
    pub fetched_at: Option<OffsetDateTime>,
    /// TTL期限。この時刻を過ぎると再取得対象（NULL かつ pending 以外 = 即再取得対象）
    #[serde(with = "time::serde::rfc3339::option")]
    pub stale_at: Option<OffsetDateTime>,
    pub provider: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    #[serde(skip_serializing)]
    pub result_dividend_2q: Option<Decimal>,
    #[serde(skip_serializing)]
    pub result_dividend_fy: Option<Decimal>,
    #[serde(skip_serializing)]
    pub forecast_dividend_2q: Option<Decimal>,
    #[serde(skip_serializing)]
    pub forecast_dividend_fy: Option<Decimal>,
    #[serde(skip_serializing)]
    pub next_forecast_dividend_2q: Option<Decimal>,
    #[serde(skip_serializing)]
    pub next_forecast_dividend_fy: Option<Decimal>,
}

impl crate::db::FromRow for DividendCache {
    fn from_row(row: &crate::db::Row) -> Result<Self, crate::db::DbError> {
        Ok(Self {
            security_code: row.try_get("security_code")?,
            dividend_per_share: row
                .try_get::<_, Option<crate::db::Numeric>>("dividend_per_share")?
                .map(|n| n.0),
            status: row.try_get("status")?,
            fetched_at: row.try_get("fetched_at")?,
            stale_at: row.try_get("stale_at")?,
            provider: row.try_get("provider")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
            result_dividend_2q: row
                .try_get::<_, Option<crate::db::Numeric>>("result_dividend_2q")
                .map_or(None, |opt| opt.map(|n| n.0)),
            result_dividend_fy: row
                .try_get::<_, Option<crate::db::Numeric>>("result_dividend_fy")
                .map_or(None, |opt| opt.map(|n| n.0)),
            forecast_dividend_2q: row
                .try_get::<_, Option<crate::db::Numeric>>("forecast_dividend_2q")
                .map_or(None, |opt| opt.map(|n| n.0)),
            forecast_dividend_fy: row
                .try_get::<_, Option<crate::db::Numeric>>("forecast_dividend_fy")
                .map_or(None, |opt| opt.map(|n| n.0)),
            next_forecast_dividend_2q: row
                .try_get::<_, Option<crate::db::Numeric>>("next_forecast_dividend_2q")
                .map_or(None, |opt| opt.map(|n| n.0)),
            next_forecast_dividend_fy: row
                .try_get::<_, Option<crate::db::Numeric>>("next_forecast_dividend_fy")
                .map_or(None, |opt| opt.map(|n| n.0)),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use postgres_types::{FromSql, Type};

    #[test]
    fn unknown_status_is_rejected_on_read() {
        assert_eq!(
            serde_json::from_str::<DividendCacheStatus>("\"ok\"").expect("ok は受け付ける"),
            DividendCacheStatus::Ok
        );
        assert!(serde_json::from_str::<DividendCacheStatus>("\"bogus\"").is_err());
        assert!(DividendCacheStatus::from_sql(&Type::VARCHAR, b"bogus").is_err());
    }

    #[test]
    fn amount_with_wrong_type_is_rejected_on_read() {
        assert!(crate::db::Numeric::from_sql(&Type::TEXT, b"1").is_err());
        assert!(crate::db::Numeric::from_sql(&Type::VARCHAR, b"bogus").is_err());
    }
}
