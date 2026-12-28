//! ホームダッシュボードの純粋な集計ロジック。表示用のフォーマットは view 側。

use crate::api::dto::{
    AssetBalance, AssetBalanceSummary, Dividend, FundBalance, FundBalanceSummary,
};
use crate::features::asset_balance;
use crate::features::asset_balance::{KpiHolding, PortfolioKpi, ValuationInput};
use crate::features::dividend_per_share::{self, DividendMaps};
use crate::ui::badge;
use crate::ui::format;
use crate::ui::labels;
use crate::urls;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use shared::tax::TAX_RATE;
use std::collections::{BTreeMap, HashMap, HashSet};

/// 株式・ファンドの集計を合算した保有全体の集計。
pub(crate) fn merged_asset_summary(
    stock: Option<&AssetBalanceSummary>,
    fund: Option<&FundBalanceSummary>,
) -> Option<AssetBalanceSummary> {
    if stock.is_none() && fund.is_none() {
        return None;
    }
    let pick = |f: &dyn Fn(&AssetBalanceSummary) -> Decimal| stock.map_or_default(f);
    let fund_market = fund.map_or_default(|s| s.total_market_value);
    let fund_purchase = fund.map_or_default(|s| s.total_purchase_amount);
    let fund_daily = fund.map_or_default(|s| s.total_daily_change);
    Some(AssetBalanceSummary {
        total_market_value: pick(&|s| s.total_market_value) + fund_market,
        unrounded_market_value: stock
            .and_then(|s| s.unrounded_market_value)
            .map(|raw| raw + fund_market),
        total_purchase_amount: pick(&|s| s.total_purchase_amount) + fund_purchase,
        total_daily_change: pick(&|s| s.total_daily_change) + fund_daily,
        priced_market_value: pick(&|s| s.priced_market_value) + fund_market,
        priced_purchase_amount: pick(&|s| s.priced_purchase_amount)
            + fund
                .and_then(|s| s.priced_purchase_amount)
                .unwrap_or_default(),
        has_missing_daily_change: stock.is_some_and(|s| s.has_missing_daily_change),
        daily_change_count: stock.and_then(|s| s.daily_change_count),
    })
}

/// 集計が欠けたときの行からの合成。価格なし行は評価額に算入しない(API の集計と同じ扱い)
pub(crate) fn stock_summary_from_rows(rows: &[AssetBalance]) -> AssetBalanceSummary {
    let mut summary = AssetBalanceSummary::default();
    let mut daily_change_count = 0;
    for row in rows {
        let shares = row.shares;
        summary.total_purchase_amount += row.total_purchase_amount;
        let Some(price) = shared::price::available(row.current_price) else {
            continue;
        };
        if let Some(change) = asset_balance::day_change(row) {
            summary.total_daily_change += change * shares;
            daily_change_count += 1;
        } else {
            summary.has_missing_daily_change = true;
        }
        let market = shares * price;
        *summary.unrounded_market_value.get_or_insert(Decimal::ZERO) += market;
        summary.total_market_value += shared::price::yen(market);
        summary.priced_purchase_amount += row.total_purchase_amount;
    }
    summary.daily_change_count = Some(daily_change_count);
    summary.priced_market_value = summary.total_market_value;
    summary
}

pub(crate) fn fund_summary_from_rows(rows: &[FundBalance]) -> FundBalanceSummary {
    let mut summary = FundBalanceSummary::default();
    for row in rows {
        summary.total_purchase_amount += row.total_purchase_amount;
        if shared::price::available(row.base_price).is_some() {
            summary.total_market_value += row.market_value;
            *summary.priced_purchase_amount.get_or_insert(Decimal::ZERO) +=
                row.total_purchase_amount;
            if let Some(change) = asset_balance::fund_daily_change(row) {
                summary.total_daily_change += change;
                summary.latest_nav_count += 1;
            }
        }
    }
    summary
}

