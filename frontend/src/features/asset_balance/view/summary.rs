use crate::api::dto::AssetBalanceSummary;
use crate::features::asset_balance::csv::AssetBalanceRow;
use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::holdings::HoldingView;
use crate::features::asset_balance::model;
use crate::features::asset_balance::model::{KpiHolding, PortfolioKpi};
use crate::features::asset_balance::store::ResolvedFundBalance;
use crate::features::dividend_per_share::DividendMaps;
use crate::ui::format;
use crate::ui::labels;
use rust_decimal::Decimal;

/// 見出しの基準日と表の日付出し分けで共通に使う、価格あり行の基準日一覧
/// (価格が出ていない行の日付は「その時点の株価」と結びつかないので除く)
fn stock_price_dates(rows: &[AssetBalanceRow]) -> Vec<&str> {
    rows.iter()
        .filter(|row| shared::price::available(row.current_price).is_some())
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
        || {
            rows.iter()
                .any(|row| shared::price::available(row.current_price).is_none())
        },
        |summary| model::summary_valuation(summary).has_unpriced,
    )
}

/// 合計に出す年間予想配当と取得額利回り
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DividendForecast {
    pub annual: String,
    pub yen: Option<Decimal>,
    pub yield_text: String,
}

impl DividendForecast {
    pub(super) fn new(total: Option<f64>, yield_value: Option<f64>) -> Self {
        let yen = total.and_then(format::f64_to_decimal);
        Self {
            yen,
            annual: yen.map_or_else(
                || labels::MISSING.to_string(),
                crate::settings::format_amount,
            ),
            yield_text: yield_value.map_or_else(
                || labels::MISSING.to_string(),
                format::format_percentage_value,
            ),
        }
    }

    fn no_dividend() -> Self {
        Self {
            yen: None,
            annual: labels::NO_DIVIDEND.to_string(),
            yield_text: labels::NO_DIVIDEND.to_string(),
        }
    }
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

pub(crate) fn stock_forecast(views: &[HoldingView], dividends: &DividendMaps) -> DividendForecast {
    let kpi = stock_kpi(views, dividends);
    if kpi.total_annual_dividends.is_none() && is_stock_views_no_dividend_only(views, dividends) {
        DividendForecast::no_dividend()
    } else {
        DividendForecast::new(kpi.total_annual_dividends, kpi.dividend_yield)
    }
}

pub(crate) fn forecast_yield(total: Option<f64>, purchase: Decimal) -> Option<f64> {
    let purchase = balance_format::dec_to_f64(&purchase);
    total
        .filter(|_| purchase > 0.0)
        .map(|amount| amount / purchase * 100.0)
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

pub(crate) fn fund_forecast(distributions: Decimal, purchase: Decimal) -> DividendForecast {
    self::all_forecast(None, distributions, purchase, false)
}

pub(crate) fn all_forecast(
    stock_total: Option<f64>,
    distributions: Decimal,
    purchase: Decimal,
    is_no_dividend: bool,
) -> DividendForecast {
    let total =
        crate::features::dividend_per_share::combine_annual_forecast(stock_total, distributions);
    if total.is_none() && is_no_dividend {
        DividendForecast::no_dividend()
    } else {
        DividendForecast::new(total, forecast_yield(total, purchase))
    }
}
