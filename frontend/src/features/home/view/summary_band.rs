use super::super::model;
use super::super::store::{Fetched, HomeOverviewData};
use super::{funds_of, stocks_of};
use crate::api::dto::AssetBalanceSummary;
use crate::features::asset_balance;
use crate::features::dividend_per_share::DividendMaps;
use crate::session;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::summary;
use crate::ui::summary::{AuxLine, DateNote, SummaryBand as UiSummaryBand, SummaryTone};
use leptos::prelude::*;
use rust_decimal::Decimal;

#[component]
pub(super) fn SummaryBand(data: HomeOverviewData) -> impl IntoView {
    let session = session::use_session();
    let state = move || {
        let generation = session.generation.get();
        let assets = data.assets(generation);
        let funds = data.funds(generation);
        let estimates = data.estimates(assets.as_ref());
        (assets, funds, estimates)
    };
    view! {
        <section
            class="summary-band"
            role="region"
            aria-label=labels::HOME_OVERVIEW_LABEL
            aria-busy=move || {
                let (assets, funds, estimates) = state();
                if assets.is_none() || funds.is_none() || estimates.is_none() {
                    "true"
                } else {
                    "false"
                }
            }
            data-testid="home-overview"
        >
            {move || {
                let (assets, funds, estimates) = state();
                let loading = assets.is_none() || funds.is_none();
                let (merged, daily, pending, kpi) = if loading {
                    (None, None, false, None)
                } else {
                    let stock_summary = assets.as_ref().and_then(Fetched::loaded).map(|loaded| {
                        loaded
                            .summary
                            .clone()
                            .unwrap_or_else(|| model::stock_summary_from_rows(&loaded.rows))
                    });
                    let fund_summary = funds.as_ref().and_then(Fetched::loaded).map(|loaded| {
                        loaded
                            .summary
                            .clone()
                            .unwrap_or_else(|| model::fund_summary_from_rows(&loaded.rows))
                    });
                    let daily = model::merged_daily_change(
                        stock_summary.as_ref(),
                        stocks_of(assets.as_ref()).is_some_and(|rows| !rows.is_empty()),
                        fund_summary.as_ref(),
                    );
                    let merged = model::merged_asset_summary(
                        stock_summary.as_ref(),
                        fund_summary.as_ref(),
                    );
                    let stock_rows = stocks_of(assets.as_ref()).unwrap_or(&[]);
                    let fund_rows = funds_of(funds.as_ref()).unwrap_or(&[]);
                    let pending = model::home_has_pending(
                        stock_rows,
                        fund_rows,
                        stock_summary.as_ref(),
                    );
                    let kpi = estimates.as_ref().and_then(Fetched::loaded).map(|maps| {
                        model::annual_dividend_forecast(stock_rows, fund_rows, maps)
                    });
                    (merged, daily, pending, kpi)
                };
                view! {
                    <BandTiles
                        merged=merged
                        daily=daily
                        estimates=estimates
                        kpi=kpi
                        loading=loading
                        show_pending=pending
                    />
                }
            }}
        </section>
    }
}

#[component]
fn BandTiles(
    merged: Option<AssetBalanceSummary>,
    daily: Option<Decimal>,
    estimates: Option<Fetched<DividendMaps>>,
    kpi: Option<asset_balance::PortfolioKpi>,
    loading: bool,
    #[prop(optional)] show_pending: bool,
) -> impl IntoView {
    let market_value = merged.as_ref().map(|summary| summary.total_market_value);
    let market_text = if loading {
        labels::MISSING.to_string()
    } else {
        asset_balance::format_valuation_amount(market_value)
    };
    let valuation = merged.as_ref().map(asset_balance::summary_valuation);
    let pnl_amount = valuation
        .as_ref()
        .and_then(|valuation| valuation.profit_loss.amount);
    let pnl_tone = asset_balance::valuation_tone(pnl_amount);
    let profit_text = if loading {
        labels::MISSING.to_string()
    } else {
        valuation.as_ref().map_or_else(
            || labels::MISSING.to_string(),
            |valuation| asset_balance::format_signed_valuation_amount(valuation.profit_loss.amount),
        )
    };
    let profit_rate_value = valuation
        .as_ref()
        .and_then(|valuation| valuation.profit_loss.rate);
    let profit_rate = profit_rate_value
        .map_or_default(|rate| asset_balance::format_signed_valuation_rate(Some(rate), 1));
    let daily_value = daily;
    let daily_text = if loading {
        labels::MISSING.to_string()
    } else {
        asset_balance::format_signed_row_valuation_amount(daily_value)
    };
    let daily_rate_value = summary::daily_rate(market_value, daily_value);
    let daily_rate_text = if loading {
        String::new()
    } else {
        daily_rate_value
            .map_or_default(|rate| asset_balance::format_signed_valuation_rate(Some(rate), 1))
    };
    let daily_tone = asset_balance::valuation_tone(daily_value);
    let purchase_value = merged.as_ref().map(|summary| summary.total_purchase_amount);
    let purchase_text = if loading {
        labels::MISSING.to_string()
    } else {
        asset_balance::format_valuation_amount(purchase_value)
    };
    let estimates_pending = estimates.is_none();
    let maps = estimates.as_ref().and_then(Fetched::loaded);
    let dividend_text = if estimates_pending || maps.is_none() {
        labels::MISSING.to_string()
    } else {
        asset_balance::format_valuation_amount(
            kpi.as_ref()
                .and_then(|kpi| kpi.total_annual_dividends)
                .and_then(format::f64_to_decimal),
        )
    };
    let estimate_pending_text = match (maps, kpi.as_ref().and_then(|k| k.dividend_yield)) {
        (Some(maps), None) if model::has_pending_estimate(maps) => {
            labels::HOME_ESTIMATE_PENDING.to_string()
        }
        _ => String::new(),
    };
    let (pc_items, breakdown) = summary::build_metric_rows(
        summary::MetricRow {
            label: labels::DAY_CHANGE_TOTAL.to_string(),
            value: daily_text,
            tone: daily_tone,
            pc_note: daily_rate_text.clone(),
            mobile_rate: daily_rate_text,
            rate_tone: asset_balance::rate_tone(daily_rate_value),
        },
        vec![
            summary::MetricRow {
                label: labels::ANNUAL_EXPECTED_DIVIDEND.to_string(),
                value: dividend_text,
                tone: SummaryTone::Neutral,
                pc_note: String::new(),
                mobile_rate: estimate_pending_text,
                rate_tone: SummaryTone::Neutral,
            },
            summary::MetricRow {
                label: labels::TOTAL_ACQUISITION.to_string(),
                value: purchase_text,
                tone: SummaryTone::Neutral,
                pc_note: String::new(),
                mobile_rate: String::new(),
                rate_tone: SummaryTone::Neutral,
            },
        ],
    );
    let max_digits = summary::amount_digits(
        [market_value, purchase_value, pnl_amount, daily_value]
            .into_iter()
            .flatten(),
    );
    view! {
        <UiSummaryBand max_digits=max_digits
            primary_label=labels::MARKET_VALUE
            primary_value=market_text
            date_note=DateNote { show_pending }
            aux=AuxLine {
                label: labels::VALUATION_PROFIT_LOSS.to_string(),
                value: profit_text,
                rate: profit_rate,
                rate_tone: asset_balance::rate_tone(profit_rate_value),
                tone: pnl_tone,
            }
            pc_items=pc_items
            breakdown=breakdown
        />
    }
}