/// ホーム帯の前日比。株式0件の正常応答(COALESCEのゼロ集計)も欠測として扱い、
/// 投信側は基準価額の取得件数が0のとき欠測にする。
/// 株式・投信のどちらも算出できないときは全体も欠測にする(0と断定しない)。
pub(crate) fn merged_daily_change(
    stock: Option<&AssetBalanceSummary>,
    has_stocks: bool,
    fund: Option<&FundBalanceSummary>,
) -> Option<Decimal> {
    let stock_daily = stock
        .filter(|_| has_stocks)
        .and_then(asset_balance::stock_daily_change);
    let fund_daily = fund
        .and_then(|summary| (summary.latest_nav_count > 0).then_some(summary.total_daily_change));
    match (stock_daily, fund_daily) {
        (Some(stock), Some(fund)) => Some(stock + fund),
        (stock, fund) => stock.or(fund),
    }
}

/// ホーム帯の更新待ち。評価額の計算に使う価格が無い株か基準価額が古い投信があれば true
pub(crate) fn home_has_pending(
    stocks: &[AssetBalance],
    funds: &[FundBalance],
    stock_summary: Option<&AssetBalanceSummary>,
) -> bool {
    let stock_unpriced = match stock_summary {
        Some(summary) if !stocks.is_empty() => {
            asset_balance::summary_valuation(summary).has_unpriced
        }
        _ => stocks
            .iter()
            .any(|row| shared::price::available(row.current_price).is_none()),
    };
    let fund_stale = funds.iter().any(|row| !row.nav_is_latest);
    asset_balance::valuation_has_pending(stock_unpriced, fund_stale)
}

pub(crate) fn annual_dividend_forecast(
    stock_rows: &[AssetBalance],
    fund_rows: &[FundBalance],
    maps: &DividendMaps,
) -> PortfolioKpi {
    let holdings: Vec<KpiHolding> = stock_rows
        .iter()
        .map(|row| KpiHolding {
            security_code: row.security_code.to_string(),
            shares: asset_balance::dec_to_f64(&row.shares),
            total_purchase_amount: asset_balance::dec_to_f64(&row.total_purchase_amount),
        })
        .collect();
    dividend_per_share::portfolio_kpi_with_forecast(&holdings, fund_rows, maps)
}

/// 予想配当の推定値がまだ計算中(pending)の銘柄が残っているか
pub(crate) fn has_pending_estimate(maps: &DividendMaps) -> bool {
    maps.status.values().any(|status| status == "pending")
}

fn month_of(settlement_date: &str) -> Option<u32> {
    format::date_parts(settlement_date).map(|(_, month, _)| month)
}

/// 税引後入金額の月別合計(1月..12月)
pub(crate) fn monthly_net_totals(rows: &[Dividend]) -> [Decimal; 12] {
    let mut totals = [Decimal::ZERO; 12];
    for row in rows {
        if let Some(month) = month_of(&row.settlement_date) {
            totals[(month - 1) as usize] += row.net_amount_received;
        }
    }
    totals
}

/// 実効税率 = Σ税額 ÷ Σ税引前。配当に NISA(税0)と課税口座が混ざるため、
/// 予想の税引後換算には実績の加重平均を使う。税引前合計が 0 なら算出不可
pub(crate) fn effective_tax_rate(primary: &[Dividend], fallback: &[Dividend]) -> Option<Decimal> {
    let before: Decimal = primary
        .iter()
        .chain(fallback.iter())
        .map(|row| row.dividends_before_tax)
        .sum();
    if before.is_zero() {
        return None;
    }
    let tax: Decimal = primary
        .iter()
        .chain(fallback.iter())
        .map(|row| row.taxes)
        .sum();
    Some(tax / before)
}

/// 今年の配当金カードの表示モデル。
#[derive(Clone, PartialEq)]
pub(crate) struct DividendCardModel {
    /// 今年の税引後受取額
    pub(crate) received: Decimal,
    /// 今年の受取予想(税引後)=受取済み+年内の残りの予想を税引後に換算した額
    pub(crate) forecast_net: Option<f64>,
    /// 予想に対する受取の割合(0..1 超過あり)
    pub(crate) progress: Option<f64>,
    pub(crate) current_monthly: [Decimal; 12],
    pub(crate) previous_monthly: Option<[Decimal; 12]>,
}

