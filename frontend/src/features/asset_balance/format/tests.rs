use super::*;
use crate::settings;
use crate::settings::AmountUnit;
use leptos::prelude::Set;
use rust_decimal_macros::dec;

#[test]
fn valuation_amount_formats_currency_and_rounding() {
    assert_eq!(format_valuation_amount(Some(dec!(60000))), "¥60,000");
    assert_eq!(format_valuation_amount(Some(dec!(-10000))), "-¥10,000");
    assert_eq!(format_valuation_amount(Some(dec!(0))), "¥0");
    assert_eq!(
        format_valuation_amount(Some(dec!(3_632_999.999_999_999_5))),
        "¥3,633,000"
    );
    assert_eq!(format_valuation_amount(None), "—");
}

#[test]
fn valuation_amount_formats_each_display_unit() {
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let unit = settings::amount_unit_signal();
        unit.set(AmountUnit::Yen);
        assert_eq!(format_valuation_amount(Some(dec!(60000))), "¥60,000");
        unit.set(AmountUnit::Sen);
        assert_eq!(format_valuation_amount(Some(dec!(60000))), "60千円");
        unit.set(AmountUnit::Man);
        assert_eq!(format_valuation_amount(Some(dec!(60000))), "6万円");
        assert_eq!(format_signed_valuation_amount(Some(dec!(60000))), "+6万円");
        for amount in [dec!(-499), dec!(499)] {
            assert_eq!(format_signed_valuation_amount(Some(amount)), "0万円");
        }
        unit.set(AmountUnit::Yen);
        assert_eq!(format_valuation_amount(Some(dec!(-0.4))), "¥0");
        assert_eq!(format_valuation_amount(Some(dec!(-0.5))), "-¥1");
    });
}

#[test]
fn valuation_totals_round_once_in_the_selected_unit() {
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let unit = settings::amount_unit_signal();
        unit.set(AmountUnit::Sen);
        assert_eq!(
            format_signed_valuation_amount(Some(dec!(91849.75))),
            "+91.8千円"
        );
        assert_eq!(format_valuation_amount(Some(dec!(1249.75))), "1.2千円");
        unit.set(AmountUnit::Man);
        assert_eq!(format_valuation_amount(Some(dec!(12499.75))), "1.2万円");
        unit.set(AmountUnit::Yen);
        assert_eq!(format_valuation_amount(Some(dec!(1249.75))), "¥1,250");
    });
}

#[test]
fn row_amount_stays_in_yen_and_formats_signed_values() {
    assert_eq!(format_row_valuation_amount(Some(dec!(60000))), "¥60,000");
    assert_eq!(format_row_valuation_amount(Some(dec!(400))), "¥400");
    assert_eq!(format_row_valuation_amount(Some(dec!(-400))), "-¥400");
    assert_eq!(format_row_valuation_amount(None), "—");
    assert_eq!(format_signed_row_valuation_amount(Some(dec!(400))), "+¥400");
    assert_eq!(
        format_signed_row_valuation_amount(Some(dec!(-400))),
        "-¥400"
    );
    assert_eq!(format_signed_row_valuation_amount(Some(dec!(23))), "+¥23");
    assert_eq!(format_signed_row_valuation_amount(Some(dec!(-12))), "-¥12");
    assert_eq!(format_signed_row_valuation_amount(Some(dec!(0))), "¥0");
    assert_eq!(format_signed_row_valuation_amount(None), "—");
}

#[test]
fn row_amounts_round_fractions_and_ignore_trailing_zeros() {
    assert_eq!(format_row_valuation_amount(Some(dec!(2500.00))), "¥2,500");
    assert_eq!(format_valuation_amount(Some(dec!(2500.00))), "¥2,500");
    assert_eq!(
        format_signed_row_valuation_amount(Some(dec!(2500.00))),
        "+¥2,500"
    );
    assert_eq!(format_signed_row_valuation_amount(Some(dec!(0.00))), "¥0");
    assert_eq!(format_signed_row_valuation_amount(Some(dec!(0.4))), "¥0");
    assert_eq!(format_signed_row_valuation_amount(Some(dec!(-0.4))), "¥0");
    assert_eq!(format_signed_row_valuation_amount(Some(dec!(0.5))), "+¥1");
    assert_eq!(format_signed_row_valuation_amount(Some(dec!(-0.5))), "-¥1");
}

