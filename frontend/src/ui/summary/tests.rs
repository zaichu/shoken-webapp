use super::{AuxLine, DateNote, SummaryBreakdownEntry, SummaryTone};
use crate::ui::amount::AmountKind;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

#[test]
fn band_signs_uses_rounded_display_value() {
    assert_eq!(super::band_signs(Decimal::ZERO), (false, false));
    assert_eq!(super::band_signs(dec!(1200)), (false, true));
    assert_eq!(super::band_signs(dec!(-1200)), (true, false));
    assert_eq!(super::band_signs(dec!(0.4)), (false, false));
    assert_eq!(super::band_signs(dec!(-0.4)), (false, false));
    assert_eq!(super::band_signs(dec!(0.5)), (false, true));
    assert_eq!(super::band_signs(dec!(-0.5)), (true, false));
    assert_eq!(super::band_signs(dec!(2.5)), (false, true));
    assert_eq!(super::band_signs(dec!(-2.5)), (true, false));
}

#[test]
fn band_valuation_signs_matches_rounded_display_value() {
    assert_eq!(super::band_valuation_signs(None), (false, false));
    assert_eq!(super::band_valuation_signs(Some(f64::NAN)), (false, false));
    assert_eq!(super::band_valuation_signs(Some(0.0)), (false, false));
    assert_eq!(super::band_valuation_signs(Some(-0.0)), (false, false));
    assert_eq!(super::band_valuation_signs(Some(60000.0)), (false, true));
    assert_eq!(super::band_valuation_signs(Some(-100.0)), (true, false));
    assert_eq!(super::band_valuation_signs(Some(0.4)), (false, false));
    assert_eq!(super::band_valuation_signs(Some(-0.4)), (false, false));
    assert_eq!(super::band_valuation_signs(Some(1e29)), (false, true));
    assert_eq!(super::band_valuation_signs(Some(-1e29)), (true, false));
    assert_eq!(
        super::band_valuation_signs(Some(f64::INFINITY)),
        (false, true)
    );
}

#[test]
fn band_valuation_signs_treats_rounding_residue_as_neutral() {
    let residue = 0.1 + 0.2 - 0.3;
    assert_eq!(super::band_valuation_signs(Some(residue)), (false, false));
    assert_eq!(super::band_valuation_signs(Some(1e-29)), (false, false));
    assert_eq!(super::band_valuation_signs(Some(-1e-29)), (false, false));
}

#[test]
fn daily_rate_uses_previous_market_as_denominator() {
    let rate = super::daily_rate(Some(110.0), Some(10.0)).expect("率が出る");
    assert!((rate - 10.0).abs() < 1e-9);
}

#[test]
fn daily_rate_returns_none_without_base() {
    assert_eq!(super::daily_rate(None, Some(10.0)), None);
    assert_eq!(super::daily_rate(Some(100.0), None), None);
    assert_eq!(super::daily_rate(Some(100.0), Some(100.0)), None);
    assert_eq!(super::daily_rate(Some(90.0), Some(100.0)), None);
}

#[test]
fn daily_rate_keeps_sign_of_daily_change() {
    let rate = super::daily_rate(Some(90.0), Some(-10.0)).expect("率が出る");
    assert!(rate < 0.0);
}

#[test]
fn gain_maps_to_delta_positive() {
    let (kind, negative, positive) = super::tone_amount(SummaryTone::Gain);
    assert_eq!(kind, AmountKind::Delta);
    assert!(!negative);
    assert!(positive);
}

#[test]
fn loss_maps_to_delta_negative() {
    let (kind, negative, positive) = super::tone_amount(SummaryTone::Loss);
    assert_eq!(kind, AmountKind::Delta);
    assert!(negative);
    assert!(!positive);
}

#[test]
fn neutral_maps_to_plain_without_sign() {
    let (kind, negative, positive) = super::tone_amount(SummaryTone::Neutral);
    assert_eq!(kind, AmountKind::Plain);
    assert!(!negative);
    assert!(!positive);
}

#[test]
fn tone_of_maps_sign_and_zero() {
    assert_eq!(super::tone_of(true, false), SummaryTone::Loss);
    assert_eq!(super::tone_of(false, true), SummaryTone::Gain);
    assert_eq!(super::tone_of(false, false), SummaryTone::Neutral);
}

