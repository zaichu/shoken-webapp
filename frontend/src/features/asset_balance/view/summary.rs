use crate::api::dto::AssetBalanceSummary;
use crate::features::asset_balance::csv::AssetBalanceRow;
use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::fund::FundView;
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::holdings::HoldingView;
use crate::features::asset_balance::model;
use crate::features::asset_balance::model::{KpiHolding, ValuationInput};
use crate::features::asset_balance::store::csv::ResolvedFundBalance;
use crate::features::dividend_per_share::DividendMaps;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::summary;
use crate::ui::summary::{
    AuxLine, DateNote, SummaryBand, SummaryBreakdownEntry, SummarySubItem, SummaryTone,
};
use leptos::prelude::*;
use rust_decimal::Decimal;

/// 見出しの基準日と表の日付出し分けで共通に使う、価格あり行の基準日一覧
/// (価格が出ていない行の日付は「その時点の株価」と結びつかないので除く)
pub(crate) fn stock_price_dates(rows: &[AssetBalanceRow]) -> Vec<&str> {
    rows.iter()
        .filter(|row| row.current_price > Decimal::ZERO)
        .filter_map(|row| row.price_as_of.as_deref())
        .collect()
}

/// 投信に更新待ちの行があるか。前日比の合計に入っていない行があれば true
pub(crate) fn fund_has_pending(view: &ResolvedFundBalance) -> bool {
    view.rows.iter().any(|row| !row.nav_is_latest)
}

/// 行と API 集計から更新待ちを判定する(一覧の部品用)
pub(crate) fn stock_pending_from_parts(
    rows: &[AssetBalanceRow],
    fallback_totals: Option<&AssetBalanceSummary>,
) -> bool {
    if rows.is_empty() {
        return false;
    }
    fallback_totals.map_or_else(
        || rows.iter().any(|row| row.current_price <= Decimal::ZERO),
        |summary| model::summary_valuation(summary).has_unpriced,
    )
}

/// 集計帯の補助項目(右側に並べる札)
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SummaryTag {
    pub label: &'static str,
    pub value: String,
}

/// 集計帯の主要3項目(評価額・評価損益・前日比)
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PortfolioSummaryValues {
    pub market: Option<f64>,
    pub profit: Option<f64>,
    pub profit_rate: Option<f64>,
    pub daily_change: Option<f64>,
}

/// 国内株式タブの集計値。合計は絞り込み前の全保有分から求める
pub(crate) fn stock_summary_values(
    all_views: &[HoldingView],
    fallback_totals: Option<&AssetBalanceSummary>,
    dividends: &DividendMaps,
) -> (PortfolioSummaryValues, Vec<SummaryTag>) {
    let kpi_holdings: Vec<KpiHolding> = all_views
        .iter()
        .map(|view| KpiHolding {
            security_code: view.code.clone(),
            shares: view.shares,
            total_purchase_amount: view.purchase,
        })
        .collect();
    let valuation_inputs: Vec<ValuationInput> =
        all_views.iter().map(ValuationInput::from).collect();
    let row_valuation = model::portfolio_valuation(&valuation_inputs);
    let valuation = fallback_totals.map_or(row_valuation, model::summary_valuation);
    // 前日比の合計は API 集計(全件)を優先し、無ければ全行から計算する。
    // 前日終値なしの行は除く(全部なしなら「—」)
    let daily_change = fallback_totals
        .map(|summary| balance_format::dec_to_f64(&summary.total_daily_change))
        .or_else(|| holdings::stock_daily_change_total(all_views));
    let kpi = model::calculate_portfolio_kpi(&kpi_holdings, &dividends.per_share);
    let values = PortfolioSummaryValues {
        market: valuation.market_value,
        profit: valuation.profit_loss.amount,
        profit_rate: valuation.profit_loss.rate,
        daily_change,
    };
    let tags = if kpi.total_annual_dividends.is_none()
        && is_stock_views_no_dividend_only(all_views, dividends)
    {
        no_dividend_tags()
    } else {
        forecast_tags(kpi.total_annual_dividends, kpi.dividend_yield)
    };
    (values, tags)
}

pub(crate) fn forecast_yield(total: Option<f64>, purchase: f64) -> Option<f64> {
    total
        .filter(|_| purchase > 0.0)
        .map(|amount| amount / purchase * 100.0)
}

pub(crate) fn forecast_tags(total: Option<f64>, yield_value: Option<f64>) -> Vec<SummaryTag> {
    vec![
        SummaryTag {
            label: labels::ANNUAL_EXPECTED_DIVIDEND,
            value: total.map_or_else(
                || labels::MISSING.to_string(),
                balance_format::format_amount,
            ),
        },
        SummaryTag {
            label: labels::ACQUISITION_YIELD,
            value: yield_value.map_or_else(
                || labels::MISSING.to_string(),
                format::format_percentage_value,
            ),
        },
    ]
}

