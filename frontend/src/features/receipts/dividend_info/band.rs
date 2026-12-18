use crate::api::dto::AssetBalance;
use crate::features::receipts::model::DividendTotals;
use crate::features::receipts::view::summary as receipt_summary;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::summary::{SummaryBreakdownEntry, SummarySubItem, SummaryTone};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use shared::format::{format_currency, format_number};

pub(crate) fn investment_amount(asset: &AssetBalance) -> f64 {
    asset.average_purchase_price.to_f64().unwrap_or(0.0) * asset.shares.to_f64().unwrap_or(0.0)
}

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

fn rate_parts(rate: f64) -> (String, bool, bool) {
    if rate == 0.0 {
        (String::new(), false, false)
    } else {
        (
            format::format_percentage_value(rate),
            rate.is_sign_negative(),
            rate.is_sign_positive(),
        )
    }
}

pub(crate) struct FilteredBand {
    pub primary_label: String,
    pub primary_value: String,
    pub primary_negative: bool,
    pub primary_positive: bool,
    pub primary_note: String,
    pub primary_note_negative: bool,
    pub primary_note_positive: bool,
    pub pc_items: Vec<SummarySubItem>,
    pub breakdown: Vec<SummaryBreakdownEntry>,
}

pub(crate) fn filtered_band_values(
    totals: &DividendTotals,
    asset: Option<&AssetBalance>,
    per_share: Option<f64>,
    per_share_loading: bool,
) -> FilteredBand {
    let investment = asset.map_or(0.0, investment_amount);
    let gross = totals.total_dividends_before_tax.to_f64().unwrap_or(0.0);
    let net = totals.total_net_amount_received.to_f64().unwrap_or(0.0);
    let (gross_text, gross_negative, gross_positive, gross_tone) =
        receipt_summary::band_value(labels::DIVIDEND_AMOUNT, totals.total_dividends_before_tax);
    let (tax_text, tax_negative, tax_positive, tax_tone) =
        receipt_summary::band_value(labels::TAX, totals.total_taxes);
    let (gross_rate, gross_rate_negative, gross_rate_positive) =
        rate_parts(dividend_rate(gross, investment));
    let (net_rate, net_rate_negative, net_rate_positive) =
        rate_parts(dividend_rate(net, investment));
    let average_price_text = asset.map_or_else(
        || labels::MISSING.to_string(),
        |a| format_currency(a.average_purchase_price),
    );
    let shares_text = asset.map_or_else(
        || labels::MISSING.to_string(),
        |a| format_number(a.shares, 2),
    );
    let per_share_text = per_share_display(per_share, per_share_loading);
    let (primary_negative, primary_positive) =
        receipt_summary::value_signs(totals.total_net_amount_received);
    let to_sub = |(label, value, note, note_negative, note_positive, tone): (
        &str,
        String,
        String,
        bool,
        bool,
        SummaryTone,
    )| {
        SummarySubItem {
            label: label.to_string(),
            value,
            note,
            tone,
            note_negative,
            note_positive,
            extra_class: String::new(),
        }
    };
    let to_breakdown =
        |(label, value, negative, positive, rate, rate_negative, rate_positive): (
            &str,
            String,
            bool,
            bool,
            String,
            bool,
            bool,
        )| {
            SummaryBreakdownEntry {
                label: label.to_string(),
                value,
                negative,
                positive,
                rate,
                rate_negative,
                rate_positive,
            }
        };
    let pc_items = vec![
        to_sub((
            receipt_summary::breakdown_label(labels::DIVIDEND_AMOUNT),
            gross_text.clone(),
            gross_rate.clone(),
            gross_rate_negative,
            gross_rate_positive,
            gross_tone,
        )),
        to_sub((
            receipt_summary::breakdown_label(labels::TAX),
            tax_text.clone(),
            String::new(),
            false,
            false,
            tax_tone,
        )),
        to_sub((
            labels::AVERAGE_PRICE,
            average_price_text.clone(),
            String::new(),
            false,
            false,
            SummaryTone::Neutral,
        )),
        to_sub((
            labels::QUANTITY,
            shares_text.clone(),
            String::new(),
            false,
            false,
            SummaryTone::Neutral,
        )),
        to_sub((
            labels::PER_SHARE_DIVIDEND,
            per_share_text.clone(),
            String::new(),
            false,
            false,
            SummaryTone::Neutral,
        )),
    ];
    let breakdown = vec![
        to_breakdown((
            receipt_summary::breakdown_label(labels::DIVIDEND_AMOUNT),
            gross_text,
            gross_negative,
            gross_positive,
            gross_rate,
            gross_rate_negative,
            gross_rate_positive,
        )),
        to_breakdown((
            receipt_summary::breakdown_label(labels::TAX),
            tax_text,
            tax_negative,
            tax_positive,
            String::new(),
            false,
            false,
        )),
        to_breakdown((
            labels::AVERAGE_PRICE,
            average_price_text,
            false,
            false,
            String::new(),
            false,
            false,
        )),
        to_breakdown((
            labels::QUANTITY,
            shares_text,
            false,
            false,
            String::new(),
            false,
            false,
        )),
        to_breakdown((
            labels::PER_SHARE_DIVIDEND,
            per_share_text,
            false,
            false,
            String::new(),
            false,
            false,
        )),
    ];
    FilteredBand {
        primary_label: labels::RECEIVED_DIVIDEND_AFTER_TAX.to_string(),
        primary_value: format_primary_signed(totals.total_net_amount_received),
        primary_negative,
        primary_positive,
        primary_note: net_rate,
        primary_note_negative: net_rate_negative,
        primary_note_positive: net_rate_positive,
        pc_items,
        breakdown,
    }
}
