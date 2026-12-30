use super::*;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal_macros::dec;

#[test]
fn absent_and_blank_account_and_text_have_distinct_defaults() {
    for value in [None, Some(""), Some("  ")] {
        assert_eq!(account_or_unassigned(value), labels::ACCOUNT_UNASSIGNED);
        assert_eq!(text_or_missing(value), labels::MISSING);
    }
    assert_eq!(account_or_unassigned(Some("一般")), "一般");
}

#[test]
fn missing_current_price_is_distinct_from_a_zero_amount() {
    assert_eq!(format_current_price(dec!(-1)), labels::MISSING);
    assert_eq!(format_current_price(dec!(0)), labels::MISSING);
    assert_eq!(format_optional_price(None, 2), labels::MISSING);
    assert_eq!(
        format_optional_price(Some(dec!(0)), 2),
        format_price(dec!(0), 2)
    );
    assert_eq!(
        format_current_price(dec!(123)),
        shared::format::format_currency(dec!(123))
    );
}

#[test]
fn intl_fixed_matches_number_format_boundary_cases() {
    assert_eq!(intl_fixed(0.0, 2), 0.0);
    assert_eq!(intl_fixed(0.125, 2), 0.13);
    assert_eq!(intl_fixed(-0.125, 2), -0.13);
    assert_eq!(intl_fixed(1.005, 2), 1.01);
    assert_eq!(intl_fixed(2.675, 2), 2.68);
    assert_eq!(intl_fixed(-1.005, 2), -1.01);
    assert_eq!(intl_fixed(-2.675, 2), -2.68);
    assert_eq!(intl_fixed(0.995, 2), 1.0);
    assert_eq!(intl_fixed(1.004, 2), 1.0);
    assert_eq!(intl_fixed(201.0 / 20000.0 * 100.0, 2), 1.01);
    assert_eq!(intl_fixed(1.5, 2), 1.5);
    assert_eq!(intl_fixed(100.0, 2), 100.0);
    assert_eq!(intl_fixed(12.5, 0), 13.0);
    assert_eq!(intl_fixed(-12.5, 0), -13.0);
    assert_eq!(intl_fixed(0.75, 0), 1.0);
    assert_eq!(intl_fixed(-0.75, 0), -1.0);
    assert_eq!(intl_fixed(0.1 + 0.2, 10), 0.3);
    assert_eq!(intl_fixed(f64::from_bits(1), 2), 0.0);
    assert!(intl_fixed(-f64::from_bits(1), 2).is_sign_negative());
    let negative_zero = intl_fixed(-0.001, 2);
    assert_eq!(negative_zero, 0.0);
    assert!(negative_zero.is_sign_negative());
    assert_eq!(intl_fixed(1e30, 2), 1e30);
    assert_eq!(intl_fixed(f64::INFINITY, 2), f64::INFINITY);
    assert!(intl_fixed(f64::NAN, 2).is_nan());
}

#[test]
fn rounding_display_locked_before_unification() {
    // 0・負数・x.5・桁の多い値・小数第2位の表示を固定する
    assert_eq!(format_number_value(0.0), "0");
    assert_eq!(format_number_value(-0.0), "0");
    assert_eq!(format_number_value(-0.001), "-0");
    assert_eq!(format_number_value(-12345.678), "-12,345.68");
    assert_eq!(format_number_value(1.005), "1.01");
    assert_eq!(format_number_value(2.675), "2.68");
    assert_eq!(format_number_value(0.995), "1");
    assert_eq!(format_number_value(1.2345), "1.23");
    assert_eq!(format_fixed_percent(1.005, 2), "1.01%");
    assert_eq!(format_fixed_percent(0.0, 2), "0.00%");
    assert_eq!(format_currency(0.0), "¥0");
    assert_eq!(format_currency(-0.0), "¥0");
    assert_eq!(format_currency(-0.5), "-¥0.5");
    assert_eq!(
        format_currency(999_999_999_999_999.5),
        "¥999,999,999,999,999.5"
    );
    assert_eq!(
        format_currency(1e29),
        "¥100,000,000,000,000,000,000,000,000,000"
    );
    assert_eq!(format_number_value(f64::NAN), "—");
    assert_eq!(format_number_value(f64::INFINITY), "—");
    assert_eq!(format_fixed_percent(f64::NAN, 1), "—");
    assert_eq!(format_fixed_percent(f64::INFINITY, 1), "—");
}