#[test]
fn build_metric_rows_maps_daily_and_tails_to_pc_and_mobile() {
    let (pc, mobile) = super::build_metric_rows(
        super::MetricRow {
            label: "前日比".to_string(),
            value: "+¥1,000".to_string(),
            negative: false,
            positive: true,
            pc_note: "(+1.5%)".to_string(),
            mobile_rate: "(+1.5%)".to_string(),
            rate_negative: false,
            rate_positive: true,
        },
        vec![
            super::MetricRow {
                label: "年間予想配当金".to_string(),
                value: "¥2,000".to_string(),
                negative: false,
                positive: false,
                pc_note: String::new(),
                mobile_rate: String::new(),
                rate_negative: false,
                rate_positive: false,
            },
            super::MetricRow {
                label: "取得総額".to_string(),
                value: "¥100,000".to_string(),
                negative: false,
                positive: false,
                pc_note: String::new(),
                mobile_rate: String::new(),
                rate_negative: false,
                rate_positive: false,
            },
        ],
    );

    assert_eq!(
        pc,
        vec![
            super::SummarySubItem {
                label: "前日比".to_string(),
                value: "+¥1,000".to_string(),
                note: "(+1.5%)".to_string(),
                tone: SummaryTone::Gain,
                note_negative: false,
                note_positive: true,
                extra_class: String::new(),
            },
            super::SummarySubItem {
                label: "年間予想配当金".to_string(),
                value: "¥2,000".to_string(),
                note: String::new(),
                tone: SummaryTone::Neutral,
                note_negative: false,
                note_positive: false,
                extra_class: String::new(),
            },
            super::SummarySubItem {
                label: "取得総額".to_string(),
                value: "¥100,000".to_string(),
                note: String::new(),
                tone: SummaryTone::Neutral,
                note_negative: false,
                note_positive: false,
                extra_class: String::new(),
            },
        ]
    );
    assert_eq!(
        mobile,
        vec![
            super::SummaryBreakdownEntry {
                label: "前日比".to_string(),
                value: "+¥1,000".to_string(),
                negative: false,
                positive: true,
                rate: "(+1.5%)".to_string(),
                rate_negative: false,
                rate_positive: true,
            },
            super::SummaryBreakdownEntry {
                label: "年間予想配当金".to_string(),
                value: "¥2,000".to_string(),
                negative: false,
                positive: false,
                rate: String::new(),
                rate_negative: false,
                rate_positive: false,
            },
            super::SummaryBreakdownEntry {
                label: "取得総額".to_string(),
                value: "¥100,000".to_string(),
                negative: false,
                positive: false,
                rate: String::new(),
                rate_negative: false,
                rate_positive: false,
            },
        ]
    );
}

#[test]
fn build_metric_rows_keeps_mobile_rate_separate_from_pc_note() {
    let (pc, mobile) = super::build_metric_rows(
        super::MetricRow {
            label: "前日比".to_string(),
            value: "—".to_string(),
            negative: false,
            positive: false,
            pc_note: String::new(),
            mobile_rate: String::new(),
            rate_negative: false,
            rate_positive: false,
        },
        vec![super::MetricRow {
            label: "年間予想配当金".to_string(),
            value: "—".to_string(),
            negative: false,
            positive: false,
            pc_note: String::new(),
            mobile_rate: "見積りの更新待ちがあります".to_string(),
            rate_negative: false,
            rate_positive: false,
        }],
    );

    assert_eq!(pc[1].note, "");
    assert_eq!(mobile[1].rate, "見積りの更新待ちがあります");
}

#[test]
fn breakdown_keeps_item_order() {
    let entries = [
        SummaryBreakdownEntry {
            label: "前日比(合計)".to_string(),
            value: "+¥100".to_string(),
            negative: false,
            positive: true,
            rate: "+1.0%".to_string(),
            rate_negative: false,
            rate_positive: true,
        },
        SummaryBreakdownEntry {
            label: "年間予想配当(税引前)".to_string(),
            value: "¥500".to_string(),
            negative: false,
            positive: false,
            rate: String::new(),
            rate_negative: false,
            rate_positive: false,
        },
        SummaryBreakdownEntry {
            label: "取得総額".to_string(),
            value: "¥1,000".to_string(),
            negative: false,
            positive: false,
            rate: String::new(),
            rate_negative: false,
            rate_positive: false,
        },
    ];
    let labels: Vec<&str> = entries.iter().map(|entry| entry.label.as_str()).collect();
    assert_eq!(labels, ["前日比(合計)", "年間予想配当(税引前)", "取得総額"]);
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
    assert!(super::date_note_text(&DateNote::default()).is_empty());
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
    assert!(super::primary_label_note("", "").is_empty());
}
