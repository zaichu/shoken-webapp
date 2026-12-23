use serde::{Deserialize, Deserializer, Serializer};
use time::Date;

const ISO_DATE: &[time::format_description::FormatItem<'static>] =
    time::macros::format_description!("[year]-[month padding:none]-[day padding:none]");

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde の with が &T を受け取る形を求める"
)]
pub fn serialize<S>(date: &Date, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.collect_str(date)
}

pub fn deserialize<'de, D>(deserializer: D) -> Result<Date, D::Error>
where
    D: Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    Date::parse(&value, ISO_DATE).map_err(serde::de::Error::custom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Dated {
        #[serde(with = "super")]
        day: Date,
    }

    fn dated(day: &str) -> serde_json::Value {
        serde_json::json!({ "day": day })
    }

    #[test]
    fn valid_iso_date_round_trips() {
        let decoded: Dated = serde_json::from_value(dated("2024-01-15")).expect("有効な日付");
        assert_eq!(
            decoded.day,
            Date::from_calendar_date(2024, time::Month::January, 15).expect("有効な日付")
        );
        let json = serde_json::to_value(&decoded).expect("シリアライズできる");
        assert_eq!(json["day"], "2024-01-15");
    }

    #[test]
    fn invalid_dates_are_rejected() {
        for bad in ["2024-13-40", "", "2024/01/15", "not-a-date", "2024-02-30"] {
            assert!(
                serde_json::from_value::<Dated>(dated(bad)).is_err(),
                "{bad} は拒否される"
            );
        }
    }

    #[test]
    fn dividend_request_rejects_invalid_settlement_date() {
        let mut json = serde_json::json!({
            "settlement_date": "2024-01-15",
            "product": "国内株式",
            "account": "特定",
            "security_code": "9931",
            "security_name": "テスト株式会社",
            "unit_price": 100,
            "shares": 100,
            "dividends_before_tax": 1000,
            "taxes": 200,
            "net_amount_received": 800,
        });
        serde_json::from_value::<crate::models::dividend::CreateDividendRequest>(json.clone())
            .expect("有効な日付は受け付ける");
        json["settlement_date"] = serde_json::json!("2024-13-40");
        assert!(
            serde_json::from_value::<crate::models::dividend::CreateDividendRequest>(json).is_err()
        );
    }
}
