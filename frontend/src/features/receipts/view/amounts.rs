use crate::features::receipts::ReceiptsTab;
use crate::settings;
use crate::ui::amount::AmountKind;
use crate::ui::labels;
use crate::ui::summary;
use crate::ui::summary::SummaryTone;
use leptos::prelude::Get;
use rust_decimal::Decimal;
use rust_decimal::RoundingStrategy;

pub(crate) fn is_tax_label(label: &str) -> bool {
    label == labels::TAX
}

pub(crate) fn is_band_profit_label(label: &str) -> bool {
    label == labels::DIVIDEND_AMOUNT || label == labels::REALIZED_PROFIT_LOSS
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

pub(super) type AmountDisplay = (String, SummaryTone, AmountKind);

pub(super) fn row_amount_display(
    label: &str,
    raw: &str,
    (gross, tax, net): (Decimal, Decimal, Decimal),
) -> AmountDisplay {
    let amount = match label {
        labels::DIVIDEND_AMOUNT | labels::REALIZED_PROFIT_LOSS | labels::BEFORE_TAX => gross,
        labels::TAX => tax,
        labels::AFTER_TAX => net,
        _ => return (raw.to_string(), SummaryTone::Neutral, AmountKind::Plain),
    };
    amount_display(label, raw, amount)
}

pub(super) fn subtotal_display(tab: ReceiptsTab, amounts: [Decimal; 3]) -> [AmountDisplay; 3] {
    let format = match settings::amount_unit_signal().get() {
        settings::AmountUnit::Yen => shared::format::format_row_amount,
        _ => settings::format_amount,
    };
    let labels = tab.summary_labels();
    std::array::from_fn(|i| {
        let value = amounts[i];
        amount_display(labels[i], &format(value), round_for_summary_display(value))
    })
}

pub(super) fn amount_display(label: &str, raw: &str, amount: Decimal) -> AmountDisplay {
    let tone = SummaryTone::of_sign(amount.cmp(&Decimal::ZERO));
    if is_tax_label(label) {
        return match tone {
            SummaryTone::Gain => (format!("-{raw}"), SummaryTone::Loss, AmountKind::Delta),
            SummaryTone::Loss => (
                format!("+{} {}", raw.trim_start_matches('-'), labels::TAX_REFUND),
                SummaryTone::Neutral,
                AmountKind::Plain,
            ),
            SummaryTone::Neutral => (raw.to_string(), SummaryTone::Neutral, AmountKind::Plain),
        };
    }
    let text = if tone == SummaryTone::Gain {
        format!("+{raw}")
    } else {
        raw.to_string()
    };
    (text, tone, AmountKind::Delta)
}

pub(crate) fn signed_yen_text(value: Decimal, mark_positive: bool) -> String {
    let signed = settings::format_amount(value);
    let body = signed.strip_prefix('-').unwrap_or(&signed).to_string();
    match summary::band_tone(value) {
        SummaryTone::Loss => format!("-{body}"),
        SummaryTone::Gain if mark_positive => format!("+{body}"),
        SummaryTone::Gain | SummaryTone::Neutral => body,
    }
}

pub(crate) fn band_value(label: &'static str, value: Decimal) -> (String, SummaryTone) {
    let oriented = if is_tax_label(label) { -value } else { value };
    let tone = summary::band_tone(oriented);
    let signed = settings::format_amount(oriented);
    let body = signed.strip_prefix('-').unwrap_or(&signed).to_string();
    if is_tax_label(label) && value < Decimal::ZERO {
        let text = if tone == SummaryTone::Gain {
            format!("+{body} {}", labels::TAX_REFUND)
        } else {
            format!("{body} {}", labels::TAX_REFUND)
        };
        return (text, SummaryTone::Neutral);
    }
    if !(is_tax_label(label) || is_band_profit_label(label)) {
        return (body, SummaryTone::Neutral);
    }
    let text = match tone {
        SummaryTone::Loss => format!("-{body}"),
        SummaryTone::Gain => format!("+{body}"),
        SummaryTone::Neutral => body,
    };
    (text, tone)
}
