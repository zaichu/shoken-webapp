use rust_decimal::{Decimal, RoundingStrategy};

use crate::login_display;

/// 整数部の桁区切り。呼び出し側の数値型（Decimal/f64 の表示文字列）によらず使う単一実装
#[must_use]
pub fn group_integer_digits(digits: &str) -> String {
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, byte) in digits.bytes().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(byte as char);
    }
    grouped
}

#[must_use]
pub fn format_number(value: Decimal, maximum_fraction_digits: u32) -> String {
    format_number_with_options(value, 0, maximum_fraction_digits, true)
}

#[must_use]
pub fn format_number_with_options(
    value: Decimal,
    minimum_fraction_digits: u32,
    maximum_fraction_digits: u32,
    use_grouping: bool,
) -> String {
    let rounded = value.round_dp_with_strategy(
        maximum_fraction_digits,
        RoundingStrategy::MidpointAwayFromZero,
    );
    let raw = rounded.normalize().to_string();
    let (sign, unsigned) = raw
        .strip_prefix('-')
        .map_or(("", raw.as_str()), |v| ("-", v));
    let (integer, fraction) = unsigned
        .split_once('.')
        .map_or((unsigned, None), |(i, f)| (i, Some(f)));
    let grouped = if use_grouping {
        group_integer_digits(integer)
    } else {
        integer.to_string()
    };
    let fraction = format!(
        "{:0<width$}",
        fraction.unwrap_or_default(),
        width = minimum_fraction_digits as usize
    );
    if fraction.is_empty() {
        format!("{sign}{grouped}")
    } else {
        format!("{sign}{grouped}.{fraction}")
    }
}

#[must_use]
pub fn format_currency(value: Decimal) -> String {
    format_currency_with_options(value, "¥", 0, 15)
}

#[must_use]
pub fn format_currency_with_options(
    value: Decimal,
    currency: &str,
    minimum_fraction_digits: u32,
    maximum_fraction_digits: u32,
) -> String {
    let formatted = format_number_with_options(
        value.abs(),
        minimum_fraction_digits,
        maximum_fraction_digits,
        true,
    );
    if value.is_sign_negative() {
        format!("-{currency}{formatted}")
    } else {
        format!("{currency}{formatted}")
    }
}

/// 明細の行の金額。小数を持つ値は小数第2位まで0埋めして同じ列で桁をそろえる。
#[must_use]
pub fn format_row_amount(value: Decimal) -> String {
    if value.fract().is_zero() {
        format_currency(value)
    } else {
        format_currency_with_options(value, "¥", 2, 15)
    }
}

#[must_use]
pub fn format_percentage_value(value: Decimal, decimals: u32) -> String {
    format!(
        "{}%",
        format_number_with_options(value, decimals, decimals, false)
    )
}

#[must_use]
pub fn is_valid_iso_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    if !bytes
        .iter()
        .enumerate()
        .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
    {
        return false;
    }
    let year: i32 = value[..4].parse().unwrap_or(0);
    let month: u32 = value[5..7].parse().unwrap_or(0);
    let day: u32 = value[8..].parse().unwrap_or(0);
    if !(1..=12).contains(&month) {
        return false;
    }
    (1..=login_display::days_in_month(year, month)).contains(&day)
}

#[must_use]
pub fn date_parts(date: &str) -> Option<(i32, u32, u32)> {
    if !date.is_ascii()
        || date.len() < 10
        || date.as_bytes()[4] != b'-'
        || date.as_bytes()[7] != b'-'
    {
        return None;
    }
    let year: i32 = date[..4].parse().ok()?;
    let month: u32 = date[5..7].parse().ok()?;
    let day: u32 = date[8..10].parse().ok()?;
    if !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    Some((year, month, day))
}

#[must_use]
pub fn jst_date(iso: &str) -> Option<(i32, u32, u32)> {
    let (year, month, day) = date_parts(iso)?;
    let hour: u32 = if iso.len() >= 13 && (iso.as_bytes()[10] == b'T' || iso.as_bytes()[10] == b' ')
    {
        iso[11..13].parse().ok()?
    } else {
        0
    };
    let (year, month, day, _, _) = login_display::shift_utc_to_jst(year, month, day, hour, 0);
    Some((year, month, day))
}

