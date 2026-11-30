use crate::services::jquants::FinSummaryData;
use rust_decimal::Decimal;
use shared::dividend_per_share::DividendCacheStatus;
use time::OffsetDateTime;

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

pub struct DividendSplit {
    pub result_2q: Option<Decimal>,
    pub result_fy: Option<Decimal>,
    pub forecast_2q: Option<Decimal>,
    pub forecast_fy: Option<Decimal>,
    pub next_2q: Option<Decimal>,
    pub next_fy: Option<Decimal>,
}

impl DividendSplit {
    const fn empty() -> Self {
        Self {
            result_2q: None,
            result_fy: None,
            forecast_2q: None,
            forecast_fy: None,
            next_2q: None,
            next_fy: None,
        }
    }
}

fn parse_annual_value(raw: Option<&str>) -> Option<Decimal> {
    raw.filter(|s| !s.is_empty())
        .and_then(|s| s.parse::<Decimal>().ok())
}

fn parse_split_value(raw: Option<&str>) -> Option<Decimal> {
    parse_annual_value(raw).filter(|v| *v >= Decimal::ZERO)
}

fn split_of(summary: &FinSummaryData) -> DividendSplit {
    DividendSplit {
        result_2q: parse_split_value(summary.result_dividend_2q.as_deref()),
        result_fy: parse_split_value(summary.result_dividend_fy.as_deref()),
        forecast_2q: parse_split_value(summary.forecast_dividend_2q.as_deref()),
        forecast_fy: parse_split_value(summary.forecast_dividend_fy.as_deref()),
        next_2q: parse_split_value(summary.next_forecast_dividend_2q.as_deref()),
        next_fy: parse_split_value(summary.next_forecast_dividend_fy.as_deref()),
    }
}

pub const fn preferred_round_pair(split: &DividendSplit) -> (Option<Decimal>, Option<Decimal>) {
    if split.forecast_2q.is_some() || split.forecast_fy.is_some() {
        return (split.forecast_2q, split.forecast_fy);
    }
    if split.next_2q.is_some() || split.next_fy.is_some() {
        return (split.next_2q, split.next_fy);
    }
    (split.result_2q, split.result_fy)
}

