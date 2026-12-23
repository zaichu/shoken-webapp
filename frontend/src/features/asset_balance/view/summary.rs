use crate::api::dto::AssetBalanceSummary;
use crate::features::asset_balance::csv::AssetBalanceRow;
use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::holdings::HoldingView;
use crate::features::asset_balance::model;
use crate::features::asset_balance::model::{KpiHolding, PortfolioKpi, ValuationTotals};
use crate::features::asset_balance::store::ResolvedFundBalance;
use crate::features::dividend_per_share::{self, DividendMaps};
use crate::ui::format;
use crate::ui::labels;
use crate::ui::summary;
use crate::ui::summary::{AuxLine, DateNote, SummaryBand, SummaryTone};
use leptos::prelude::*;
use rust_decimal::Decimal;

/// 見出しの基準日と表の日付出し分けで共通に使う、価格あり行の基準日一覧
/// (価格が出ていない行の日付は「その時点の株価」と結びつかないので除く)
fn stock_price_dates(rows: &[AssetBalanceRow]) -> Vec<&str> {
    rows.iter()
        .filter(|row| row.current_price > Decimal::ZERO)
        .filter_map(|row| row.price_as_of.as_deref())
        .collect()
}

/// 株の見出しと行で共通に使う代表の基準日。絞り込み前の全行を渡す
pub(crate) fn stock_price_date_rep(rows: &[AssetBalanceRow]) -> Option<String> {
    balance_format::price_date_representative(stock_price_dates(rows).into_iter())
        .map(str::to_string)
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

pub(crate) fn stock_kpi(views: &[HoldingView], dividends: &DividendMaps) -> PortfolioKpi {
    let kpi_holdings: Vec<KpiHolding> = views
        .iter()
        .map(|view| KpiHolding {
            security_code: view.code.clone(),
            shares: balance_format::dec_to_f64(&view.shares),
            total_purchase_amount: balance_format::dec_to_f64(&view.purchase),
        })
        .collect();
    model::calculate_portfolio_kpi(&kpi_holdings, &dividends.per_share)
}

/// 国内株式タブの補助の札(年間予想配当・利回り)
pub(crate) fn stock_summary_tags(
    views: &[HoldingView],
    dividends: &DividendMaps,
) -> Vec<SummaryTag> {
    let kpi = stock_kpi(views, dividends);
    if kpi.total_annual_dividends.is_none() && is_stock_views_no_dividend_only(views, dividends) {
        no_dividend_tags()
    } else {
        forecast_tags(kpi.total_annual_dividends, kpi.dividend_yield)
    }
}

pub(crate) fn forecast_yield(total: Option<f64>, purchase: Decimal) -> Option<f64> {
    let purchase = balance_format::dec_to_f64(&purchase);
    total
        .filter(|_| purchase > 0.0)
        .map(|amount| amount / purchase * 100.0)
}

pub(crate) fn forecast_tags(total: Option<f64>, yield_value: Option<f64>) -> Vec<SummaryTag> {
    vec![
        SummaryTag {
            label: labels::ANNUAL_EXPECTED_DIVIDEND,
            value: total.and_then(format::f64_to_decimal).map_or_else(
                || labels::MISSING.to_string(),
                crate::settings::format_amount,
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
            balance_format::dec_to_f64(&view.shares),
            balance_format::dec_to_f64(&view.average_price),
            dividends,
        ))
    })
}

pub(crate) fn filtered_fund_distributions<'a>(
    holdings: impl IntoIterator<Item = (&'a str, &'a str)>,
    maps: &DividendMaps,
) -> Decimal {
    // 複数の口座枠や分配金コースが同じ明細に対応しても一度だけ数える。
    holdings
        .into_iter()
        .flat_map(|(name, account)| {
            dividend_per_share::fund_distribution_keys_for_holding(name, account)
        })
        .collect::<std::collections::HashSet<_>>()
        .iter()
        .filter_map(|key| maps.fund_distributions.by_account.get(key))
        .sum()
}

pub(crate) fn fund_summary_tags(distributions: Decimal, purchase: Decimal) -> Vec<SummaryTag> {
    let total = crate::features::dividend_per_share::combine_annual_forecast(None, distributions);
    let mut tags = forecast_tags(total, forecast_yield(total, purchase));
    tags.push(purchase_summary_tag(purchase));
    tags
}

pub(crate) fn all_summary_tags(
    stock_total: Option<f64>,
    distributions: Decimal,
    purchase: Decimal,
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

/// 投資信託・すべてのタブの補助の札(取得総額)
pub(crate) fn purchase_summary_tag(purchase: Decimal) -> SummaryTag {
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
    totals: ValuationTotals,
    tags: Vec<SummaryTag>,
    /// 更新待ちの行があるときの小さな表示
    #[prop(optional)]
    show_pending: bool,
) -> impl IntoView {
    let market_text = balance_format::format_valuation_amount(totals.market);
    let profit_text = balance_format::format_signed_valuation_amount(totals.profit);
    let profit_rate = totals.profit_rate();
    let rate_text = profit_rate
        .map_or_default(|rate| balance_format::format_signed_valuation_rate(Some(rate), 1));
    // 前日比は表・カードと同じく表示単位を適用せず必ず円マーク付きで出す
    let daily_text = balance_format::format_signed_row_valuation_amount(totals.daily_change);
    let daily_rate_value = summary::daily_rate(totals.market, totals.daily_change);
    let daily_rate_text = daily_rate_value
        .map_or_default(|rate| balance_format::format_signed_valuation_rate(Some(rate), 1));
    let profit_tone = balance_format::valuation_tone(totals.profit);
    let daily_tone = balance_format::valuation_tone(totals.daily_change);
    let purchase_text = balance_format::format_valuation_amount(Some(totals.purchase));
    let mut tails: Vec<summary::MetricRow> = tags
        .iter()
        .map(|tag| summary::MetricRow {
            label: tag.label.to_string(),
            value: tag.value.clone(),
            tone: SummaryTone::Neutral,
            pc_note: String::new(),
            mobile_rate: String::new(),
            rate_tone: SummaryTone::Neutral,
        })
        .collect();
    if !tags
        .iter()
        .any(|tag| tag.label == labels::TOTAL_ACQUISITION)
    {
        tails.push(summary::MetricRow {
            label: labels::TOTAL_ACQUISITION.to_string(),
            value: purchase_text,
            tone: SummaryTone::Neutral,
            pc_note: String::new(),
            mobile_rate: String::new(),
            rate_tone: SummaryTone::Neutral,
        });
    }
    let (pc_items, breakdown_entries) = summary::build_metric_rows(
        summary::MetricRow {
            label: labels::DAY_CHANGE_TOTAL.to_string(),
            value: daily_text,
            tone: daily_tone,
            pc_note: daily_rate_text.clone(),
            mobile_rate: daily_rate_text,
            rate_tone: balance_format::rate_tone(daily_rate_value),
        },
        tails,
    );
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
                    rate_tone: balance_format::rate_tone(profit_rate),
                    tone: profit_tone,
                }
                pc_items=pc_items
                breakdown=breakdown_entries
                testid_band="portfolio-kpi-grid"
            />
        </section>
    }
}
