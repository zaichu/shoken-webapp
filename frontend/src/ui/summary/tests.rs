use super::{AuxLine, DateNote, SummaryTone};
use crate::ui::amount::AmountKind;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

#[test]
fn amount_digits_counts_the_largest_rounded_magnitude() {
    assert_eq!(super::amount_digits([dec!(12.34), dec!(-999.9)]), 4);
    assert_eq!(super::amount_digits([dec!(1000000000), Decimal::ZERO]), 10);
    assert_eq!(super::amount_digits([]), 1);
}

#[test]
fn band_tone_uses_rounded_display_value() {
    assert_eq!(super::band_tone(Decimal::ZERO), SummaryTone::Neutral);
    assert_eq!(super::band_tone(dec!(1200)), SummaryTone::Gain);
    assert_eq!(super::band_tone(dec!(-1200)), SummaryTone::Loss);
    assert_eq!(super::band_tone(dec!(0.4)), SummaryTone::Neutral);
    assert_eq!(super::band_tone(dec!(-0.4)), SummaryTone::Neutral);
    assert_eq!(super::band_tone(dec!(0.5)), SummaryTone::Gain);
    assert_eq!(super::band_tone(dec!(-0.5)), SummaryTone::Loss);
    assert_eq!(super::band_tone(dec!(2.5)), SummaryTone::Gain);
    assert_eq!(super::band_tone(dec!(-2.5)), SummaryTone::Loss);
}

#[test]
fn daily_rate_uses_previous_market_as_denominator() {
    let rate = super::daily_rate(Some(dec!(110)), Some(dec!(10))).expect("率が出る");
    assert!((rate - 10.0).abs() < 1e-9);
}

#[test]
fn daily_rate_returns_none_without_base() {
    assert_eq!(super::daily_rate(None, Some(dec!(10))), None);
    assert_eq!(super::daily_rate(Some(dec!(100)), None), None);
    assert_eq!(super::daily_rate(Some(dec!(100)), Some(dec!(100))), None);
    assert_eq!(super::daily_rate(Some(dec!(90)), Some(dec!(100))), None);
}

#[test]
fn daily_rate_keeps_sign_of_daily_change() {
    let rate = super::daily_rate(Some(dec!(90)), Some(dec!(-10))).expect("率が出る");
    assert!(rate < 0.0);
}

#[test]
fn tone_kind_is_delta_only_for_signed_tones() {
    assert_eq!(super::tone_kind(SummaryTone::Gain), AmountKind::Delta);
    assert_eq!(super::tone_kind(SummaryTone::Loss), AmountKind::Delta);
    assert_eq!(super::tone_kind(SummaryTone::Neutral), AmountKind::Plain);
}

#[test]
fn of_sign_maps_sign_and_zero() {
    use std::cmp::Ordering;
    assert_eq!(SummaryTone::of_sign(Ordering::Less), SummaryTone::Loss);
    assert_eq!(SummaryTone::of_sign(Ordering::Greater), SummaryTone::Gain);
    assert_eq!(SummaryTone::of_sign(Ordering::Equal), SummaryTone::Neutral);
}

#[test]
fn aux_visible_follows_label() {
    let with_label = AuxLine {
        label: "評価損益".to_string(),
        ..AuxLine::default()
    };
    assert!(super::aux_visible(&with_label));
    assert!(!super::aux_visible(&AuxLine::default()));
}

#[test]
fn date_note_text_shows_pending_only() {
    assert_eq!(
        super::date_note_text(&DateNote { show_pending: true }),
        crate::ui::labels::PARTIAL_PENDING_UPDATE.to_string()
    );
    assert_eq!(super::date_note_text(&DateNote::default()), "");
}

#[test]
fn primary_label_note_joins_period_and_date_note() {
    assert_eq!(
        super::primary_label_note("2026/01 〜 2026/12", "基準日 2026/01/01"),
        format!(
            "2026/01 〜 2026/12{}基準日 2026/01/01",
            crate::ui::labels::TAG_SEPARATOR
        )
    );
    assert_eq!(
        super::primary_label_note("2026/01 〜 2026/12", ""),
        "2026/01 〜 2026/12"
    );
    assert_eq!(
        super::primary_label_note("", "基準日 2026/01/01"),
        "基準日 2026/01/01"
    );
    assert_eq!(super::primary_label_note("", ""), "");
}