pub fn extract_dividend_detail(
    data: &[FinSummaryData],
) -> (Option<Decimal>, DividendCacheStatus, DividendSplit) {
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
            .flatten()
            .filter(|s| !s.is_empty())
            .find_map(|s| s.parse::<Decimal>().ok())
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

    if let Some((_, val, summary)) = best {
        let status = if val > Decimal::ZERO {
            DividendCacheStatus::Ok
        } else {
            DividendCacheStatus::Zero
        };
        return (Some(val), status, split_of(summary));
    }

    // 配当情報が見つからない → ゼロ配当として扱う
    (
        Some(Decimal::ZERO),
        DividendCacheStatus::Zero,
        DividendSplit::empty(),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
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
                vec![make_summary("2024-01-01", Some("100.0"), None, None)],
                Some(dec!(100.0)),
                DividendCacheStatus::Ok,
            ),
            (
                vec![make_summary("2024-01-01", Some("0.0"), None, None)],
                Some(dec!(0.0)),
                DividendCacheStatus::Zero,
            ),
            (
                vec![make_summary(
                    "2024-01-01",
                    Some("200.0"),
                    Some("100.0"),
                    Some("50.0"),
                )],
                Some(dec!(200.0)),
                DividendCacheStatus::Ok,
            ),
            (
                vec![make_summary("2024-01-01", None, None, Some("75.0"))],
                Some(dec!(75.0)),
                DividendCacheStatus::Ok,
            ),
            (
                vec![make_summary("2024-01-01", Some(""), Some("100.0"), None)],
                Some(dec!(100.0)),
                DividendCacheStatus::Ok,
            ),
            (
                vec![make_summary("2024-01-01", Some(""), Some(""), Some(""))],
                Some(dec!(0.0)),
                DividendCacheStatus::Zero,
            ),
            (
                vec![make_summary("2024-01-01", Some("N/A"), Some("100.0"), None)],
                Some(dec!(100.0)),
                DividendCacheStatus::Ok,
            ),
            (vec![], Some(dec!(0.0)), DividendCacheStatus::Zero),
        ] {
            let (value, status, _) = extract_dividend_detail(&data);

            assert_eq!(value, expected_value);
            assert_eq!(status, expected_status);
        }

        let (value, status, _) = extract_dividend_detail(&[
            make_summary("2023-01-01", None, None, Some("30.0")),
            make_summary("2024-01-01", None, None, Some("60.0")),
        ]);

        assert_eq!(value, Some(dec!(60.0)));
        assert_eq!(status, DividendCacheStatus::Ok);
    }

    #[test]
    fn test_extract_dividend_same_date_uses_first_input_order() {
        // 同じ disclosed_date を持つ複数 summary がある場合、入力順で最初に現れた
        // valid dividend が採用される。この値が persistence.rs によって DB に書き込まれるため、
        // 後続の summary の値に変わらないことを保証する回帰テスト。
        let (value, status, _) = extract_dividend_detail(&[
            make_summary("2024-01-01", None, None, Some("30.0")),
            make_summary("2024-01-01", None, None, Some("99.0")),
        ]);
        assert_eq!(value, Some(dec!(30.0)));
        assert_eq!(status, DividendCacheStatus::Ok);
    }

    #[test]
    fn test_extract_dividend_from_upstream_response() {
        use crate::services::jquants::FinSummaryResponse;
        use serde_json::json;

        // HTTP と同じデシリアライズ経路で、欠損値と優先順位を固定する。
        for (fields, expected, status) in [
            (json!({}), dec!(0.0), DividendCacheStatus::Zero),
            (
                json!({"NxFDivAnn": null, "FDivAnn": null, "DivAnn": null}),
                dec!(0.0),
                DividendCacheStatus::Zero,
            ),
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
                dec!(-2.5),
                DividendCacheStatus::Zero,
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
            let (value, actual_status, _) = extract_dividend_detail(&upstream.data);
            assert_eq!((value, actual_status), (Some(expected), status));
        }
    }

    #[test]
    fn test_extract_dividend_skips_newer_invalid_rows() {
        let data = [
            make_summary("2025-01-01", Some("N/A"), Some(""), None),
            make_summary("2024-01-01", None, Some("42.5"), None),
            make_summary("2023-01-01", Some("100"), None, None),
            make_summary("2024-01-01", Some("99"), None, None),
        ];
        let (value, status, _) = extract_dividend_detail(&data);
        assert_eq!((value, status), (Some(dec!(42.5)), DividendCacheStatus::Ok));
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
            make_split_summary(
                "2024-01-01",
                ("null", "100", "50"),
                ("null", "null", "30", "70", "10", "20"),
            ),
            make_split_summary(
                "2023-01-01",
                ("200", "null", "null"),
                ("90", "110", "null", "null", "null", "null"),
            ),
        ];
        let (value, status, split) = extract_dividend_detail(&data);
        assert_eq!(value, Some(dec!(100)));
        assert_eq!(status, DividendCacheStatus::Ok);
        assert_eq!(split.forecast_2q, Some(dec!(30)));
        assert_eq!(split.forecast_fy, Some(dec!(70)));
        assert_eq!(split.result_2q, Some(dec!(10)));
        assert_eq!(split.next_2q, None);
    }

    #[test]
    fn test_detail_missing_split_is_undecided_when_total_only() {
        let data = [make_split_summary(
            "2024-01-01",
            ("null", "80", "null"),
            ("", "-", "N/A", "bad", "", "-"),
        )];
        let (value, status, split) = extract_dividend_detail(&data);
        assert_eq!(value, Some(dec!(80)));
        assert_eq!(status, DividendCacheStatus::Ok);
        assert_eq!(split.forecast_2q, None);
        assert_eq!(split.forecast_fy, None);
        assert_eq!(split.result_2q, None);
        assert_eq!(split.next_2q, None);
    }

    #[test]
    fn test_detail_annual_wins_when_split_sum_mismatches() {
        let data = [make_split_summary(
            "2024-01-01",
            ("null", "100", "null"),
            ("null", "null", "30", "30", "null", "null"),
        )];
        let (value, status, split) = extract_dividend_detail(&data);
        assert_eq!(value, Some(dec!(100)));
        assert_eq!(status, DividendCacheStatus::Ok);
        assert_eq!(split.forecast_2q, Some(dec!(30)));
        assert_eq!(split.forecast_fy, Some(dec!(30)));
    }

    #[test]
    fn test_detail_status_ignores_split() {
        let data = [make_split_summary(
            "2024-01-01",
            ("null", "0", "null"),
            ("null", "null", "10", "10", "null", "null"),
        )];
        let (value, status, split) = extract_dividend_detail(&data);
        assert_eq!(value, Some(dec!(0)));
        assert_eq!(status, DividendCacheStatus::Zero);
        assert_eq!(split.forecast_2q, Some(dec!(10)));

        let empty = [make_split_summary(
            "2024-01-01",
            ("", "", ""),
            ("", "", "", "", "", ""),
        )];
        let (value, status, split) = extract_dividend_detail(&empty);
        assert_eq!(value, Some(dec!(0)));
        assert_eq!(status, DividendCacheStatus::Zero);
        assert_eq!(split.forecast_2q, None);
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
        assert_eq!(preferred_round_pair(&DividendSplit::empty()), (None, None));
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
