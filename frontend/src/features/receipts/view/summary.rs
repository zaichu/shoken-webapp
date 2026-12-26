use crate::features::receipts;
use crate::features::receipts::{ReceiptRow, ReceiptSummary, ReceiptsTab};
use crate::ui::format;
use crate::ui::labels;
use crate::ui::summary::{self, MetricRow, SummaryBand};
use leptos::prelude::*;
use rust_decimal::Decimal;

use super::amounts;

pub fn header_summary(
    tab: ReceiptsTab,
    rows: &[ReceiptRow],
    summary: Option<&ReceiptSummary>,
    filtering: bool,
) -> [Decimal; 3] {
    let api = summary.and_then(|s| tab.api_summary_triple(s));
    receipts::select_header_summary(api, filtering, || tab.client_summary_triple(rows))
}

/// 帯に出す小さな期間。「2026/01 〜 2026/12」。行の日付は YYYY-MM-DD のため年月だけ切り出す
pub fn period_note_short(rows: &[ReceiptRow]) -> Option<String> {
    let from = rows.iter().map(super::super::ReceiptItem::date).min()?;
    let to = rows.iter().map(super::super::ReceiptItem::date).max()?;
    Some(labels::receipt_period_short(
        &year_month(from)?,
        &year_month(to)?,
    ))
}

fn year_month(date: &str) -> Option<String> {
    format::date_parts(date).map(|(year, month, _)| format!("{year}/{month:02}"))
}

/// 内訳のラベルは税の基準を明記する。PCの列見出しは変えない。
pub(crate) fn breakdown_label(label: &'static str) -> &'static str {
    if label == labels::DIVIDEND_AMOUNT {
        labels::DIVIDEND_BEFORE_TAX
    } else if label == labels::REALIZED_PROFIT_LOSS {
        labels::REALIZED_BEFORE_TAX
    } else {
        label
    }
}

#[component]
pub fn SummaryStrip(
    max_digits: usize,
    mobile_empty: bool,
    tab: ReceiptsTab,
    values: [Decimal; 3],
    #[prop(optional, into)] period: String,
) -> impl IntoView {
    let [gross_label, tax_label, _] = tab.summary_labels();
    let [gross, tax, net] = values;
    let items = [(gross_label, gross), (tax_label, tax)]
        .into_iter()
        .map(|(label, value)| {
            let (text, tone) = amounts::band_value(label, value);
            MetricRow {
                tone,
                ..MetricRow::new(breakdown_label(label), text)
            }
        })
        .collect();
    view! {
        <section
            data-testid="receipt-summary-strip"
            role="region"
            aria-label=labels::SUMMARY
            class="summary-band"
        >
            <SummaryBand max_digits=max_digits mobile_empty=mobile_empty
                primary_label=tab.summary_primary_label()
                primary_value=amounts::signed_yen_text(net)
                primary_tone=summary::band_tone(net)
                primary_sub=period
                items=items
                testid_band="kpi-grid"
            />
        </section>
    }
}