#[test]
fn number_and_currency_formatters_match_intl_cases() {
    assert_eq!(format_number_value(100.0), "100");
    assert_eq!(format_number_value(-12345.0), "-12,345");
    assert_eq!(format_number_value(1.5), "1.5");
    assert_eq!(format_number_value(1.2345), "1.23");
    assert_eq!(format_number_value(-0.001), "-0");
    // 符号は丸め前の値の `num < 0` で判定するため -0 は `0` と表示する
    assert_eq!(format_number_value(-0.0), "0");
    assert_eq!(format_currency(-0.0), "¥0");
    assert_eq!(format_number_value(-12345.678), "-12,345.68");
    // Intl.NumberFormat は toFixed と異なり10進の値で半分以上を切り上げる
    assert_eq!(format_number_value(1.005), "1.01");
    assert_eq!(format_number_value(-1.005), "-1.01");
    assert_eq!(format_number_value(2.675), "2.68");
    assert_eq!(format_number_value(0.995), "1");
    assert_eq!(format_currency(850_000.0), "¥850,000");
    assert_eq!(format_currency(0.0), "¥0");
    assert_eq!(format_currency(-250_000.0), "-¥250,000");
    assert_eq!(format_currency(2600.0), "¥2,600");
    assert_eq!(format_currency(123.456), "¥123.456");
    assert_eq!(format_fixed_percent(1.005, 2), "1.01%");
    assert_eq!(format_currency(f64::NAN), "—");
    assert_eq!(
        format_currency("0.123456789012345678".parse::<f64>().unwrap()),
        "¥0.123457"
    );
    assert_eq!(format_fixed_percent(f64::NAN, 1), "—");
    assert_eq!(
        format_currency(1e29),
        "¥100,000,000,000,000,000,000,000,000,000"
    );
    assert_eq!(
        format_currency(-1e29),
        "-¥100,000,000,000,000,000,000,000,000,000"
    );
    assert_eq!(
        format_fixed_percent(1e30, 1),
        "1000000000000000019884624838656.0%"
    );
    assert_eq!(format_fixed_percent(f64::INFINITY, 1), "—");
}

#[test]
fn percentage_value_formats_with_fixed_decimals() {
    assert_eq!(format_percentage_value(2.0), "2.00%");
    assert_eq!(format_percentage_value(0.9564), "0.96%");
    assert_eq!(format_percentage_value(1.005), "1.01%");
    assert_eq!(format_percentage_value(2.675), "2.68%");
    assert_eq!(format_percentage_value(f64::INFINITY), "—");
    assert_eq!(format_percentage_value(f64::NAN), "—");
}

#[test]
fn percentage_values_keep_asset_display_precision() {
    assert_eq!(format_percentage_value(2.0), "2.00%");
    assert_eq!(format_percentage_value(1.377_001_005_210_733_8), "1.38%");
    assert_eq!(format_fixed_percent(5.300_076_869_056_115, 1), "5.3%");
    assert_eq!(format_fixed_percent(10.0, 1), "10.0%");
    assert_eq!(format_fixed_percent(8.256_880_733_944_955, 1), "8.3%");
    assert_eq!(format_fixed_percent(60.0, 1), "60.0%");
}