#[test]
fn valuation_rate_formats_fixed_decimals_and_missing_values() {
    assert_eq!(format_valuation_rate(Some(10.0), 1), "10.0%");
    assert_eq!(format_valuation_rate(Some(-10.0), 1), "-10.0%");
    assert_eq!(format_valuation_rate(Some(0.0), 1), "0.0%");
    assert_eq!(format_valuation_rate(None, 1), "—");
    assert_eq!(format_valuation_rate(Some(f64::NAN), 1), "—");
}

#[test]
fn signed_rate_keeps_sign_for_edge_values() {
    assert_eq!(format_signed_valuation_rate(Some(5.5), 1), "+5.5%");
    assert_eq!(format_signed_valuation_rate(Some(121.5), 1), "+121.5%");
    assert_eq!(format_signed_valuation_rate(Some(-100.0), 1), "-100.0%");
    assert_eq!(format_signed_valuation_rate(Some(-5.5), 1), "-5.5%");
    for rate in [0.0, -0.049, 0.049] {
        assert_eq!(format_signed_valuation_rate(Some(rate), 1), "0.0%");
    }
    assert_eq!(format_signed_valuation_rate(Some(0.05), 1), "+0.1%");
    assert_eq!(format_signed_valuation_rate(Some(-0.05), 1), "-0.1%");
    assert_eq!(format_signed_valuation_rate(None, 1), "—");
}

#[test]
fn rate_width_ch_matches_tabular_advances() {
    assert!((valuation_rate_width_ch(Some(121.5)) - 6.94).abs() < 1e-9);
    assert!((valuation_rate_width_ch(Some(-100.0)) - 6.94).abs() < 1e-9);
    assert!((valuation_rate_width_ch(Some(3.2)) - 4.94).abs() < 1e-9);
    assert!((valuation_rate_width_ch(Some(10_000.0)) - 8.94).abs() < 1e-9);
    assert!((valuation_rate_width_ch(Some(1_000_000.0)) - 10.94).abs() < 1e-9);
    assert!((valuation_rate_width_ch(None) - 1.0).abs() < 1e-9);
}

#[test]
fn max_rate_width_takes_the_widest_row() {
    assert_eq!(
        longest_valuation_rate_text([Some(3.2), Some(10_000.0), None].into_iter()),
        "+10000.0%"
    );
    assert_eq!(
        longest_valuation_rate_text([None, Some(3.2)].into_iter()),
        "+3.2%"
    );
    assert_eq!(longest_valuation_rate_text([None].into_iter()), "—");
    assert_eq!(longest_valuation_rate_text([].into_iter()), "");
}

#[test]
fn signed_row_amount_formats_edge_values() {
    assert_eq!(
        format_signed_row_valuation_amount(Some(dec!(12_712_511))),
        "+¥12,712,511"
    );
    assert_eq!(
        format_signed_row_valuation_amount(Some(dec!(-1_271_251))),
        "-¥1,271,251"
    );
    assert_eq!(format_signed_row_valuation_amount(Some(dec!(0))), "¥0");
    assert_eq!(format_signed_row_valuation_amount(None), "—");
}

#[test]
fn rate_tone_compares_without_rounding_and_keeps_missing_neutral() {
    assert_eq!(rate_tone(Some(0.3)), SummaryTone::Gain);
    assert_eq!(rate_tone(Some(-0.4)), SummaryTone::Loss);
    assert_eq!(rate_tone(Some(0.0)), SummaryTone::Neutral);
    assert_eq!(rate_tone(Some(-0.0)), SummaryTone::Neutral);
    assert_eq!(rate_tone(Some(f64::NAN)), SummaryTone::Neutral);
    assert_eq!(rate_tone(None), SummaryTone::Neutral);
}
