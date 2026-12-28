//! 資産管理の一覧・構成比・KPI と、ホームの評価損益表示の純粋ロジック。

use super::csv::AssetBalanceRow;
use super::fund::FundBalanceRow;
use super::holdings;
use crate::api::dto::{AssetBalanceSummary, FundBalanceSummary};
use crate::ui::format;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use std::collections::HashMap;

/// 基準価額は1万口あたりの金額
pub(crate) const FUND_UNITS_PER_BASE_PRICE: Decimal = Decimal::from_parts(10_000, 0, 0, false, 0);

/// 取得総額に対する損益の率(%)。取得総額が0のときは出さない
pub(crate) fn profit_rate(profit: Decimal, purchase: Decimal) -> Option<f64> {
    profit
        .checked_div(purchase)?
        .checked_mul(Decimal::ONE_HUNDRED)?
        .to_f64()
}

/// `formatters.ts` の `safeAdd` に対応する。加算ごとに小数10桁で丸める。
pub fn safe_add(a: f64, b: f64) -> f64 {
    format::intl_fixed(a + b, 10)
}

/// 1銘柄の評価損益。`valuation.ts` の `calculateValuation` に対応する。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ValuationResult {
    pub amount: Option<Decimal>,
    pub rate: Option<f64>,
}

/// 評価額と取得総額から含み損益(額・率)を求める。
/// どちらかが無い場合は算出不能(額・率とも None)。取得総額 0 なら率だけ None。
pub fn calculate_valuation(
    market: Option<Decimal>,
    purchase: Option<Decimal>,
    unrounded_market: Option<Decimal>,
) -> ValuationResult {
    let (Some(market), Some(purchase)) = (market, purchase) else {
        return ValuationResult {
            amount: None,
            rate: None,
        };
    };
    ValuationResult {
        amount: Some(market - purchase),
        rate: profit_rate(unrounded_market.unwrap_or(market) - purchase, purchase),
    }
}

/// 評価額・含み損益の計算入力1件。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValuationInput {
    /// 現在値。0 以下は価格なし(算出不能)として扱う
    pub current_price: Decimal,
    pub shares: Decimal,
    pub total_purchase_amount: Decimal,
}

// 現在値は「無い」と「0」を区別できないため、0 以下はまとめて価格なしとみなす
fn priced_market_value(input: &ValuationInput) -> Option<Decimal> {
    Some(shared::price::available(input.current_price)? * input.shares)
}

/// 1銘柄の評価額と含み損益。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HoldingValuation {
    /// 評価額(現在値×数量)。価格なしは None
    pub market_value: Option<Decimal>,
    pub unrounded_market: Option<Decimal>,
    /// 含み損益(評価額−取得総額)と率(損益÷取得総額)
    pub profit_loss: ValuationResult,
}

pub fn holding_valuation(input: &ValuationInput) -> HoldingValuation {
    let raw = priced_market_value(input);
    let market_value = raw.map(shared::price::yen);
    HoldingValuation {
        market_value,
        unrounded_market: raw,
        profit_loss: calculate_valuation(market_value, Some(input.total_purchase_amount), raw),
    }
}

pub(crate) fn stock_market_totals(
    values: impl Iterator<Item = Decimal>,
) -> (Option<Decimal>, Decimal) {
    let mut market = None;
    let mut raw = Decimal::ZERO;
    for value in values {
        *market.get_or_insert(Decimal::ZERO) += shared::price::yen(value);
        raw += value;
    }
    (market, raw)
}

/// 保有全体の評価額と含み損益。
/// 価格なし銘柄は分子・分母の両方から外し、取得額分の損と誤表示しない。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PortfolioValuation {
    /// 評価額合計(価格あり銘柄のみ)。価格のある銘柄が1件も無ければ None
    pub market_value: Option<Decimal>,
    /// 含み損益合計と率。率の分母は価格あり銘柄の取得総額
    pub profit_loss: ValuationResult,
    /// 価格が無く集計から外した銘柄がある
    pub has_unpriced: bool,
}

/// 一覧の取得上限で行が欠けるときのフォールバック。API 集計値から評価額・含み損益を出す。
/// `priced_*` は価格あり行だけの集計で個別カードと同じ対象行になる。
/// `priced_purchase_amount < total_purchase_amount` なら価格なし行がいるとみなす。
pub fn summary_valuation(summary: &AssetBalanceSummary) -> PortfolioValuation {
    let raw = summary
        .unrounded_market_value
        .unwrap_or(summary.priced_market_value);
    let market_value = (!raw.is_zero() || !summary.priced_purchase_amount.is_zero())
        .then_some(summary.priced_market_value);
    PortfolioValuation {
        market_value,
        profit_loss: calculate_valuation(
            market_value,
            Some(summary.priced_purchase_amount),
            summary.unrounded_market_value,
        ),
        has_unpriced: summary.priced_purchase_amount < summary.total_purchase_amount,
    }
}