#[test]
fn integer_percent_rounds_to_whole_numbers() {
    assert_eq!(format_integer_percent(42.4), "42%");
    assert_eq!(format_integer_percent(42.5), "43%");
    assert_eq!(format_integer_percent(0.0), "0%");
    assert_eq!(format_integer_percent(f64::NAN), "0%");
    assert_eq!(
        format_integer_percent(f64::INFINITY),
        "9223372036854775807%"
    );
    assert_eq!(
        format_integer_percent(f64::NEG_INFINITY),
        "-9223372036854775808%"
    );
}

#[test]
fn unit_price_decimals_aligns_the_column() {
    assert_eq!(unit_price_decimals([100.0, 200.0].into_iter()), 0);
    assert_eq!(unit_price_decimals([100.0, 200.5].into_iter()), 1);
    assert_eq!(unit_price_decimals([100.125, 200.5].into_iter()), 2);
    // 列の中の上限を超える桁は2桁で揃える
    assert_eq!(unit_price_decimals([100.125, 200.567].into_iter()), 2);
    assert_eq!(unit_price_decimals([].into_iter()), 0);
}

#[test]
fn unit_price_keeps_the_column_decimals() {
    assert_eq!(format_unit_price(100.0, 0), "¥100");
    assert_eq!(format_unit_price(100.5, 1), "¥100.5");
    assert_eq!(format_unit_price(100.5, 2), "¥100.50");
    assert_eq!(format_unit_price(-100.5, 2), "-¥100.50");
    assert_eq!(format_unit_price(5997.6, 2), "¥5,997.60");
    assert_eq!(format_unit_price(187.36, 2), "¥187.36");
    assert_eq!(format_unit_price(162.0, 0), "¥162");
    assert_eq!(format_unit_price(0.0, 0), "¥0");
}

#[test]
fn price_ignores_trailing_zeros_when_aligning_decimals() {
    assert_eq!(price_decimals([dec!(2500.00), dec!(3000)].into_iter()), 0);
    assert_eq!(price_decimals([dec!(187.360), dec!(5997.6)].into_iter()), 2);
    assert_eq!(price_decimals([dec!(100.125)].into_iter()), 2);
    assert_eq!(format_price(dec!(2500.00), 0), "¥2,500");
    assert_eq!(format_price(dec!(5997.6), 2), "¥5,997.60");
    assert_eq!(format_price(dec!(-0.125), 2), "-¥0.13");
}

#[test]
fn iso_date_formats_and_rejects_invalid_values() {
    assert_eq!(format_iso_date("2023-12-25"), "2023/12/25");
    assert_eq!(format_iso_date("2023-02-29"), "—");
    assert_eq!(format_iso_date("string"), "—");
    assert_eq!(format_iso_date("2024-02-29"), "2024/02/29");
    assert_eq!(format_iso_date("2024-02-30"), "—");
    assert_eq!(format_iso_date("2024-12-31T00:00:00Z"), "—");
    // ハイフン位置だけが違う10桁文字列も日付としては受理しない
    for malformed in [
        "2024-03001",
        "2024X03-01",
        "2024-03X01",
        "202403-01-",
        "X024-03-01",
    ] {
        assert_eq!(format_iso_date(malformed), "—", "{malformed}");
    }
}

#[test]
fn compact_iso_date_writes_year_month_day() {
    assert_eq!(
        compact_iso_date("2026-11-19").as_deref(),
        Some("2026/11/19")
    );
    assert_eq!(
        compact_iso_date("2026-01-05").as_deref(),
        Some("2026/01/05")
    );
    assert_eq!(
        compact_iso_date("2025-12-31").as_deref(),
        Some("2025/12/31")
    );
    assert_eq!(
        compact_iso_date("2025-01-01").as_deref(),
        Some("2025/01/01")
    );
    assert_eq!(compact_iso_date("not-a-date"), None);
}

#[test]
fn single_price_matches_a_column_of_the_same_price() {
    for price in [dec!(1000), dec!(1000.50), dec!(1000.25), dec!(1000.125)] {
        let digits = price_decimals([price, dec!(0)].into_iter());
        assert_eq!(format_single_price(price), format_price(price, digits));
        assert_eq!(format_current_price(price), format_single_price(price));
    }
    assert_eq!(format_single_price(dec!(1000.125)), "¥1,000.13");
}

