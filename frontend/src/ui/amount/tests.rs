use super::{AmountColor, AmountKind, amount_color, amount_negative_attr, display_text};
use crate::ui::labels;
use crate::ui::summary::SummaryTone;

#[test]
fn negative_display_is_negative_for_both_kinds() {
    for text in ["-¥1", "-¥1,000", "-1.0千円", "-1.0万円", "-1.0%", "(-1.0%)"] {
        for kind in [AmountKind::Plain, AmountKind::Delta] {
            for tone in [SummaryTone::Neutral, SummaryTone::Loss, SummaryTone::Gain] {
                assert_eq!(
                    amount_color(kind, tone, text),
                    AmountColor::Negative,
                    "{text:?} {kind:?}"
                );
            }
        }
    }
}

#[test]
fn positive_display_is_positive_only_for_delta_or_signed_tone() {
    for text in [
        "¥1,000",
        "1.0千円",
        "1.0万円",
        "1.0%",
        "(+1.0%)",
        "+¥1,000",
        "+1.0%",
    ] {
        assert_eq!(
            amount_color(AmountKind::Delta, SummaryTone::Neutral, text),
            AmountColor::Positive,
            "{text}"
        );
        assert_eq!(
            amount_color(AmountKind::Plain, SummaryTone::Neutral, text),
            AmountColor::Neutral,
            "{text}"
        );
        assert_eq!(
            amount_color(AmountKind::Plain, SummaryTone::Gain, text),
            AmountColor::Positive,
            "{text}"
        );
    }
}

#[test]
fn signed_values_use_positive_negative_or_neutral_color() {
    assert_eq!(
        amount_color(AmountKind::Delta, SummaryTone::Gain, "¥1"),
        AmountColor::Positive
    );
    assert_eq!(
        amount_color(AmountKind::Delta, SummaryTone::Loss, "-¥1"),
        AmountColor::Negative
    );
    assert_eq!(
        amount_color(AmountKind::Plain, SummaryTone::Neutral, "¥0"),
        AmountColor::Neutral
    );
    assert_eq!(
        amount_color(AmountKind::Delta, SummaryTone::Neutral, "+0.0%"),
        AmountColor::Neutral
    );
    assert_eq!(
        amount_color(AmountKind::Delta, SummaryTone::Neutral, "-0.0%"),
        AmountColor::Neutral
    );
    assert_eq!(
        amount_color(AmountKind::Delta, SummaryTone::Neutral, "+1.0%"),
        AmountColor::Positive
    );
    assert_eq!(
        amount_color(AmountKind::Plain, SummaryTone::Neutral, "-1.0%"),
        AmountColor::Negative
    );
    assert_eq!(amount_negative_attr(AmountColor::Positive), None);
    assert_eq!(amount_negative_attr(AmountColor::Negative), Some("true"));
    assert_eq!(amount_negative_attr(AmountColor::Neutral), None);
}

#[test]
fn unsigned_zero_and_missing_values_stay_neutral() {
    for text in ["¥0", "-¥0", "0.0万円", "+0.0%", "-0.0%", "(-0.0%)", "—"] {
        for kind in [AmountKind::Plain, AmountKind::Delta] {
            for tone in [SummaryTone::Neutral, SummaryTone::Loss, SummaryTone::Gain] {
                assert_eq!(
                    amount_color(kind, tone, text),
                    AmountColor::Neutral,
                    "{text}"
                );
            }
        }
    }
}

#[test]
fn rounded_zero_loses_its_sign_even_with_a_nonzero_tone() {
    for zero in ["¥0", "¥0.00", "0千円", "0.0万円", "0.0%", "0.00%"] {
        for (sign, tone) in [
            ("+", SummaryTone::Gain),
            ("-", SummaryTone::Loss),
            ("−", SummaryTone::Loss),
        ] {
            let text = format!("{sign}{zero}");
            assert_eq!(display_text(&text), zero);
            assert_eq!(display_text(&format!("({text})")), format!("({zero})"));
            assert_eq!(
                amount_color(AmountKind::Delta, tone, &text),
                AmountColor::Neutral
            );
        }
    }
}