pub(crate) fn build_dividend_card(
    current_rows: &[Dividend],
    previous_rows: Option<&[Dividend]>,
    stock_rows: &[AssetBalance],
    fund_rows: &[FundBalance],
    maps: Option<&DividendMaps>,
    current_month: u32,
) -> DividendCardModel {
    let received: Decimal = current_rows.iter().map(|row| row.net_amount_received).sum();
    let received_f64 = asset_balance::dec_to_f64(&received);
    let forecast_net = maps.zip(previous_rows).and_then(|(maps, previous_rows)| {
        let stock_remaining = self::stock_remaining_gross(
            stock_rows,
            current_rows,
            previous_rows,
            maps,
            current_month,
        )?;
        let fund_remaining =
            self::fund_remaining_gross(fund_rows, current_rows, previous_rows, current_month);
        let rate = self::effective_tax_rate(current_rows, previous_rows).unwrap_or(TAX_RATE);
        let remaining_gross = stock_remaining + fund_remaining.to_f64().unwrap_or_default();
        let remaining_net = remaining_gross * (1.0 - asset_balance::dec_to_f64(&rate));
        Some(received_f64 + remaining_net)
    });
    let progress = forecast_net
        .filter(|forecast| *forecast > 0.0)
        .map(|forecast| received_f64 / forecast);
    DividendCardModel {
        received,
        forecast_net,
        progress,
        current_monthly: monthly_net_totals(current_rows),
        previous_monthly: previous_rows.map(monthly_net_totals),
    }
}

fn monthly_stock_gross(rows: &[Dividend], code: &str) -> BTreeMap<u32, Decimal> {
    let mut totals = BTreeMap::new();
    for row in rows {
        if row.security_code == code
            && row.product.trim() != labels::MUTUAL_FUND
            && let Some(month) = self::month_of(&row.settlement_date)
        {
            *totals.entry(month).or_default() += row.dividends_before_tax;
        }
    }
    totals
}

fn stock_remaining_gross(
    stock_rows: &[AssetBalance],
    current_rows: &[Dividend],
    previous_rows: &[Dividend],
    maps: &DividendMaps,
    current_month: u32,
) -> Option<f64> {
    let mut shares_by_code: HashMap<&str, f64> = HashMap::new();
    for row in stock_rows {
        let shares = asset_balance::dec_to_f64(&row.shares);
        if shares > 0.0 {
            *shares_by_code
                .entry(row.security_code.as_str())
                .or_default() += shares;
        }
    }
    let mut total = 0.0;
    for (code, shares) in shares_by_code {
        let prior = self::monthly_stock_gross(previous_rows, code);
        let status = maps.status.get(code).map(String::as_str);
        if prior.is_empty() || status == Some("zero") {
            continue;
        }
        let current = self::monthly_stock_gross(current_rows, code);
        let annual = maps.per_share.get(code).copied();
        for (index, (&month, prior_gross)) in prior.iter().enumerate() {
            if month < current_month || current.contains_key(&month) {
                continue;
            }
            // 3月決算も12月決算も年2回なら早い月が期末。年1回は3月決算を既定にする
            let is_final = match prior.len() {
                1 => Some((5..=9).contains(&month)),
                2 => Some(index == 0),
                _ => None,
            };
            let split = match is_final {
                Some(true) => maps.final_per_share.get(code).copied(),
                Some(false) => maps.interim_per_share.get(code).copied(),
                None => None,
            };
            let per_share = split.or_else(|| {
                annual
                    .map(|value| value / f64::from(u32::try_from(prior.len()).unwrap_or(u32::MAX)))
            });
            total += match (per_share, status) {
                (Some(value), _) => value * shares,
                (None, Some("error")) => asset_balance::dec_to_f64(prior_gross),
                (None, _) => return None,
            };
        }
    }
    Some(total)
}

