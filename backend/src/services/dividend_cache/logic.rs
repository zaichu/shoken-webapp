use crate::errors::UpstreamError;
use crate::services::jquants::FinSummaryData;
use rust_decimal::Decimal;
use shared::dividend_per_share::DividendCacheStatus;
use time::{Date, OffsetDateTime};

pub(super) const FORECAST_TTL_SECS: i32 = 3 * 24 * 60 * 60;

pub fn compute_is_stale(
    status: DividendCacheStatus,
    fetched_at: Option<OffsetDateTime>,
    stale_at: Option<OffsetDateTime>,
    now: OffsetDateTime,
) -> bool {
    let forecast_expired = matches!(status, DividendCacheStatus::Ok | DividendCacheStatus::Zero)
        && fetched_at.is_some_and(|fetched| {
            now - fetched > time::Duration::seconds(i64::from(FORECAST_TTL_SECS))
        });
    status != DividendCacheStatus::Pending
        && (stale_at.is_none_or(|deadline| deadline < now) || forecast_expired)
}

#[derive(Default)]
pub struct DividendSplit {
    pub result_2q: Option<Decimal>,
    pub result_fy: Option<Decimal>,
    pub forecast_2q: Option<Decimal>,
    pub forecast_fy: Option<Decimal>,
    pub next_2q: Option<Decimal>,
    pub next_fy: Option<Decimal>,
}

fn parse_dividend(raw: Option<&str>) -> Option<Decimal> {
    raw?.parse::<Decimal>().ok().filter(|v| *v >= Decimal::ZERO)
}

fn split_of(summary: &FinSummaryData) -> DividendSplit {
    DividendSplit {
        result_2q: self::parse_dividend(summary.result_dividend_2q.as_deref()),
        result_fy: self::parse_dividend(summary.result_dividend_fy.as_deref()),
        forecast_2q: self::parse_dividend(summary.forecast_dividend_2q.as_deref()),
        forecast_fy: self::parse_dividend(summary.forecast_dividend_fy.as_deref()),
        next_2q: self::parse_dividend(summary.next_forecast_dividend_2q.as_deref()),
        next_fy: self::parse_dividend(summary.next_forecast_dividend_fy.as_deref()),
    }
}

pub fn preferred_round_pair(split: &DividendSplit) -> (Option<Decimal>, Option<Decimal>) {
    if split.forecast_2q.is_some() || split.forecast_fy.is_some() {
        return (split.forecast_2q.or(split.result_2q), split.forecast_fy);
    }
    if split.next_2q.is_some() || split.next_fy.is_some() {
        return (split.next_2q, split.next_fy);
    }
    (split.result_2q, split.result_fy)
}

