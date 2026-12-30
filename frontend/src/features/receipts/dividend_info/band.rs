use crate::features::asset_balance::HoldingGroup;
use crate::features::receipts::model::DividendTotals;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::summary::{MetricRow, SummaryTone};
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

fn rate_parts(rate: f64) -> (String, SummaryTone) {
    if rate == 0.0 {
        (String::new(), SummaryTone::Neutral)
    } else if rate.is_sign_negative() {
        (format::format_percentage_value(rate), SummaryTone::Loss)
    } else {
        (format::format_percentage_value(rate), SummaryTone::Gain)
    }
}

/// 1つの銘柄に絞ったときに合計の下へ出す、いまの保有と利回り
pub(crate) fn holding_details(
    totals: &DividendTotals,
    asset: Option<&HoldingGroup>,
    per_share: Option<f64>,
    per_share_loading: bool,
) -> Vec<MetricRow> {
    let investment = asset
        .and_then(|a| a.total_purchase.to_f64())
        .unwrap_or_default();
    let gross = totals.total_dividends_before_tax.to_f64().unwrap_or(0.0);
    let net = totals.total_net_amount_received.to_f64().unwrap_or(0.0);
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
    let mut details = vec![
        MetricRow::new(labels::AVERAGE_PRICE, average_price_text)
            .with_yen(asset.map(HoldingGroup::average_price)),
        MetricRow::new(labels::QUANTITY, shares_text),
        MetricRow::new(
            labels::PER_SHARE_DIVIDEND,
            per_share_display(per_share, per_share_loading),
        )
        .with_yen(per_share.and_then(format::f64_to_decimal)),
    ];
    for (label, amount) in [
        (labels::GROSS_ACQUISITION_YIELD, gross),
        (labels::NET_ACQUISITION_YIELD, net),
    ] {
        let (value, tone) = rate_parts(dividend_rate(amount, investment));
        if !value.is_empty() {
            details.push(MetricRow {
                tone,
                ..MetricRow::new(label, value)
            });
        }
    }
    details
}