fn fund_remaining_gross(
    fund_rows: &[FundBalance],
    current_rows: &[Dividend],
    previous_rows: &[Dividend],
    current_month: u32,
) -> Decimal {
    let keys: HashSet<_> = fund_rows
        .iter()
        .flat_map(|row| {
            dividend_per_share::fund_distribution_keys_for_holding(
                &row.fund_name,
                row.account.as_str(),
            )
        })
        .collect();
    let payment = |row: &Dividend| {
        if row.product.trim() != labels::MUTUAL_FUND {
            return None;
        }
        let month = self::month_of(&row.settlement_date)?;
        let key =
            dividend_per_share::fund_distribution_key(&row.security_name, row.account.as_str())?;
        (month >= current_month && keys.contains(&key)).then_some((key, month))
    };
    let received: HashSet<_> = current_rows.iter().filter_map(payment).collect();
    previous_rows
        .iter()
        .filter(|row| payment(row).is_some_and(|key| !received.contains(&key)))
        .map(|row| row.dividends_before_tax)
        .sum()
}

/// 進捗率の表示。100% を超えてもバーは満タン(100%)で止め、
/// 超えたことは `over` と文言で見せる。計算は変えない(配当金 ÷ 今年の受取予想(税引後))
pub(crate) struct ProgressDisplay {
    /// 「1611%」などの表示文。予想なしは「—」
    pub(crate) text: String,
    /// バーの幅(%)。0..=100 に丸める
    pub(crate) bar_pct: f64,
}

pub(crate) fn progress_display(progress: Option<f64>) -> ProgressDisplay {
    progress.map_or_else(
        || ProgressDisplay {
            text: labels::MISSING.to_string(),
            bar_pct: 0.0,
        },
        |value| {
            let pct = value * 100.0;
            ProgressDisplay {
                text: format::format_integer_percent(pct),
                bar_pct: pct.clamp(0.0, 100.0),
            }
        },
    )
}

/// 内訳チャートの1区分
pub(crate) struct CompositionSlice {
    pub(crate) label: String,
    pub(crate) amount: f64,
}

pub(crate) struct ProductCompositionSlice {
    pub(crate) label: String,
    pub(crate) amount: f64,
    pub(crate) weight: f64,
    pub(crate) item_count: usize,
}

/// 商品別の資産内訳(時価ベース)。0 以下の区分は落とし、大きい順に並べる
pub(crate) fn product_slices(
    stocks: &[AssetBalance],
    funds: &[FundBalance],
    stock_market: f64,
    stock_weight: f64,
    fund_market: f64,
) -> Vec<ProductCompositionSlice> {
    let mut slices = vec![
        ProductCompositionSlice {
            label: labels::DOMESTIC_STOCK.to_string(),
            amount: stock_market,
            weight: stock_weight,
            item_count: stocks.len(),
        },
        ProductCompositionSlice {
            label: labels::MUTUAL_FUND.to_string(),
            amount: fund_market,
            weight: fund_market,
            item_count: funds.len(),
        },
    ];
    slices.retain(|slice| slice.weight > 0.0);
    slices.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    slices
}

/// 口座別の資産内訳(時価ベース)。国内株式の口座は商品別と口座別を混ぜない仕様のため
/// 投資信託だけで構成する。ラベルは取引明細と同じ表示名対応表を通す
pub(crate) fn account_slices(funds: &[FundBalance]) -> Vec<CompositionSlice> {
    let mut by_account: Vec<(String, f64)> = Vec::new();
    for fund in funds
        .iter()
        .filter(|row| shared::price::available(row.base_price).is_some())
    {
        let account = badge::account_display_name(fund.account.as_ref()).to_string();
        let amount = asset_balance::dec_to_f64(&fund.market_value);
        match by_account.iter_mut().find(|(label, _)| *label == account) {
            Some((_, total)) => *total += amount,
            None => by_account.push((account, amount)),
        }
    }
    let mut slices: Vec<CompositionSlice> = by_account
        .into_iter()
        .map(|(label, amount)| CompositionSlice { label, amount })
        .collect();
    slices.retain(|slice| slice.amount > 0.0);
    slices.sort_by(|a, b| b.amount.total_cmp(&a.amount));
    slices
}