#[must_use]
pub fn format_iso_date(value: &str) -> String {
    if is_valid_iso_date(value) {
        format!("{}/{}/{}", &value[..4], &value[5..7], &value[8..])
    } else {
        "—".to_string()
    }
}

#[must_use]
pub fn compact_iso_date(iso: &str) -> Option<String> {
    let (year, month, day) = date_parts(iso)?;
    Some(format!("{year:04}/{month:02}/{day:02}"))
}

#[must_use]
pub fn format_price_date(as_of: &str) -> String {
    match as_of.split_once('-') {
        Some((year, month_day)) if year.len() == 4 && !month_day.is_empty() => {
            let (month, day) = match month_day.split_once('-') {
                Some((month, day)) => (month, day),
                None => (month_day, ""),
            };
            if day.is_empty() {
                month_day.replace('-', "/")
            } else {
                format!(
                    "{}/{}",
                    month.trim_start_matches('0'),
                    day.trim_start_matches('0')
                )
            }
        }
        _ => as_of.to_string(),
    }
}

#[must_use]
pub fn compact_date_range(start: &str, end: &str) -> String {
    let full = |(year, month, day)| format!("{year}/{month}/{day}");
    let short =
        |(year, month, day): (i32, u32, u32)| format!("{:02}/{month:02}/{day:02}", year % 100);
    let (from, to) = match (date_parts(start), date_parts(end)) {
        (Some(from), Some((year, month, day))) if from.0 == year => {
            (full(from), format!("{month}/{day}"))
        }
        (Some(from), Some(to)) => (short(from), short(to)),
        (from, to) => (from.map_or_default(full), to.map_or_default(full)),
    };
    format!("{from}〜{to}")
}

#[must_use]
pub fn format_short_date(date: &str) -> String {
    match jst_date(date) {
        Some((_, month, day)) => format!("{month}/{day}"),
        None => "—".to_string(),
    }
}

#[must_use]
pub fn format_full_jst_date(iso: &str) -> String {
    jst_date(iso).map_or_else(
        || "—".to_string(),
        |(year, month, day)| format!("{year:04}/{month:02}/{day:02}"),
    )
}

