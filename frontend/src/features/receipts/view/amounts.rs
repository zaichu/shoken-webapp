use crate::features::receipts::ReceiptsTab;
use crate::settings;
use crate::ui::amount::AmountKind;
use crate::ui::labels;
use rust_decimal::Decimal;
use rust_decimal::RoundingStrategy;

pub(crate) fn is_profit_label(_tab: ReceiptsTab, label: &str) -> bool {
    matches!(
        label,
        labels::REALIZED_PROFIT_LOSS
            | labels::AFTER_TAX
            | labels::DIVIDEND_AMOUNT
            | labels::BEFORE_TAX
    )
}

pub(crate) fn is_tax_label(label: &str) -> bool {
    label == labels::TAX
}

pub(crate) fn is_band_profit_label(label: &str) -> bool {
    label == labels::DIVIDEND_AMOUNT || label == labels::REALIZED_PROFIT_LOSS
}

pub(crate) fn tax_refund_text(signed: &str) -> String {
    format!("{signed} {}", labels::TAX_REFUND)
}

fn is_negative_amount(value: Decimal) -> bool {
    value < Decimal::ZERO
}

fn is_positive_amount(value: Decimal) -> bool {
    value > Decimal::ZERO
}

pub(crate) fn round_for_summary_display(value: Decimal) -> Decimal {
    if value <= Decimal::ZERO {
        return value;
    }
    let rounded = match settings::current_amount_unit() {
        settings::AmountUnit::Yen => {
            value.round_dp_with_strategy(15, RoundingStrategy::MidpointAwayFromZero)
        }
        unit => (value / unit.divisor())
            .round_dp_with_strategy(1, RoundingStrategy::MidpointAwayFromZero),
    };
    if rounded.is_zero() {
        Decimal::ZERO
    } else {
        value
    }
}

pub(crate) fn amount_for_label(
    label: &str,
    amounts: (Decimal, Decimal, Decimal),
) -> Option<Decimal> {
    if label == labels::TAX {
        Some(amounts.1)
    } else if label == labels::AFTER_TAX {
        Some(amounts.2)
    } else if label == labels::DIVIDEND_AMOUNT
        || label == labels::REALIZED_PROFIT_LOSS
        || label == labels::BEFORE_TAX
    {
        Some(amounts.0)
    } else {
        None
    }
}

pub(crate) fn is_negative_amount_for_label(tab: ReceiptsTab, label: &str, amount: Decimal) -> bool {
    if is_tax_label(label) {
        return is_positive_amount(amount);
    }
    is_profit_label(tab, label) && is_negative_amount(amount)
}

pub(crate) fn is_positive_amount_for_label(tab: ReceiptsTab, label: &str, amount: Decimal) -> bool {
    if is_tax_label(label) {
        return false;
    }
    is_profit_label(tab, label) && is_positive_amount(amount)
}

fn tax_signed_text_amount(raw: &str, amount: Decimal) -> String {
    if is_positive_amount(amount) {
        format!("-{raw}")
    } else if is_negative_amount(amount) {
        tax_refund_text(&format!("+{}", raw.trim_start_matches('-')))
    } else {
        raw.to_string()
    }
}

pub(crate) fn signed_text_for_profit_amount(
    tab: ReceiptsTab,
    label: &str,
    value: &str,
    amount: Decimal,
) -> String {
    if is_tax_label(label) {
        return tax_signed_text_amount(value, amount);
    }
    if is_profit_label(tab, label)
        && is_positive_amount(amount)
        && !value.trim_start().starts_with('+')
    {
        format!("+{value}")
    } else {
        value.to_string()
    }
}

pub(crate) fn amount_kind_for_label_amount(
    tab: ReceiptsTab,
    label: &str,
    amount: Decimal,
) -> AmountKind {
    if is_tax_label(label) {
        if is_negative_amount(amount) {
            return AmountKind::Plain;
        }
        if is_positive_amount(amount) {
            return AmountKind::Delta;
        }
        return AmountKind::Plain;
    }
    if is_profit_label(tab, label) {
        return AmountKind::Delta;
    }
    AmountKind::Plain
}

pub(crate) fn amount_display(
    tab: ReceiptsTab,
    label: &str,
    raw: &str,
    amount: Option<Decimal>,
) -> (String, bool, bool, AmountKind) {
    amount
        .filter(|_| is_profit_label(tab, label) || is_tax_label(label))
        .map_or_else(
            || {
                (
                    signed_text_for_profit(tab, label, raw),
                    is_negative_labeled_value(tab, label, raw),
                    is_positive_labeled_value(tab, label, raw),
                    amount_kind_for_label(tab, label, raw),
                )
            },
            |value| {
                (
                    signed_text_for_profit_amount(tab, label, raw, value),
                    is_negative_amount_for_label(tab, label, value),
                    is_positive_amount_for_label(tab, label, value),
                    amount_kind_for_label_amount(tab, label, value),
                )
            },
        )
}