/// 評価額の帯の「一部更新待ち」。評価額の計算に使う価格が無い株や
/// 基準価額が古い投信があるとき true。前日終値なしで評価額が正しい行は含めない
pub const fn valuation_has_pending(has_unpriced_stock: bool, has_stale_fund: bool) -> bool {
    has_unpriced_stock || has_stale_fund
}

/// チャート用の未丸めパーセンテージ（`|item.value| / Σ|values| * 100`）。
/// 分母が 0 の場合は空ベクターを返す。
/// 取得額にマイナスが混ざっても帯グラフの幅が 0〜100% に収まるよう絶対値で出す。
pub fn chart_percentages(values: &[f64]) -> Vec<Option<f64>> {
    let total: f64 = values.iter().map(|value| value.abs()).sum();
    if total == 0.0 {
        return Vec::new();
    }
    values
        .iter()
        .map(|value| Some(value.abs() / total * 100.0))
        .collect()
}

/// 表示用の割合を最大剰余法で丸め、合計が 100% になるようにする。
/// `decimals` は小数桁(口座別は 0 または 1)。空・合計 0 は空を返す
pub fn largest_remainder_percents(values: &[f64], decimals: u32) -> Vec<f64> {
    if values.is_empty() {
        return Vec::new();
    }
    let total: f64 = values.iter().map(|value| value.abs()).sum();
    if total <= 0.0 {
        return vec![0.0; values.len()];
    }
    let decimals = decimals.min(9);
    let factor = 10_f64.powi(decimals.cast_signed());
    let raw: Vec<f64> = values
        .iter()
        .map(|value| value.abs() / total * 100.0 * factor)
        .collect();
    let mut floors: Vec<i64> = raw
        .iter()
        .map(|value| value.floor().to_i64().unwrap_or(0))
        .collect();
    let target = (100.0 * factor).round().to_i64().unwrap_or(0);
    let mut remainder = target - floors.iter().sum::<i64>();
    let mut order: Vec<usize> = (0..raw.len()).collect();
    order.sort_by(|&a, &b| {
        let frac_a = raw[a] - floors[a].to_f64().unwrap_or(0.0);
        let frac_b = raw[b] - floors[b].to_f64().unwrap_or(0.0);
        frac_b
            .total_cmp(&frac_a)
            .then_with(|| values[b].abs().total_cmp(&values[a].abs()))
            .then_with(|| a.cmp(&b))
    });
    let mut index = 0;
    while remainder > 0 && !order.is_empty() {
        floors[order[index % order.len()]] += 1;
        remainder -= 1;
        index += 1;
    }
    floors
        .iter()
        .map(|value| value.to_f64().unwrap_or(0.0) / factor)
        .collect()
}

/// KPI 計算への入力1件。欠損は呼び出し側で `0.0` に寄せる。
#[derive(Clone, Debug)]
pub struct KpiHolding {
    pub security_code: String,
    pub shares: f64,
    pub total_purchase_amount: f64,
}

/// ポートフォリオ KPI。
#[derive(Clone, Debug, PartialEq)]
pub struct PortfolioKpi {
    pub total_purchase_amount: f64,
    pub total_annual_dividends: Option<f64>,
    pub dividend_yield: Option<f64>,
    pub holdings_count: usize,
}

/// 合計取得総額。表示中データから `safeAdd` で積み上げる。
pub fn total_purchase_amount(holdings: &[KpiHolding]) -> f64 {
    holdings
        .iter()
        .fold(0.0, |sum, item| safe_add(sum, item.total_purchase_amount))
}

/// 合計取得総額・年間配当・配当利回り・銘柄数を求める。
/// 年間配当 = Σ(1株配当 × 保有株数)、配当利回り = 年間配当 / 取得総額 × 100。
/// 配当マップが空、または合計が 0 の場合は配当・利回りとも算出不可（`None`）。
pub fn calculate_portfolio_kpi(
    holdings: &[KpiHolding],
    dividends_per_share: &HashMap<String, f64>,
) -> PortfolioKpi {
    let total_purchase_amount = total_purchase_amount(holdings);
    if dividends_per_share.is_empty() {
        return PortfolioKpi {
            total_purchase_amount,
            total_annual_dividends: None,
            dividend_yield: None,
            holdings_count: holdings.len(),
        };
    }
    let mut total = 0.0;
    for item in holdings {
        if let Some(per_share) = dividends_per_share.get(&item.security_code) {
            total += per_share * item.shares;
        }
    }
    if total == 0.0 {
        return PortfolioKpi {
            total_purchase_amount,
            total_annual_dividends: None,
            dividend_yield: None,
            holdings_count: holdings.len(),
        };
    }
    let dividend_yield = if total_purchase_amount > 0.0 {
        Some(total / total_purchase_amount * 100.0)
    } else {
        None
    };
    PortfolioKpi {
        total_purchase_amount,
        total_annual_dividends: Some(total),
        dividend_yield,
        holdings_count: holdings.len(),
    }
}

