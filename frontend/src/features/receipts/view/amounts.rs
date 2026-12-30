use crate::features::receipts::ReceiptsTab;
use crate::settings;
use crate::ui::amount::{self, AmountKind};
use crate::ui::labels;
use crate::ui::summary::SummaryTone;
use leptos::prelude::Get;
use rust_decimal::Decimal;

pub(crate) fn is_tax_label(label: &str) -> bool {
    label == labels::TAX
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

pub(super) fn format_subtotal(value: Decimal) -> String {
    match settings::amount_unit_signal().get() {
        settings::AmountUnit::Yen => shared::format::format_row_amount(value),
        _ => settings::format_amount(value),
    }
}

pub(super) fn subtotal_display(tab: ReceiptsTab, amounts: [Decimal; 3]) -> [AmountDisplay; 3] {
    let labels = tab.summary_labels();
    std::array::from_fn(|i| {
        let value = amounts[i];
        amount_display(labels[i], &format_subtotal(value), value)
    })
}

pub(super) fn amount_display(label: &str, raw: &str, amount: Decimal) -> AmountDisplay {
    let (raw, amount) = if amount::is_display_zero(raw) {
        (raw.trim_start_matches(['-', '+']), Decimal::ZERO)
    } else {
        (raw, amount)
    };
    let tone = SummaryTone::of_sign(amount.cmp(&Decimal::ZERO));
    if is_tax_label(label) {
        return match tone {
            SummaryTone::Gain => (format!("-{raw}"), SummaryTone::Loss, AmountKind::Delta),
            SummaryTone::Loss => (
                format!("+{}", raw.trim_start_matches('-')),
                SummaryTone::Gain,
                AmountKind::Refund,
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
