//! `/api/v1/dividend-per-share-estimates` のバッチ取得。
//! 資産管理ページと取引明細の配当タブで共有するため切り出した。

use leptos::either::Either;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use serde::Deserialize;
use shared::dividend_per_share::DividendPerShareBatchRequest;
use shared::normalize;
use shared::value::{Account, SecurityCode};
use std::collections::HashMap;
use std::future::Future;
use std::ops::ControlFlow;
use std::task::Poll;

use crate::api::dto::AssetBalance;
use crate::api::dto::Dividend;
use crate::api::{ApiClient, ApiError};
use crate::csv_input;
use crate::features::asset_balance::{KpiHolding, PortfolioKpi};
use crate::support::pagination;
use crate::ui::{badge, labels};

pub(crate) const DIVIDEND_RETRY_DELAY_MS: u32 = 15_000;
pub(crate) const DIVIDEND_NETWORK_MAX_RETRIES: u32 = 3;
const DIVIDEND_BATCH_PATH: &str = "/api/v1/dividend-per-share-estimates";
const DIVIDEND_PENDING_MAX_RETRIES: u32 = 100;
const DIVIDEND_BASE_RETRIES: u32 = 3;
const DIVIDEND_MILLIS_PER_CODE: u64 = 12_000;

#[derive(Clone, Debug, Default)]
pub(crate) struct DividendMaps {
    pub per_share: HashMap<String, f64>,
    pub interim_per_share: HashMap<String, f64>,
    pub final_per_share: HashMap<String, f64>,
    pub fund_distributions: FundDistributions,
    pub status: HashMap<String, String>,
    /// 推定の応答を1度でも受けたか。未応答の空と応答後の欠測を区別する
    pub responded: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FundDistributions {
    pub total: Decimal,
    pub by_account: HashMap<(String, Account), Decimal>,
}

pub(crate) fn account_name(raw: &str) -> String {
    let normalized = normalize::normalize_display_name(raw.trim()).to_uppercase();
    badge::account_display_name(&normalized).to_string()
}

// 明細の口座区分を残し、保有側から照合するときだけまとめ表記も候補にする。
pub(crate) fn grouped_dividend_account(holding: &str) -> Option<&'static str> {
    match holding {
        labels::ACCOUNT_SPECIFIC | labels::ACCOUNT_GENERAL => {
            Some(labels::ACCOUNT_SPECIFIC_GENERAL)
        }
        labels::ACCOUNT_NISA_GROWTH | labels::ACCOUNT_NISA_TSUMITATE => {
            Some(csv_input::ACCOUNT_NISA_SHORT)
        }
        _ => None,
    }
}

pub(crate) fn fund_distribution_key(name: &str, account: &str) -> Option<(String, Account)> {
    let account = Account::try_from(self::account_name(account)).ok()?;
    Some((normalize::normalize_display_name(name.trim()), account))
}

pub(crate) fn fund_distribution_keys_for_holding(
    name: &str,
    account: &str,
) -> impl Iterator<Item = (String, Account)> {
    let exact = self::fund_distribution_key(name, account);
    let grouped = exact.as_ref().and_then(|(name, account)| {
        let group = self::grouped_dividend_account(account.as_str())?;
        Some((name.clone(), Account::try_from(group).ok()?))
    });
    exact.into_iter().chain(grouped)
}

fn fund_distributions(rows: &[Dividend], from: &str, to: &str) -> FundDistributions {
    let mut by_account = HashMap::new();
    let mut unassigned = Decimal::ZERO;
    for row in rows {
        if row.product.trim() != labels::MUTUAL_FUND
            || !(from..=to).contains(&row.settlement_date.as_str())
        {
            continue;
        }
        if let Some(key) = self::fund_distribution_key(&row.security_name, row.account.as_str()) {
            *by_account.entry(key).or_default() += row.dividends_before_tax;
        } else {
            unassigned += row.dividends_before_tax;
        }
    }
    FundDistributions {
        total: by_account.values().copied().sum::<Decimal>() + unassigned,
        by_account,
    }
}

pub(crate) fn combine_annual_forecast(stocks: Option<f64>, funds: Decimal) -> Option<f64> {
    funds
        .to_f64()
        .filter(|amount| *amount != 0.0)
        .map_or(stocks, |funds| Some(stocks.unwrap_or_default() + funds))
}