/// 口座別の割合の基準は上の合計(全体)にする。投信の中の割合では合計の直下に並んで読み違えるため
pub(crate) fn account_share_percent(amount: f64, total: f64) -> f64 {
    if total <= 0.0 {
        0.0
    } else {
        amount / total * 100.0
    }
}

/// 含み損益ランキングの1行(株式・ファンド共通)
#[derive(Clone)]
pub(crate) struct HoldingPnl {
    pub(crate) code: String,
    pub(crate) name: String,
    /// 詳細ページへのパス(一覧の行と同じ保存済みレコード ID)
    pub(crate) href: String,
    pub(crate) profit_loss: Decimal,
    pub(crate) rate: Option<f64>,
}

/// 価格のある保有を含み損益の行に変換する。価格なし株式は損益が出せないため除外
pub(crate) fn holding_pnls(stocks: &[AssetBalance], funds: &[FundBalance]) -> Vec<HoldingPnl> {
    let stock_rows = stocks.iter().filter_map(|row| {
        let valuation = asset_balance::holding_valuation(&ValuationInput {
            current_price: row.current_price,
            shares: row.shares,
            total_purchase_amount: row.total_purchase_amount,
        });
        let profit_loss = valuation.profit_loss.amount?;
        let name = if row.security_name.is_empty() {
            row.security_code.to_string()
        } else {
            asset_balance::normalize_display_name(&row.security_name)
        };
        Some(HoldingPnl {
            code: row.security_code.to_string(),
            name,
            href: asset_balance::holding_stock_href(row.security_code.as_ref()),
            profit_loss,
            rate: valuation.profit_loss.rate,
        })
    });
    let fund_rows = funds
        .iter()
        .filter(|row| shared::price::available(row.base_price).is_some())
        .map(|row| HoldingPnl {
            code: String::new(),
            name: asset_balance::normalize_display_name(&row.fund_name),
            href: urls::fund_holding_href(&row.id),
            profit_loss: row.profit_loss,
            rate: asset_balance::profit_rate(row.profit_loss, row.total_purchase_amount),
        });
    stock_rows.chain(fund_rows).collect()
}

/// 含み益の大きい順に `gain_limit` 件、含み損の大きい順に `loss_limit` 件を選ぶ。
/// 同額は名前で安定させる
pub(crate) fn pnl_extremes(
    holdings: &[HoldingPnl],
    gain_limit: usize,
    loss_limit: usize,
) -> (Vec<HoldingPnl>, Vec<HoldingPnl>) {
    let by_amount_desc = |a: &HoldingPnl, b: &HoldingPnl| {
        b.profit_loss
            .cmp(&a.profit_loss)
            .then_with(|| a.name.cmp(&b.name))
    };
    let mut gains: Vec<&HoldingPnl> = holdings
        .iter()
        .filter(|h| h.profit_loss > Decimal::ZERO)
        .collect();
    gains.sort_by(|a, b| by_amount_desc(a, b));
    let mut losses: Vec<&HoldingPnl> = holdings
        .iter()
        .filter(|h| h.profit_loss < Decimal::ZERO)
        .collect();
    // 損は絶対額が大きい(= 値が小さい)順
    losses.sort_by(|a, b| {
        a.profit_loss
            .cmp(&b.profit_loss)
            .then_with(|| a.name.cmp(&b.name))
    });
    (
        gains.into_iter().take(gain_limit).cloned().collect(),
        losses.into_iter().take(loss_limit).cloned().collect(),
    )
}

#[cfg(test)]
mod tests;