fn stripped_amount_text(value: &str) -> String {
    let without_symbols: String = value
        .trim()
        .chars()
        .filter(|c| !matches!(c, '¥' | '￥' | '$' | '€' | '£' | ',') && !c.is_whitespace())
        .collect();
    for suffix in [labels::THOUSAND_YEN, labels::TEN_THOUSAND_YEN, labels::YEN] {
        if let Some(stripped) = without_symbols.strip_suffix(suffix) {
            return stripped.to_string();
        }
    }
    without_symbols
}

fn valid_amount_digits(normalized: &str) -> bool {
    let digits = normalized
        .strip_prefix('-')
        .or_else(|| normalized.strip_prefix('+'))
        .unwrap_or(normalized);
    !digits.is_empty()
        && digits
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

pub(crate) fn is_negative_text(value: &str) -> bool {
    let normalized = stripped_amount_text(value);
    if !valid_amount_digits(&normalized) {
        return false;
    }
    normalized.parse::<f64>().is_ok_and(|n| {
        n < 0.0 || (n == 0.0 && normalized.starts_with('-') && normalized.contains('.'))
    })
}

pub(crate) fn is_negative_labeled_value(tab: ReceiptsTab, label: &str, value: &str) -> bool {
    if is_tax_label(label) {
        return is_positive_text(value);
    }
    is_profit_label(tab, label) && is_negative_text(value)
}

pub(crate) fn is_positive_text(value: &str) -> bool {
    let normalized = stripped_amount_text(value);
    if !valid_amount_digits(&normalized) {
        return false;
    }
    normalized.parse::<f64>().is_ok_and(|n| n > 0.0)
}

pub(crate) fn is_positive_labeled_value(tab: ReceiptsTab, label: &str, value: &str) -> bool {
    if is_tax_label(label) {
        return false;
    }
    is_profit_label(tab, label) && is_positive_text(value)
}

pub(crate) fn tax_signed_text(raw: &str) -> String {
    if is_positive_text(raw) {
        format!("-{raw}")
    } else if is_negative_text(raw) {
        tax_refund_text(&format!("+{}", raw.trim_start_matches('-')))
    } else {
        raw.to_string()
    }
}

pub(crate) fn signed_text_for_profit(tab: ReceiptsTab, label: &str, value: &str) -> String {
    if is_tax_label(label) {
        return tax_signed_text(value);
    }
    if is_profit_label(tab, label)
        && is_positive_text(value)
        && !value.trim_start().starts_with('+')
    {
        format!("+{value}")
    } else {
        value.to_string()
    }
}

pub(crate) fn amount_kind_for_label(tab: ReceiptsTab, label: &str, value: &str) -> AmountKind {
    if is_tax_label(label) {
        if is_negative_text(value) {
            return AmountKind::Plain;
        }
        if is_positive_text(value) {
            return AmountKind::Delta;
        }
        return AmountKind::Plain;
    }
    if is_profit_label(tab, label) {
        return AmountKind::Delta;
    }
    AmountKind::Plain
}

pub(crate) fn signed_yen_text(value: Decimal, mark_positive: bool) -> String {
    let (negative, positive) = crate::ui::summary::band_signs(value);
    let signed = settings::format_amount(value);
    let body = signed.strip_prefix('-').unwrap_or(&signed).to_string();
    if negative {
        format!("-{body}")
    } else if mark_positive && positive {
        format!("+{body}")
    } else {
        body
    }
}

pub(crate) fn band_value(
    label: &'static str,
    value: Decimal,
) -> (String, bool, bool, crate::ui::summary::SummaryTone) {
    let oriented = if is_tax_label(label) { -value } else { value };
    let (negative, positive) = crate::ui::summary::band_signs(oriented);
    let signed = settings::format_amount(oriented);
    let body = signed.strip_prefix('-').unwrap_or(&signed).to_string();
    if is_tax_label(label) && value < Decimal::ZERO {
        let text = if positive {
            format!("+{body} {}", labels::TAX_REFUND)
        } else {
            format!("{body} {}", labels::TAX_REFUND)
        };
        return (text, false, false, crate::ui::summary::SummaryTone::Neutral);
    }
    if is_tax_label(label) || is_band_profit_label(label) {
        if negative {
            (
                format!("-{body}"),
                true,
                false,
                crate::ui::summary::SummaryTone::Loss,
            )
        } else if positive {
            (
                format!("+{body}"),
                false,
                true,
                crate::ui::summary::SummaryTone::Gain,
            )
        } else {
            (body, false, false, crate::ui::summary::SummaryTone::Neutral)
        }
    } else {
        (body, false, false, crate::ui::summary::SummaryTone::Neutral)
    }
}