pub(crate) async fn fetch_fund_distributions() -> Result<FundDistributions, ApiError> {
    let jst = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(
        js_sys::Date::now() + 9.0 * 60.0 * 60.0 * 1_000.0,
    ));
    let year = jst.get_utc_full_year();
    let month = jst.get_utc_month() + 1;
    let day = jst.get_utc_date();
    let prior_day = if month == 2 { day.min(28) } else { day };
    let from = format!("{:04}-{month:02}-{prior_day:02}", year - 1);
    let to = format!("{year:04}-{month:02}-{day:02}");
    let page = pagination::fetch_all_pages_filtered::<Dividend>(
        &[
            ("date_from", &from),
            ("date_to", &to),
            ("product", labels::MUTUAL_FUND),
        ],
        pagination::LIST_MAX_PAGES,
        false,
    )
    .await?;
    if page.truncated {
        return Err(ApiError::Parse);
    }
    Ok(self::fund_distributions(&page.rows, &from, &to))
}

pub(crate) fn fund_distribution_for(name: &str, account: &str, maps: &DividendMaps) -> Option<f64> {
    self::fund_distribution_keys_for_holding(name, account)
        .filter_map(|key| maps.fund_distributions.by_account.get(&key))
        .sum::<Decimal>()
        .to_f64()
        .filter(|amount| *amount != 0.0)
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct DividendEstimateItem {
    #[serde(default)]
    pub security_code: String,
    #[serde(default)]
    pub dividend_per_share: Option<f64>,
    #[serde(default)]
    pub interim_dividend_per_share: Option<f64>,
    #[serde(default)]
    pub final_dividend_per_share: Option<f64>,
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct DividendBatchResponse {
    #[serde(default)]
    pub items: Vec<DividendEstimateItem>,
}

pub(crate) fn unique_sorted_codes(codes: &[String]) -> Vec<String> {
    let mut unique: Vec<String> = codes.to_vec();
    unique.sort();
    unique.dedup();
    unique
}

pub(crate) fn sorted_codes(rows: &[AssetBalance]) -> Vec<String> {
    unique_sorted_codes(
        &rows
            .iter()
            .map(|row| row.security_code.to_string())
            .collect::<Vec<_>>(),
    )
}

pub(crate) fn portfolio_kpi_with_forecast(
    holdings: &[KpiHolding],
    maps: &DividendMaps,
) -> PortfolioKpi {
    let mut kpi =
        crate::features::asset_balance::calculate_portfolio_kpi(holdings, &maps.per_share);
    kpi.total_annual_dividends =
        self::combine_annual_forecast(kpi.total_annual_dividends, maps.fund_distributions.total);
    kpi
}

pub(crate) fn dividend_pending_max_retries(unique_count: usize) -> u32 {
    let windows = (unique_count as u64)
        .saturating_mul(DIVIDEND_MILLIS_PER_CODE)
        .div_ceil(u64::from(DIVIDEND_RETRY_DELAY_MS));
    let dynamic = windows.saturating_add(u64::from(DIVIDEND_BASE_RETRIES));
    DIVIDEND_BASE_RETRIES.max(
        u32::try_from(dynamic.min(u64::from(DIVIDEND_PENDING_MAX_RETRIES))).unwrap_or(u32::MAX),
    )
}

pub(crate) fn dividend_maps_from_batch(batch: &DividendBatchResponse) -> (DividendMaps, bool) {
    let mut maps = DividendMaps {
        responded: true,
        ..DividendMaps::default()
    };
    let mut has_pending = false;
    for item in &batch.items {
        if let Some(status) = &item.status {
            maps.status
                .insert(item.security_code.clone(), status.clone());
            if status == "pending" {
                has_pending = true;
            }
        }
        if item.status.as_deref() == Some("ok")
            && let Some(per_share) = item.dividend_per_share
            && per_share > 0.0
        {
            maps.per_share.insert(item.security_code.clone(), per_share);
        }
        if let Some(interim) = item.interim_dividend_per_share
            && interim >= 0.0
        {
            maps.interim_per_share
                .insert(item.security_code.clone(), interim);
        }
        if let Some(final_) = item.final_dividend_per_share
            && final_ >= 0.0
        {
            maps.final_per_share
                .insert(item.security_code.clone(), final_);
        }
    }
    (maps, has_pending)
}

pub(crate) struct DividendPollBudget {
    pending_used: u32,
    network_used: u32,
    max_pending: u32,
}

impl DividendPollBudget {
    pub(crate) fn new(code_count: usize) -> Self {
        Self {
            pending_used: 0,
            network_used: 0,
            max_pending: dividend_pending_max_retries(code_count),
        }
    }

    pub(crate) const fn finish_batch(&mut self, has_pending: bool) -> bool {
        if !has_pending || self.pending_used >= self.max_pending {
            return true;
        }
        self.pending_used += 1;
        false
    }

    pub(crate) const fn finish_network_error(&mut self) -> bool {
        if self.network_used >= DIVIDEND_NETWORK_MAX_RETRIES {
            return true;
        }
        self.network_used += 1;
        false
    }
}

pub(crate) async fn wait_dividend_retry() {
    gloo_timers::future::TimeoutFuture::new(DIVIDEND_RETRY_DELAY_MS).await;
}

pub(crate) struct DividendPollResult {
    pub fund_distributions: FundDistributions,
    pub stock_received: bool,
    pub failed: bool,
}

pub(crate) async fn poll_dividends(
    codes: &[String],
    is_current: impl Fn() -> bool,
    on_fund: impl FnOnce(&FundDistributions),
    on_batch: impl FnMut(DividendMaps) -> ControlFlow<(), bool>,
) -> Result<Option<DividendPollResult>, ApiError> {
    poll_dividends_with(
        codes,
        is_current,
        on_fund,
        on_batch,
        fetch_fund_distributions(),
        || fetch_dividend_batch(codes, post_dividend_batch),
        wait_dividend_retry,
    )
    .await
}

async fn poll_dividends_with<Batch, Wait>(
    codes: &[String],
    is_current: impl Fn() -> bool,
    on_fund: impl FnOnce(&FundDistributions),
    mut on_batch: impl FnMut(DividendMaps) -> ControlFlow<(), bool>,
    fetch_fund: impl Future<Output = Result<FundDistributions, ApiError>>,
    mut fetch_batch: impl FnMut() -> Batch,
    mut wait: impl FnMut() -> Wait,
) -> Result<Option<DividendPollResult>, ApiError>
where
    Batch: Future<Output = Result<DividendBatchResponse, ApiError>>,
    Wait: Future<Output = ()>,
{
    let mut budget = DividendPollBudget::new(codes.len());
    if !is_current() {
        return Ok(None);
    }
    let (fund_result, mut next_batch) = if codes.is_empty() {
        (fetch_fund.await, None)
    } else {
        let mut fund = std::pin::pin!(fetch_fund);
        let mut stock = std::pin::pin!(fetch_batch());
        // 401 ならもう片方の応答を待たずに中断する。
        let first = std::future::poll_fn(|cx| {
            if let Poll::Ready(result) = fund.as_mut().poll(cx) {
                return Poll::Ready(Either::Left(result));
            }
            stock.as_mut().poll(cx).map(Either::Right)
        })
        .await;
        if !is_current() {
            return Ok(None);
        }
        match first {
            Either::Left(Err(error)) | Either::Right(Err(error)) if error.is_unauthorized() => {
                return Err(error);
            }
            Either::Left(result) => (result, Some(stock.await)),
            Either::Right(result) => (fund.await, Some(result)),
        }
    };
    if !is_current() {
        return Ok(None);
    }
    let (fund_failed, fund_distributions) = match fund_result {
        Ok(distributions) => (false, distributions),
        Err(error) if error.is_unauthorized() => return Err(error),
        Err(_) => (true, FundDistributions::default()),
    };
    let mut stock_received = false;
    on_fund(&fund_distributions);
    while let Some(result) = next_batch {
        if !is_current() {
            return Ok(None);
        }
        match result {
            Ok(batch) => {
                let (mut maps, has_pending) = dividend_maps_from_batch(&batch);
                maps.fund_distributions.clone_from(&fund_distributions);
                let ControlFlow::Continue(published) = on_batch(maps) else {
                    return Ok(None);
                };
                stock_received |= published;
                if budget.finish_batch(has_pending) {
                    break;
                }
            }
            Err(error) => {
                if error.is_unauthorized() {
                    return Err(error);
                }
                if budget.finish_network_error() {
                    break;
                }
            }
        }
        wait().await;
        if !is_current() {
            return Ok(None);
        }
        next_batch = Some(fetch_batch().await);
    }
    Ok(Some(DividendPollResult {
        fund_distributions,
        stock_received,
        failed: dividend_poll_failed(fund_failed, codes.is_empty(), stock_received),
    }))
}

const fn dividend_poll_failed(fund_failed: bool, codes_empty: bool, stock_received: bool) -> bool {
    fund_failed || (!codes_empty && !stock_received)
}

/// 本番の HTTP 実行。実ネットワーク境界のため mutation 評価は除外する
pub(crate) async fn post_dividend_batch(
    request: DividendPerShareBatchRequest,
) -> Result<DividendBatchResponse, ApiError> {
    ApiClient::default_client()
        .post_json::<DividendPerShareBatchRequest, DividendBatchResponse>(
            DIVIDEND_BATCH_PATH,
            &request,
        )
        .await
}

pub(crate) async fn fetch_dividend_batch<F, Fut>(
    codes: &[String],
    post_json: F,
) -> Result<DividendBatchResponse, ApiError>
where
    F: FnOnce(DividendPerShareBatchRequest) -> Fut,
    Fut: std::future::Future<Output = Result<DividendBatchResponse, ApiError>>,
{
    post_json(DividendPerShareBatchRequest {
        security_codes: codes.iter().cloned().map(SecurityCode::from_raw).collect(),
    })
    .await
}

#[cfg(test)]
mod tests;