#[test]
fn quantities_dates_and_labels_remain_neutral() {
    for text in ["100株", "10,000口", "2026/11/18", "特定", "100"] {
        assert_eq!(
            amount_color(AmountKind::Plain, SummaryTone::Neutral, text),
            AmountColor::Neutral,
            "{text}"
        );
    }
}

#[test]
fn only_positive_displayed_tax_gets_a_refund_note() {
    for text in ["+¥203", "+1.5千円", "+1.0万円"] {
        let kind = AmountKind::delta(labels::TAX, text);
        assert_eq!(kind, AmountKind::Refund);
        assert_eq!(
            amount_color(kind, SummaryTone::Gain, text),
            AmountColor::Positive
        );
        assert_eq!(display_text(text), text);
        assert_eq!(
            AmountKind::delta(labels::AFTER_TAX, text),
            AmountKind::Delta
        );
    }
    for text in ["-¥1", "¥0", "+¥0", "—"] {
        assert_eq!(AmountKind::delta(labels::TAX, text), AmountKind::Delta);
    }
}

#[test]
fn tax_suffix_inside_amount_text_loses_sign_color() {
    // 税区分の接尾辞を金額の文字列に混ぜると正負の色が出ない。
    // 接尾辞は Amount の外の別の要素に出す(呼び出し側の決まり)
    let suffixed = format!("+¥2,867({})", labels::AFTER_TAX);
    assert_eq!(
        amount_color(AmountKind::Delta, SummaryTone::Gain, &suffixed),
        AmountColor::Neutral,
        "{suffixed}"
    );
    assert_eq!(
        amount_color(AmountKind::Delta, SummaryTone::Gain, "+¥2,867"),
        AmountColor::Positive
    );
    let suffixed = format!("-¥2,867({})", labels::AFTER_TAX);
    assert_eq!(
        amount_color(AmountKind::Delta, SummaryTone::Loss, &suffixed),
        AmountColor::Neutral,
        "{suffixed}"
    );
    assert_eq!(
        amount_color(AmountKind::Delta, SummaryTone::Loss, "-¥2,867"),
        AmountColor::Negative
    );
}

#[test]
fn display_swaps_only_sign_hyphens_to_minus_sign() {
    for (input, expected) in [
        ("-¥1,234", "−¥1,234"),
        ("+¥1,234", "+¥1,234"),
        ("(-1.0%)", "(−1.0%)"),
        ("-¥50,000 -20.0%", "−¥50,000 −20.0%"),
        ("2026-11-18", "2026-11-18"),
        ("2026/11/18", "2026/11/18"),
        ("—", "—"),
        ("+5.0%", "+5.0%"),
    ] {
        assert_eq!(display_text(input), expected, "{input}");
    }
}

#[test]
fn plain_amount_turns_green_only_when_tone_is_signed() {
    for (text, neutral, signed) in [
        ("¥1,000", AmountColor::Neutral, AmountColor::Positive),
        ("-¥1,000", AmountColor::Negative, AmountColor::Negative),
        ("¥0", AmountColor::Neutral, AmountColor::Neutral),
        ("—", AmountColor::Neutral, AmountColor::Neutral),
    ] {
        assert_eq!(
            amount_color(AmountKind::Plain, SummaryTone::Neutral, text),
            neutral,
            "{text}"
        );
        for tone in [SummaryTone::Gain, SummaryTone::Loss] {
            assert_eq!(
                amount_color(AmountKind::Plain, tone, text),
                signed,
                "{text} {tone:?}"
            );
        }
        assert_eq!(
            amount_color(AmountKind::Delta, SummaryTone::Neutral, text),
            signed,
            "{text}"
        );
    }
}