pub fn extract_dividend_detail(
    data: &[FinSummaryData],
) -> Result<(Decimal, DividendCacheStatus, DividendSplit, Option<Date>), UpstreamError> {
    // 有効な配当値を持つ summary の中で開示日が最大のものを選ぶ
    // 同じ開示日の場合は入力順先勝ち（元の sort_by + 線形走査と同挙動）
    let best = data
        .iter()
        .filter_map(|summary| {
            [
                summary
                    .next_year_forecast_dividend_per_share_annual
                    .as_deref(),
                summary.forecast_dividend_per_share_annual.as_deref(),
                summary.result_dividend_per_share_annual.as_deref(),
            ]
            .into_iter()
            .find_map(self::parse_dividend)
            .map(|v| (&summary.disclosed_date, v, summary))
        })
        .fold(
            None,
            |acc: Option<(&String, Decimal, &FinSummaryData)>, (date, val, summary)| match acc {
                None => Some((date, val, summary)),
                Some((best_date, _, _)) if date > best_date => Some((date, val, summary)),
                Some(prev) => Some(prev),
            },
        );

    let (_, val, summary) =
        best.ok_or_else(|| UpstreamError::Invalid("有効な年間配当がありません".into()))?;
    let status = if val == Decimal::ZERO {
        DividendCacheStatus::Zero
    } else {
        DividendCacheStatus::Ok
    };
    let disclosed_date = Date::parse(
        &summary.disclosed_date,
        time::macros::format_description!("[year]-[month]-[day]"),
    )
    .ok();
    Ok((val, status, self::split_of(summary), disclosed_date))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::jquants::FinSummaryData;
    use rust_decimal_macros::dec;

    fn make_summary(
        disc_date: &str,
        nx_div: Option<&str>,
        f_div: Option<&str>,
        div: Option<&str>,
    ) -> FinSummaryData {
        serde_json::from_value(serde_json::json!({
            "DiscDate": disc_date,
            "Code": "9931",
            "DocType": "test",
            "NxFDivAnn": nx_div,
            "FDivAnn": f_div,
            "DivAnn": div,
        }))
        .expect("FinSummaryData のパースに失敗")
    }

    #[test]
    fn test_extract_dividend() {
        for (data, expected_value, expected_status) in [
            (
                vec![self::make_summary("2024-01-01", Some("100.0"), None, None)],
                dec!(100.0),
                DividendCacheStatus::Ok,
            ),
            (
                vec![self::make_summary("2024-01-01", Some("0.0"), None, None)],
                dec!(0.0),
                DividendCacheStatus::Zero,
            ),
            (
                vec![self::make_summary(
                    "2024-01-01",
                    Some("200.0"),
                    Some("100.0"),
                    Some("50.0"),
                )],
                dec!(200.0),
                DividendCacheStatus::Ok,
            ),
            (
                vec![self::make_summary("2024-01-01", None, None, Some("75.0"))],
                dec!(75.0),
                DividendCacheStatus::Ok,
            ),
            (
                vec![self::make_summary(
                    "2024-01-01",
                    Some(""),
                    Some("100.0"),
                    None,
                )],
                dec!(100.0),
                DividendCacheStatus::Ok,
            ),
            (
                vec![self::make_summary(
                    "2024-01-01",
                    Some("N/A"),
                    Some("100.0"),
                    None,
                )],
                dec!(100.0),
                DividendCacheStatus::Ok,
            ),
        ] {
            let (value, status, _, _) = super::extract_dividend_detail(&data).unwrap();

            assert_eq!(value, expected_value);
            assert_eq!(status, expected_status);
        }

        let (value, status, _, _) = super::extract_dividend_detail(&[
            self::make_summary("2023-01-01", None, None, Some("30.0")),
            self::make_summary("2024-01-01", None, None, Some("60.0")),
        ])
        .unwrap();

        assert_eq!(value, dec!(60.0));
        assert_eq!(status, DividendCacheStatus::Ok);
    }

    #[test]
    fn test_extract_dividend_same_date_uses_first_input_order() {
        // 同じ disclosed_date を持つ複数 summary がある場合、入力順で最初に現れた
        // valid dividend が採用される。この値が persistence.rs によって DB に書き込まれるため、
        // 後続の summary の値に変わらないことを保証する回帰テスト。
        let (value, status, _, _) = super::extract_dividend_detail(&[
            self::make_summary("2024-01-01", None, None, Some("30.0")),
            self::make_summary("2024-01-01", None, None, Some("99.0")),
        ])
        .unwrap();
        assert_eq!(value, dec!(30.0));
        assert_eq!(status, DividendCacheStatus::Ok);
    }

    #[test]
    fn test_extract_dividend_from_upstream_response() {
        use crate::services::jquants::FinSummaryResponse;
        use serde_json::json;

        // HTTP と同じデシリアライズ経路で、欠損値と優先順位を固定する。
        for (fields, expected, status) in [
            (
                json!({"NxFDivAnn": "12.345", "FDivAnn": "20", "DivAnn": "30"}),
                dec!(12.345),
                DividendCacheStatus::Ok,
            ),
            (
                json!({"NxFDivAnn": "", "FDivAnn": "N/A", "DivAnn": "30"}),
                dec!(30.0),
                DividendCacheStatus::Ok,
            ),
            (
                json!({"NxFDivAnn": "0", "FDivAnn": "20"}),
                dec!(0.0),
                DividendCacheStatus::Zero,
            ),
            (
                json!({"NxFDivAnn": "-2.5", "FDivAnn": "20"}),
                dec!(20),
                DividendCacheStatus::Ok,
            ),
            (
                json!({"NxFDivAnn": "bad", "FDivAnn": "20"}),
                dec!(20.0),
                DividendCacheStatus::Ok,
            ),
        ] {
            let mut row = json!({
                "DiscDate": "2024-05-10", "Code": "9904", "DocType": "FY",
                "Sales": "123456789", "UnknownField": {"nested": [1, 2]}
            });
            row.as_object_mut()
                .expect("オブジェクト")
                .extend(fields.as_object().expect("オブジェクト").clone());
            let upstream: FinSummaryResponse =
                serde_json::from_value(json!({"data": [row]})).expect("上流 JSON");
            let (value, actual_status, _, _) =
                super::extract_dividend_detail(&upstream.data).unwrap();
            assert_eq!((value, actual_status), (expected, status));
        }
    }

    #[test]
    fn missing_or_invalid_annual_dividend_is_an_error() {
        let missing = serde_json::from_value(serde_json::json!({
            "DiscDate": "2024-01-01", "Code": "9931", "DocType": "test"
        }))
        .unwrap();
        for data in [
            vec![],
            vec![missing],
            vec![self::make_summary("2024-01-01", None, None, None)],
            vec![self::make_summary(
                "2024-01-01",
                Some(""),
                Some(""),
                Some(""),
            )],
            vec![self::make_summary("2024-01-01", None, Some("N/A"), None)],
            vec![self::make_summary("2024-01-01", None, None, Some("-1"))],
        ] {
            assert!(matches!(
                super::extract_dividend_detail(&data),
                Err(UpstreamError::Invalid(_))
            ));
        }
    }

    #[test]
    fn test_extract_dividend_skips_newer_invalid_rows() {
        let data = [
            self::make_summary("2025-01-01", Some("N/A"), Some(""), None),
            self::make_summary("2024-01-01", None, Some("42.5"), None),
            self::make_summary("2023-01-01", Some("100"), None, None),
            self::make_summary("2024-01-01", Some("99"), None, None),
        ];
        let (value, status, _, disclosed) = super::extract_dividend_detail(&data).unwrap();
        assert_eq!(disclosed, Some(time::macros::date!(2024 - 01 - 01)));
        assert_eq!((value, status), (dec!(42.5), DividendCacheStatus::Ok));
    }

    fn make_split_summary(
        disc_date: &str,
        annual: (&str, &str, &str),
        split: (&str, &str, &str, &str, &str, &str),
    ) -> FinSummaryData {
        let opt = |v: &str| {
            if v == "null" {
                serde_json::Value::Null
            } else {
                serde_json::Value::String(v.to_string())
            }
        };
        serde_json::from_value(serde_json::json!({
            "DiscDate": disc_date,
            "Code": "9931",
            "DocType": "test",
            "NxFDivAnn": opt(annual.0),
            "FDivAnn": opt(annual.1),
            "DivAnn": opt(annual.2),
            "NxFDiv2Q": opt(split.0),
            "NxFDivFY": opt(split.1),
            "FDiv2Q": opt(split.2),
            "FDivFY": opt(split.3),
            "Div2Q": opt(split.4),
            "DivFY": opt(split.5),
        }))
        .expect("FinSummaryData のパースに失敗")
    }

    #[test]
    fn test_detail_keeps_split_from_same_best_row() {
        let data = [
            self::make_split_summary(
                "2024-01-01",
                ("null", "100", "50"),
                ("null", "null", "30", "70", "10", "20"),
            ),
            self::make_split_summary(
                "2023-01-01",
                ("200", "null", "null"),
                ("90", "110", "null", "null", "null", "null"),
            ),
        ];
        let (value, status, split, _) = super::extract_dividend_detail(&data).unwrap();
        assert_eq!(value, dec!(100));
        assert_eq!(status, DividendCacheStatus::Ok);
        assert_eq!(split.forecast_2q, Some(dec!(30)));
        assert_eq!(split.forecast_fy, Some(dec!(70)));
        assert_eq!(split.result_2q, Some(dec!(10)));
        assert_eq!(split.next_2q, None);
    }

    #[test]
    fn test_detail_missing_split_is_undecided_when_total_only() {
        let data = [self::make_split_summary(
            "2024-01-01",
            ("null", "80", "null"),
            ("", "-", "N/A", "bad", "", "-"),
        )];
        let (value, status, split, _) = super::extract_dividend_detail(&data).unwrap();
        assert_eq!(value, dec!(80));
        assert_eq!(status, DividendCacheStatus::Ok);
        assert_eq!(split.forecast_2q, None);
        assert_eq!(split.forecast_fy, None);
        assert_eq!(split.result_2q, None);
        assert_eq!(split.next_2q, None);
    }

    #[test]
    fn test_detail_annual_wins_when_split_sum_mismatches() {
        let data = [self::make_split_summary(
            "2024-01-01",
            ("null", "100", "null"),
            ("null", "null", "30", "30", "null", "null"),
        )];
        let (value, status, split, _) = super::extract_dividend_detail(&data).unwrap();
        assert_eq!(value, dec!(100));
        assert_eq!(status, DividendCacheStatus::Ok);
        assert_eq!(split.forecast_2q, Some(dec!(30)));
        assert_eq!(split.forecast_fy, Some(dec!(30)));
    }

    #[test]
    fn test_detail_status_ignores_split() {
        let data = [self::make_split_summary(
            "2024-01-01",
            ("null", "0", "null"),
            ("null", "null", "10", "10", "null", "null"),
        )];
        let (value, status, split, _) = super::extract_dividend_detail(&data).unwrap();
        assert_eq!(value, dec!(0));
        assert_eq!(status, DividendCacheStatus::Zero);
        assert_eq!(split.forecast_2q, Some(dec!(10)));
    }

    #[test]
    fn missing_interim_forecast_uses_only_the_same_year_result() {
        let data = [self::make_split_summary(
            "2024-11-01",
            ("", "62", ""),
            ("", "", "", "36", "26", ""),
        )];
        let (_, _, mut split, _) = super::extract_dividend_detail(&data).unwrap();
        assert_eq!(
            super::preferred_round_pair(&split),
            (Some(dec!(26)), Some(dec!(36)))
        );
        split.forecast_2q = Some(dec!(0));
        assert_eq!(
            super::preferred_round_pair(&split),
            (Some(dec!(0)), Some(dec!(36)))
        );
        split.forecast_2q = None;
        split.forecast_fy = None;
        split.next_fy = Some(dec!(40));
        assert_eq!(super::preferred_round_pair(&split), (None, Some(dec!(40))));
    }

    #[test]
    fn test_preferred_round_pair_prefers_forecast_then_next_then_result() {
        let forecast = DividendSplit {
            result_2q: Some(dec!(1)),
            result_fy: Some(dec!(2)),
            forecast_2q: Some(dec!(30)),
            forecast_fy: Some(dec!(70)),
            next_2q: Some(dec!(90)),
            next_fy: Some(dec!(110)),
        };
        assert_eq!(
            preferred_round_pair(&forecast),
            (Some(dec!(30)), Some(dec!(70)))
        );
        let next_only = DividendSplit {
            result_2q: Some(dec!(1)),
            result_fy: Some(dec!(2)),
            forecast_2q: None,
            forecast_fy: None,
            next_2q: Some(dec!(90)),
            next_fy: None,
        };
        assert_eq!(preferred_round_pair(&next_only), (Some(dec!(90)), None));
        let result_only = DividendSplit {
            result_2q: None,
            result_fy: Some(dec!(20)),
            forecast_2q: None,
            forecast_fy: None,
            next_2q: None,
            next_fy: None,
        };
        assert_eq!(preferred_round_pair(&result_only), (None, Some(dec!(20))));
        assert_eq!(
            super::preferred_round_pair(&DividendSplit::default()),
            (None, None)
        );
    }

    #[test]
    fn test_preferred_round_pair_uses_forecast_when_only_one_side_present() {
        let split = DividendSplit {
            result_2q: None,
            result_fy: None,
            forecast_2q: Some(dec!(30)),
            forecast_fy: None,
            next_2q: Some(dec!(90)),
            next_fy: Some(dec!(110)),
        };
        assert_eq!(preferred_round_pair(&split), (Some(dec!(30)), None));
    }

    #[test]
    fn test_compute_is_stale() {
        let now = OffsetDateTime::parse(
            "2024-01-10T00:00:00Z",
            &time::format_description::well_known::Rfc3339,
        )
        .expect("固定時刻のパースに失敗");
        let past = Some(now - time::Duration::hours(1));
        let future = Some(now + time::Duration::days(7));

        for (status, stale_at, expected) in [
            (DividendCacheStatus::Pending, None, false),
            (DividendCacheStatus::Error, None, true),
            // 429 cooldown 中は error + future stale_at でも stale 扱いしない
            (DividendCacheStatus::Error, future, false),
            (DividendCacheStatus::Ok, past, true),
            (DividendCacheStatus::Ok, future, false),
            // stale_at == now はまだ stale でない（期限切れは厳密に過去のみ）
            (DividendCacheStatus::Ok, Some(now), false),
            (DividendCacheStatus::Ok, None, true),
        ] {
            assert_eq!(compute_is_stale(status, None, stale_at, now), expected);
        }
    }

    #[test]
    fn recent_forecasts_expire_before_the_stored_seven_day_deadline() {
        let fetched = OffsetDateTime::UNIX_EPOCH;
        let stored_deadline = fetched + time::Duration::days(7);
        for status in [DividendCacheStatus::Ok, DividendCacheStatus::Zero] {
            assert!(!compute_is_stale(
                status,
                Some(fetched),
                Some(stored_deadline),
                fetched + time::Duration::days(3)
            ));
            assert!(compute_is_stale(
                status,
                Some(fetched),
                Some(stored_deadline),
                fetched + time::Duration::days(3) + time::Duration::SECOND
            ));
        }
        assert!(!compute_is_stale(
            DividendCacheStatus::Error,
            Some(fetched),
            Some(stored_deadline),
            fetched + time::Duration::days(4)
        ));
    }
}