pub(crate) fn no_dividend_tags() -> Vec<SummaryTag> {
    vec![
        SummaryTag {
            label: labels::ANNUAL_EXPECTED_DIVIDEND,
            value: labels::NO_DIVIDEND.to_string(),
        },
        SummaryTag {
            label: labels::ACQUISITION_YIELD,
            value: labels::NO_DIVIDEND.to_string(),
        },
    ]
}

pub(crate) fn is_stock_views_no_dividend_only(
    views: &[HoldingView],
    dividends: &DividendMaps,
) -> bool {
    if views.is_empty() || !dividends.responded {
        return false;
    }
    views.iter().all(|view| {
        holdings::is_no_dividend(&holdings::holding_dividend(
            &view.code,
            view.shares,
            view.average_price,
            dividends,
        ))
    })
}

pub(crate) fn filtered_fund_distributions(views: &[FundView], maps: &DividendMaps) -> Decimal {
    let mut seen = std::collections::HashSet::new();
    views
        .iter()
        .filter_map(|view| {
            let key = crate::features::asset_balance::normalize_display_name(&view.name);
            seen.insert(key.clone())
                .then(|| maps.fund_by_name.get(&key).copied())
                .flatten()
        })
        .sum()
}

pub(crate) fn filtered_unified_fund_distributions(
    names: impl IntoIterator<Item = String>,
    maps: &DividendMaps,
) -> Decimal {
    let mut seen = std::collections::HashSet::new();
    names
        .into_iter()
        .filter_map(|name| {
            let key = crate::features::asset_balance::normalize_display_name(&name);
            seen.insert(key.clone())
                .then(|| maps.fund_by_name.get(&key).copied())
                .flatten()
        })
        .sum()
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct UnifiedSummary {
    pub market: Option<f64>,
    pub profit: Option<f64>,
    pub profit_rate: Option<f64>,
    pub daily_change: Option<f64>,
    pub purchase: Option<f64>,
    pub pending: bool,
}

pub(crate) fn summarize_unified_rows(rows: &[super::asset_columns::UnifiedRow]) -> UnifiedSummary {
    let mut market_sum = 0.0;
    let mut market_present = false;
    let mut profit_sum = 0.0;
    let mut profit_present = false;
    let mut purchase_sum = 0.0;
    let mut daily_sum = 0.0;
    let mut daily_present = false;
    let mut pending = false;
    for row in rows {
        if let Some(market) = row.market {
            market_sum += market;
            market_present = true;
        } else if row.kind == labels::DOMESTIC_STOCK {
            pending = true;
        }
        if let Some(profit) = row.profit {
            profit_sum += profit;
            profit_present = true;
        }
        if let Some(purchase) = row.purchase {
            purchase_sum += purchase;
        }
        if let Some(daily) = row.day_change_total {
            daily_sum += daily;
            daily_present = true;
        }
        if row.nav_pending {
            pending = true;
        }
    }
    let market = market_present.then_some(market_sum);
    let profit = profit_present.then_some(profit_sum);
    let profit_rate = match (profit, purchase_sum) {
        (Some(profit), purchase) if purchase != 0.0 => Some(profit / purchase * 100.0),
        _ => None,
    };
    UnifiedSummary {
        market,
        profit,
        profit_rate,
        daily_change: daily_present.then_some(daily_sum),
        purchase: Some(purchase_sum),
        pending,
    }
}

pub(crate) fn fund_summary_tags(distributions: Decimal, purchase: f64) -> Vec<SummaryTag> {
    let total = crate::features::dividend_per_share::combine_annual_forecast(None, distributions);
    let mut tags = forecast_tags(total, forecast_yield(total, purchase));
    tags.push(purchase_summary_tag(purchase));
    tags
}

pub(crate) fn all_summary_tags(
    stock_total: Option<f64>,
    distributions: Decimal,
    purchase: f64,
    is_no_dividend: bool,
) -> Vec<SummaryTag> {
    let total =
        crate::features::dividend_per_share::combine_annual_forecast(stock_total, distributions);
    let mut tags = if total.is_none() && is_no_dividend {
        no_dividend_tags()
    } else {
        forecast_tags(total, forecast_yield(total, purchase))
    };
    tags.push(purchase_summary_tag(purchase));
    tags
}

pub(crate) fn is_unified_rows_no_dividend_only(
    rows: &[super::asset_columns::UnifiedRow],
    dividends: &DividendMaps,
) -> bool {
    if rows.is_empty() || !dividends.responded {
        return false;
    }
    if rows.iter().any(|row| row.kind != labels::DOMESTIC_STOCK) {
        return false;
    }
    rows.iter()
        .all(|row| row.dividend.as_ref().is_some_and(holdings::is_no_dividend))
}

/// 投資信託・すべてのタブの補助の札(取得総額)
pub(crate) fn purchase_summary_tag(purchase: f64) -> SummaryTag {
    SummaryTag {
        label: labels::TOTAL_ACQUISITION,
        value: balance_format::format_valuation_amount(Some(purchase)),
    }
}

/// 資産管理の集計帯。国内株式・投資信託・すべての3タブで同じ部品を使う
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub(crate) fn AssetSummaryBand(
    market: Option<f64>,
    profit: Option<f64>,
    profit_rate: Option<f64>,
    /// 前日比の合計。行から求められないときは None
    daily_change: Option<f64>,
    tags: Vec<SummaryTag>,
    /// 取得総額(内訳用)。国内株式は呼び出し側で全保有分から求める
    purchase: Option<f64>,
    /// 更新待ちの行があるときの小さな表示
    #[prop(optional)]
    show_pending: bool,
) -> impl IntoView {
    let market_text = balance_format::format_valuation_amount(market);
    let profit_text = balance_format::format_signed_valuation_amount(profit);
    let rate_text = profit_rate
        .map_or_default(|rate| balance_format::format_signed_valuation_rate(Some(rate), 1));
    // 前日比は表・カードと同じく表示単位を適用せず必ず円マーク付きで出す
    let daily_text = balance_format::format_signed_row_valuation_amount(daily_change);
    let daily_rate_value = summary::daily_rate(market, daily_change);
    let daily_rate_text = daily_rate_value
        .map_or_default(|rate| balance_format::format_signed_valuation_rate(Some(rate), 1));
    let (profit_negative, profit_positive) = summary::band_valuation_signs(profit);
    let (daily_negative, daily_positive) = summary::band_valuation_signs(daily_change);
    let purchase_text = balance_format::format_valuation_amount(purchase);
    let pc_items: Vec<SummarySubItem> = {
        let mut items = vec![SummarySubItem {
            label: labels::DAY_CHANGE_TOTAL.to_string(),
            value: daily_text.clone(),
            note: daily_rate_text.clone(),
            tone: if daily_negative {
                SummaryTone::Loss
            } else if daily_positive {
                SummaryTone::Gain
            } else {
                SummaryTone::Neutral
            },
            note_negative: daily_rate_value
                .is_some_and(|rate| balance_format::is_negative_rate(Some(rate))),
            note_positive: daily_rate_value
                .is_some_and(|rate| balance_format::is_positive_rate(Some(rate))),
            extra_class: String::new(),
        }];
        for tag in &tags {
            items.push(SummarySubItem {
                label: tag.label.to_string(),
                value: tag.value.clone(),
                note: String::new(),
                tone: SummaryTone::Neutral,
                note_negative: false,
                note_positive: false,
                extra_class: String::new(),
            });
        }
        if !tags
            .iter()
            .any(|tag| tag.label == labels::TOTAL_ACQUISITION)
        {
            items.push(SummarySubItem {
                label: labels::TOTAL_ACQUISITION.to_string(),
                value: purchase_text.clone(),
                note: String::new(),
                tone: SummaryTone::Neutral,
                note_negative: false,
                note_positive: false,
                extra_class: String::new(),
            });
        }
        items
    };
    let mut breakdown_entries = vec![SummaryBreakdownEntry {
        label: labels::DAY_CHANGE_TOTAL.to_string(),
        value: daily_text,
        negative: daily_negative,
        positive: daily_positive,
        rate: daily_rate_text,
        rate_negative: daily_rate_value
            .is_some_and(|rate| balance_format::is_negative_rate(Some(rate))),
        rate_positive: daily_rate_value
            .is_some_and(|rate| balance_format::is_positive_rate(Some(rate))),
    }];
    for tag in &tags {
        breakdown_entries.push(SummaryBreakdownEntry {
            label: tag.label.to_string(),
            value: tag.value.clone(),
            negative: false,
            positive: false,
            rate: String::new(),
            rate_negative: false,
            rate_positive: false,
        });
    }
    if !tags
        .iter()
        .any(|tag| tag.label == labels::TOTAL_ACQUISITION)
    {
        breakdown_entries.push(SummaryBreakdownEntry {
            label: labels::TOTAL_ACQUISITION.to_string(),
            value: purchase_text,
            negative: false,
            positive: false,
            rate: String::new(),
            rate_negative: false,
            rate_positive: false,
        });
    }
    view! {
        <section
            id="assetbalance-summary"
            class="summary-band"
            role="region"
            aria-label=labels::SUMMARY
            data-testid="asset-portfolio-summary"
        >
            <SummaryBand
                primary_label=labels::MARKET_VALUE
                primary_value=market_text
                date_note=DateNote {
                    show_pending
                }
                aux=AuxLine {
                    label: labels::VALUATION_PROFIT_LOSS.to_string(),
                    value: profit_text,
                    rate: rate_text,
                    rate_negative: profit_rate.is_some_and(|rate| balance_format::is_negative_rate(Some(rate))),
                    rate_positive: profit_rate.is_some_and(|rate| balance_format::is_positive_rate(Some(rate))),
                    negative: profit_negative,
                    positive: profit_positive,
                }
                pc_items=pc_items
                breakdown=breakdown_entries
                testid_band="portfolio-kpi-grid"
            />
        </section>
    }
}