#[test]
fn jst_date_rolls_over_at_nine_am_boundary() {
    assert_eq!(jst_date("2026-10-17T15:00:00Z"), Some((2026, 10, 18)));
    assert_eq!(jst_date("2026-10-17T14:59:59Z"), Some((2026, 10, 17)));
    assert_eq!(jst_date("2026-10-31T20:00:00Z"), Some((2026, 11, 1)));
    assert_eq!(jst_date("2025-12-31T18:30:00Z"), Some((2026, 1, 1)));
    assert_eq!(jst_date("2024-02-29T15:00:00Z"), Some((2024, 3, 1)));
    assert_eq!(jst_date("2023-02-28T15:00:00Z"), Some((2023, 3, 1)));
    assert_eq!(jst_date("2024-02-28T15:00:00Z"), Some((2024, 2, 29)));
    assert_eq!(jst_date("2026-10-18"), Some((2026, 10, 18)));
    assert_eq!(jst_date("not-a-date"), None);
    assert_eq!(jst_date(""), None);
}

#[test]
fn today_jst_saturates_at_i64_upper_bound() {
    let (_, month, day) = civil_from_days(i64::MAX.div_euclid(86_400));
    assert_eq!(
        today_jst_from_timestamp(i64::MAX.to_f64().unwrap_or(f64::MAX)),
        (
            i32::MAX,
            u32::try_from(month).unwrap_or(u32::MAX),
            u32::try_from(day).unwrap_or(u32::MAX),
        )
    );
}

#[test]
fn short_date_drops_the_zero_padding() {
    assert_eq!(format_short_date("2026-10-09"), "10/9");
    assert_eq!(format_short_date("2026-10-21"), "10/21");
    assert_eq!(format_short_date("not-a-date"), "—");
}

#[test]
fn full_jst_date_zero_pads_and_rolls_over_at_midnight_jst() {
    assert_eq!(format_full_jst_date("2026-10-31T00:12:00Z"), "2026/10/31");
    // +9h で日付が繰り上がる
    assert_eq!(format_full_jst_date("2026-10-31T16:00:00Z"), "2026/11/01");
    assert_eq!(format_full_jst_date("2025-12-31T15:00:00Z"), "2026/01/01");
    assert_eq!(format_full_jst_date("not-a-date"), "—");
}

#[test]
fn format_jst_time_adds_nine_hours() {
    assert_eq!(format_jst_time("2026-10-25T12:39:00+00:00"), "21:39");
    // 日付を跨ぐ時刻は 24 時間で戻る(日付側は jst_date が繰り上げる)
    assert_eq!(format_jst_time("2026-10-25T20:05:00Z"), "05:05");
    assert_eq!(format_jst_time("not-a-timestamp"), "—");
}

#[test]
fn calendar_days_between_counts_calendar_days() {
    // 同じ日は 0
    assert_eq!(calendar_days_between((2026, 10, 20), (2026, 10, 20)), 0);
    // 1日後・2日後
    assert_eq!(calendar_days_between((2026, 10, 20), (2026, 10, 21)), 1);
    assert_eq!(calendar_days_between((2026, 10, 20), (2026, 10, 22)), 2);
    // 月をまたぐ
    assert_eq!(calendar_days_between((2026, 10, 31), (2026, 11, 1)), 1);
    assert_eq!(calendar_days_between((2026, 1, 31), (2026, 2, 1)), 1);
    // 2月の日数は年で変わる(うるう年)
    assert_eq!(calendar_days_between((2024, 2, 28), (2024, 3, 1)), 2);
    assert_eq!(calendar_days_between((2026, 2, 28), (2026, 3, 1)), 1);
    // 過去の日付なら負
    assert_eq!(calendar_days_between((2026, 10, 22), (2026, 10, 20)), -2);
}