#[must_use]
pub fn format_jst_time(iso: &str) -> String {
    let bytes = iso.as_bytes();
    if bytes.len() < 16 || bytes[13] != b':' {
        return "—".to_string();
    }
    let (Ok(hour), Ok(minute)) = (iso[11..13].parse::<u32>(), iso[14..16].parse::<u32>()) else {
        return "—".to_string();
    };
    format!(
        "{:02}:{:02}",
        (hour + login_display::JST_OFFSET_HOURS) % login_display::HOURS_PER_DAY,
        minute
    )
}

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod tests {
    use super::*;
    use proptest::strategy::Strategy;
    use rust_decimal_macros::dec;

    #[test]
    fn number_formatter_supports_fraction_and_grouping_options() {
        assert_eq!(format_number(dec!(12345), 2), "12,345");
        assert_eq!(format_number(dec!(-12345), 2), "-12,345");
        assert_eq!(format_number(dec!(123.456), 2), "123.46");
        assert_eq!(format_number(dec!(1234.567), 1), "1,234.6");
        assert_eq!(format_number(dec!(0), 0), "0");
        assert_eq!(format_number_with_options(dec!(123), 2, 2, true), "123.00");
        assert_eq!(
            format_number_with_options(dec!(12345), 0, 2, false),
            "12345"
        );
        assert_eq!(
            format_number_with_options(dec!(12345.6), 0, 0, true),
            "12,346"
        );
    }

    #[test]
    fn currency_formatter_places_sign_after_symbol() {
        assert_eq!(format_currency(dec!(12345)), "¥12,345");
        assert_eq!(format_currency(dec!(-12345)), "-¥12,345");
        assert_eq!(format_currency(dec!(0)), "¥0");
        assert_eq!(
            format_currency_with_options(dec!(12345), "$", 0, 15),
            "$12,345"
        );
        assert_eq!(
            format_currency_with_options(dec!(123.456), "¥", 0, 2),
            "¥123.46"
        );
        assert_eq!(
            format_currency_with_options(dec!(-1.5), "¥", 0, 15),
            "-¥1.5"
        );
    }

    #[test]
    fn row_amount_pads_fractional_values_to_two_digits() {
        assert_eq!(format_row_amount(dec!(12345)), "¥12,345");
        assert_eq!(format_row_amount(dec!(0)), "¥0");
        assert_eq!(format_row_amount(dec!(1213.1)), "¥1,213.10");
        assert_eq!(format_row_amount(dec!(1213.11)), "¥1,213.11");
        assert_eq!(format_row_amount(dec!(-246.4)), "-¥246.40");
        assert_eq!(format_row_amount(dec!(-246.44)), "-¥246.44");
    }

    #[test]
    fn percentage_formatter_pads_to_fixed_decimals() {
        assert_eq!(format_percentage_value(dec!(25.5), 2), "25.50%");
        assert_eq!(format_percentage_value(dec!(-33.333), 1), "-33.3%");
        assert_eq!(format_percentage_value(dec!(1234.5), 1), "1234.5%");
        assert_eq!(format_percentage_value(dec!(0), 2), "0.00%");
    }

    #[test]
    fn iso_date_accepts_only_calendar_dates() {
        assert!(is_valid_iso_date("2023-12-25"));
        assert!(is_valid_iso_date("2024-02-29"));
        assert!(is_valid_iso_date("2026-11-19"));
        assert!(!is_valid_iso_date("2023-02-29"));
        assert!(!is_valid_iso_date("2024-02-30"));
        assert!(!is_valid_iso_date("2024-12-31T00:00:00Z"));
        assert!(!is_valid_iso_date("2026-13-01"));
        assert!(!is_valid_iso_date("2023/12/25"));
        assert!(!is_valid_iso_date("2023/12-25"));
        assert!(!is_valid_iso_date("2023-12/25"));
        assert!(!is_valid_iso_date("not-a-date"));
        assert_eq!(format_iso_date("2023-12-25"), "2023/12/25");
        assert_eq!(format_iso_date("2024-02-29"), "2024/02/29");
        assert_eq!(format_iso_date("2023-02-29"), "—");
        assert_eq!(
            compact_iso_date("2026-11-19").as_deref(),
            Some("2026/11/19")
        );
        assert_eq!(
            compact_iso_date("2025-12-31").as_deref(),
            Some("2025/12/31")
        );
        assert_eq!(compact_iso_date("not-a-date"), None);
    }

    #[test]
    fn date_range_distinguishes_repeated_and_different_years() {
        assert_eq!(
            compact_date_range("2026-01-01", "2026-12-15"),
            "2026/1/1〜12/15"
        );
        assert_eq!(
            compact_date_range("2025-12-01", "2026-01-02"),
            "25/12/01〜26/01/02"
        );
        assert_eq!(compact_date_range("", "2026-12-15"), "〜2026/12/15");
        assert_eq!(compact_date_range("2026-01-01", ""), "2026/1/1〜");
    }

    #[test]
    fn price_date_drops_zero_padding() {
        assert_eq!(format_price_date("2026-10-21"), "10/21");
        assert_eq!(format_price_date("2026-01-05"), "1/5");
        assert_eq!(format_price_date("2026/10/21"), "2026/10/21");
        assert_eq!(format_price_date("24-10-10"), "24-10-10");
        assert_eq!(format_price_date("-10-10"), "-10-10");
        assert_eq!(format_price_date("2025-"), "2025-");
        assert_eq!(format_price_date("不明"), "不明");
    }

    #[test]
    fn date_parts_rejects_non_calendar_shapes() {
        assert_eq!(date_parts("2026-10-18"), Some((2026, 10, 18)));
        assert_eq!(date_parts("2026-10-18あ"), None);
        assert_eq!(date_parts("2026-10-"), None);
        assert_eq!(date_parts("2024/03/01"), None);
        assert_eq!(date_parts("2024/12-25"), None);
        assert_eq!(date_parts("2024-03-00"), None);
        assert_eq!(date_parts("2024-13-05"), None);
        assert_eq!(date_parts("not-a-date"), None);
    }

    #[test]
    fn jst_helpers_roll_over_at_midnight() {
        assert_eq!(jst_date("2026-10-17T15:00:00Z"), Some((2026, 10, 18)));
        assert_eq!(jst_date("2026-10-17T14:59:59Z"), Some((2026, 10, 17)));
        assert_eq!(jst_date("2026-10-31T20:00:00Z"), Some((2026, 11, 1)));
        assert_eq!(jst_date("2025-12-31T18:30:00Z"), Some((2026, 1, 1)));
        assert_eq!(jst_date("2024-02-28T15:00:00Z"), Some((2024, 2, 29)));
        assert_eq!(jst_date("2024-02-29T15:00:00Z"), Some((2024, 3, 1)));
        assert_eq!(jst_date("2026-10-18 15:00:00"), Some((2026, 10, 19)));
        assert_eq!(jst_date("2026-10-18"), Some((2026, 10, 18)));
        assert_eq!(jst_date("not-a-date"), None);
        assert_eq!(format_full_jst_date("2026-10-31T16:00:00Z"), "2026/11/01");
        assert_eq!(format_full_jst_date("2025-12-31T15:00:00Z"), "2026/01/01");
        assert_eq!(format_full_jst_date("not-a-date"), "—");
        assert_eq!(format_jst_time("2026-10-25T12:39"), "21:39");
        assert_eq!(format_jst_time("2026-10-25T20:05:00Z"), "05:05");
        assert_eq!(format_jst_time("2026-10-25T12-39"), "—");
        assert_eq!(format_jst_time("not-a-timestamp"), "—");
        assert_eq!(format_short_date("2026-10-09"), "10/9");
        assert_eq!(format_short_date("not-a-date"), "—");
    }

    fn arb_decimal() -> impl proptest::strategy::Strategy<Value = Decimal> {
        (-9_999_999_999_999i64..9_999_999_999_999i64).prop_map(|mantissa| Decimal::new(mantissa, 3))
    }

    proptest::proptest! {
        #[test]
        fn prop_format_number_with_options_invariants(
            mantissa in -9_999_999_999_999i64..9_999_999_999_999i64,
            scale in 0u32..=4u32,
            min_max in (0u32..=6u32, 0u32..=6u32),
            use_grouping in proptest::bool::ANY,
        ) {
            let value = Decimal::new(mantissa, scale);
            let min = min_max.0.min(min_max.1);
            let max = min_max.0.max(min_max.1);
            let output = format_number_with_options(value, min, max, use_grouping);

            let unsigned = output.trim_prefix('-');
            let (integer, fraction) = unsigned
                .split_once('.')
                .map_or((unsigned, ""), |(i, f)| (i, f));
            proptest::prop_assert!(fraction.len() <= max as usize);
            proptest::prop_assert!(fraction.len() >= min as usize);

            let digits: String = integer.chars().filter(|c| *c != ',').collect();
            let comma_positions: Vec<usize> = integer
                .chars()
                .enumerate()
                .filter(|(_, c)| *c == ',')
                .map(|(i, _)| i)
                .collect();
            for pos in comma_positions {
                proptest::prop_assert_eq!((integer.len() - pos) % 4, 0, "output={}", output);
            }

            let reparsed: Decimal = format!(
                "{}{}{}{}",
                if output.starts_with('-') { "-" } else { "" },
                digits,
                if fraction.is_empty() { "" } else { "." },
                fraction
            )
            .parse()
            .unwrap();
            proptest::prop_assert_eq!(
                reparsed,
                value.round_dp_with_strategy(max, RoundingStrategy::MidpointAwayFromZero),
                "output={}",
                output
            );
        }

        #[test]
        fn prop_format_currency_sign_convention(value in arb_decimal()) {
            let output = format_currency(value);
            if value.is_sign_negative() {
                proptest::prop_assert!(output.starts_with("-¥"), "output={output}");
                proptest::prop_assert!(!output.contains("--"));
            } else {
                proptest::prop_assert!(output.starts_with('¥'), "output={output}");
                proptest::prop_assert!(!output.contains('-'));
            }
        }
    }
}
