use crate::features::asset_balance::HoldingGroup;
use crate::features::receipts::model::DividendTotals;
use crate::features::receipts::view::summary as receipt_summary;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::summary::{MetricRow, NoteVisibility, SummaryTone};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use shared::format as shared_format;

pub(crate) fn dividend_rate(amount: f64, investment: f64) -> f64 {
    if investment > 0.0 && amount > 0.0 {
        amount / investment * 100.0
    } else {
        0.0
    }
}

pub(crate) fn per_share_display(per_share: Option<f64>, loading: bool) -> String {
    if loading {
        labels::CSV_MANAGE_FETCH_RUNNING.to_string()
    } else {
        per_share.map_or_else(
            || labels::MISSING.to_string(),
            |value| {
                // 1株配当は列ごとに桁をそろえる決まり(整数のみなら0桁、最大2桁)
                let decimals = format::unit_price_decimals(std::iter::once(value));
                format::format_unit_price(value, decimals)
            },
        )
    }
}

fn format_primary_signed(value: Decimal) -> String {
    super::super::view::amounts::signed_yen_text(value, true)
}

fn rate_parts(rate: f64) -> (String, SummaryTone) {
    if rate == 0.0 {
        (String::new(), SummaryTone::Neutral)
    } else if rate.is_sign_negative() {
        (format::format_percentage_value(rate), SummaryTone::Loss)
    } else {
        (format::format_percentage_value(rate), SummaryTone::Gain)
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct FilteredBand {
    pub primary_label: String,
    pub primary_value: String,
    pub primary_tone: SummaryTone,
    pub primary_note: String,
    pub primary_note_tone: SummaryTone,
    pub items: Vec<MetricRow>,
    pub holdings: Vec<MetricRow>,
    pub yields: Vec<MetricRow>,
}

pub(crate) fn filtered_band_values(
    totals: &DividendTotals,
    asset: Option<&HoldingGroup>,
    per_share: Option<f64>,
    per_share_loading: bool,
) -> FilteredBand {
    let investment = asset
        .and_then(|a| a.total_purchase.to_f64())
        .unwrap_or_default();
    let gross = totals.total_dividends_before_tax.to_f64().unwrap_or(0.0);
    let net = totals.total_net_amount_received.to_f64().unwrap_or(0.0);
    let (gross_text, gross_tone) =
        receipt_summary::band_value(labels::DIVIDEND_AMOUNT, totals.total_dividends_before_tax);
    let (tax_text, tax_tone) = receipt_summary::band_value(labels::TAX, totals.total_taxes);
    let (gross_rate, gross_rate_tone) = rate_parts(dividend_rate(gross, investment));
    let (net_rate, net_rate_tone) = rate_parts(dividend_rate(net, investment));
    let average_price_text = asset.map_or_else(
        || labels::MISSING.to_string(),
        |a| {
            let price = a.average_price();
            format::format_price(price, format::price_decimals(std::iter::once(price)))
        },
    );
    let shares_text = asset.map_or_else(
        || labels::MISSING.to_string(),
        |a| shared_format::format_number(a.total_shares, 2),
    );
    let per_share_text = per_share_display(per_share, per_share_loading);
    let items = vec![
        MetricRow {
            tone: gross_tone,
            note: gross_rate.clone(),
            note_tone: gross_rate_tone,
            note_visibility: NoteVisibility::Desktop,
            ..MetricRow::new(labels::DIVIDEND_BEFORE_TAX, gross_text)
        },
        MetricRow {
            tone: tax_tone,
            ..MetricRow::new(labels::TAX, tax_text)
        },
    ];
    let holdings = vec![
        MetricRow::new(labels::AVERAGE_PRICE, average_price_text),
        MetricRow::new(labels::QUANTITY, shares_text),
        MetricRow::new(labels::PER_SHARE_DIVIDEND, per_share_text),
    ];
    let mut yields = Vec::new();
    for (label, value, tone) in [
        (labels::NET_ACQUISITION_YIELD, &net_rate, net_rate_tone),
        (
            labels::GROSS_ACQUISITION_YIELD,
            &gross_rate,
            gross_rate_tone,
        ),
    ] {
        if !value.is_empty() {
            yields.push(MetricRow {
                tone,
                ..MetricRow::new(label, value.clone())
            });
        }
    }
    FilteredBand {
        primary_label: labels::RECEIVED_DIVIDEND_AFTER_TAX.to_string(),
        primary_value: format_primary_signed(totals.total_net_amount_received),
        primary_tone: receipt_summary::value_tone(totals.total_net_amount_received),
        primary_note: net_rate,
        primary_note_tone: net_rate_tone,
        items,
        holdings,
        yields,
    }
}