/// 株と投信の金額を合算する。片方だけあるときはある方を使う
fn combined(stock: Option<Decimal>, fund: Option<Decimal>) -> Option<Decimal> {
    match (stock, fund) {
        (Some(stock), Some(fund)) => Some(stock + fund),
        (stock, fund) => stock.or(fund),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ValuationTotals {
    /// 評価額。価格のある保有が1件も無ければ None(0円と区別する)
    pub market: Option<Decimal>,
    pub purchase: Decimal,
    /// 損益率の分母。価格の取れていない保有の取得総額は入れない
    pub priced_purchase: Decimal,
    pub profit: Option<Decimal>,
    pub unrounded_profit: Option<Decimal>,
    pub daily_change: Option<Decimal>,
}

impl ValuationTotals {
    /// 損益率。取得総額が0のときは出さない
    pub(crate) fn profit_rate(&self) -> Option<f64> {
        profit_rate(self.unrounded_profit?, self.priced_purchase)
    }

    pub(crate) fn combine(self, other: Self) -> Self {
        Self {
            market: combined(self.market, other.market),
            purchase: self.purchase + other.purchase,
            priced_purchase: self.priced_purchase + other.priced_purchase,
            profit: combined(self.profit, other.profit),
            unrounded_profit: combined(self.unrounded_profit, other.unrounded_profit),
            daily_change: combined(self.daily_change, other.daily_change),
        }
    }
}

pub(crate) fn stock_daily_change(summary: &AssetBalanceSummary) -> Option<Decimal> {
    (summary.daily_change_count != Some(0)).then_some(summary.total_daily_change)
}

/// 国内株式の集計値。API集計があるときはそれを使い、無ければ行から求める
pub(crate) fn stock_summary(
    rows: &[&AssetBalanceRow],
    fallback: Option<&AssetBalanceSummary>,
) -> ValuationTotals {
    if let Some(summary) = fallback {
        let market = summary_valuation(summary).market_value;
        return ValuationTotals {
            market,
            purchase: summary.total_purchase_amount,
            priced_purchase: summary.priced_purchase_amount,
            profit: market.map(|market| market - summary.priced_purchase_amount),
            unrounded_profit: market.map(|market| {
                summary.unrounded_market_value.unwrap_or(market) - summary.priced_purchase_amount
            }),
            daily_change: self::stock_daily_change(summary),
        };
    }
    let priced = || {
        rows.iter()
            .filter(|row| shared::price::available(row.current_price).is_some())
    };
    let (market, raw) = stock_market_totals(priced().map(|row| row.current_price * row.shares));
    let priced_purchase = priced().map(|row| row.total_purchase_amount).sum();
    ValuationTotals {
        market,
        purchase: rows.iter().map(|row| row.total_purchase_amount).sum(),
        priced_purchase,
        profit: market.map(|market| market - priced_purchase),
        unrounded_profit: market.map(|_| raw - priced_purchase),
        daily_change: rows
            .iter()
            .filter_map(|row| Some(holdings::day_change(row)? * row.shares))
            .reduce(|sum, change| sum + change),
    }
}

/// 投信の集計値。API集計があるときはそれを使い、無ければ行から求める。
/// 前日比は「最新」の行だけを足す(更新待ちの行は古い日の変動なので入れない)
pub(crate) fn fund_summary(
    rows: &[&FundBalanceRow],
    fallback: Option<&FundBalanceSummary>,
) -> ValuationTotals {
    if let Some(summary) = fallback {
        let priced_purchase = summary.priced_purchase_amount;
        let market = priced_purchase.map(|_| summary.total_market_value);
        let profit = priced_purchase.map(|purchase| summary.total_market_value - purchase);
        return ValuationTotals {
            market,
            purchase: summary.total_purchase_amount,
            priced_purchase: priced_purchase.unwrap_or_default(),
            profit,
            unrounded_profit: profit,
            daily_change: (summary.latest_nav_count > 0).then_some(summary.total_daily_change),
        };
    }
    let priced = || {
        rows.iter()
            .filter(|row| shared::price::available(row.base_price).is_some())
    };
    let profit = priced().map(|row| row.profit_loss).reduce(|a, b| a + b);
    ValuationTotals {
        market: priced().map(|row| row.market_value).reduce(|a, b| a + b),
        purchase: rows.iter().map(|row| row.total_purchase_amount).sum(),
        priced_purchase: priced().map(|row| row.total_purchase_amount).sum(),
        profit,
        unrounded_profit: profit,
        daily_change: priced()
            .filter_map(|row| fund_daily_change(row))
            .reduce(|a, b| a + b),
    }
}

pub(crate) fn fund_daily_change(row: &FundBalanceRow) -> Option<Decimal> {
    if !row.nav_is_latest {
        return None;
    }
    Some(row.base_price_day_change? * row.shares / FUND_UNITS_PER_BASE_PRICE)
}

/// 並べ替え結果の添字を行データに適用する。PC/モバイルの両表示で同じ順序を使う
pub(crate) fn apply_order<T: Clone>(views: &[T], order: Vec<usize>) -> Vec<T> {
    order
        .into_iter()
        .map(|index| views[index].clone())
        .collect()
}

pub use shared::normalize::{normalize_display_name, normalize_security_code};

#[cfg(test)]
mod tests;