#[test]
fn compact_iso_date_picks_nothing_but_formats() {
    // 最新選択は呼び出し側が担い、ここでは書式だけ決める
    assert_eq!(
        compact_iso_date("2026-10-19").as_deref(),
        Some("2026/10/19")
    );
    assert_eq!(
        compact_iso_date("2025-10-19").as_deref(),
        Some("2025/10/19")
    );
    assert_eq!(compact_iso_date("garbage"), None);
}

proptest::proptest! {
    #[test]
    fn prop_group_thousands_positions(digits in "[0-9]{1,15}") {
        let grouped = group_thousands(&digits);
        proptest::prop_assert_eq!(grouped.replace(',', ""), digits);
        for (position, character) in grouped.chars().enumerate() {
            if character == ',' {
                proptest::prop_assert_eq!((grouped.len() - position) % 4, 0);
            }
        }
    }

    #[test]
    #[expect(clippy::float_cmp, reason = "the property requires exact equality")]
    fn prop_intl_fixed_symmetric_and_quantized(
        mantissa in -9_999_999_999_999i64..9_999_999_999_999i64,
        divisor in 1u32..=6u32,
        decimals in 0u32..=5u32,
    ) {
        let value = mantissa.to_f64().unwrap() / 10f64.powi(divisor.cast_signed());
        let result = intl_fixed(value, decimals);
        proptest::prop_assert_eq!(intl_fixed(-value, decimals), -result);
        let unit = 10f64.powi(-decimals.cast_signed());
        proptest::prop_assert!((result - value).abs() <= 0.6 * unit);
    }

    #[test]
    fn prop_iso_date_matches_naive_model(
        year in 0i32..10000i32,
        month in 0u32..=13u32,
        day in 0u32..=32u32,
    ) {
        let input = format!("{year:04}-{month:02}-{day:02}");
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let max_day = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => 0,
        };
        let expected = (1..=max_day).contains(&day) && (1..=12).contains(&month);
        if expected {
            proptest::prop_assert_eq!(format_iso_date(&input), input.replace('-', "/"));
        } else {
            proptest::prop_assert_eq!(format_iso_date(&input), "—");
        }
    }
}

#[test]
fn currency_drops_float_noise_and_keeps_real_fractions() {
    assert_eq!(super::format_currency(20.1 * 11_000.0), "¥221,100");
    assert_eq!(super::format_currency(32.2 * 11_000.0), "¥354,200");
    assert_eq!(super::format_currency(0.1 + 0.2), "¥0.3");
    assert_eq!(super::format_currency(-1234.56), "-¥1,234.56");
    assert_eq!(
        super::format_currency(123_456_789_012.25),
        "¥123,456,789,012.25"
    );
    assert_eq!(super::f64_to_decimal(f64::NAN), None);
}

#[test]
fn percent_is_rounded_only_once() {
    assert_eq!(
        super::format_percentage_value(409.0 / 10_447.0 * 100.0),
        "3.91%"
    );
}

#[test]
fn forecast_rounds_rows_and_totals_from_the_original_amount() {
    use crate::settings::{self, AmountUnit};
    use leptos::prelude::{GetUntracked, Set};

    let unit = settings::amount_unit_signal();
    let previous = unit.get_untracked();
    unit.set(AmountUnit::Yen);
    for (amount, expected) in [
        (0.0, "¥0"),
        (100.5, "¥101"),
        (987.6, "¥988"),
        (52_160.485, "¥52,160"),
        (136_556.175, "¥136,556"),
    ] {
        assert_eq!(format_whole_yen(amount), expected);
        assert_eq!(format_rounded_total(f64_to_decimal(amount)), expected);
    }
    unit.set(AmountUnit::Sen);
    assert_eq!(format_rounded_total(Some(dec!(1249.999))), "1.2千円");
    assert_eq!(format_whole_yen(1249.999), "¥1,250");
    unit.set(previous);
}
