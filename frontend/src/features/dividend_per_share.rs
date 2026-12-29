//! `/api/v1/dividend-per-share-estimates` のバッチ取得。

use leptos::either::Either;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use serde::Deserialize;
use shared::dividend_per_share::DividendPerShareBatchRequest;
use shared::normalize;
use shared::value::{Account, SecurityCode};
use std::collections::HashMap;
use std::future::Future;
use std::task::Poll;

use crate::api::dto::{AssetBalance, Dividend, FundBalance};
use crate::api::{ApiClient, ApiError};
use crate::csv_input;
use crate::features::asset_balance::{KpiHolding, PortfolioKpi};
use crate::support::pagination;
use crate::ui::{badge, labels};

const DIVIDEND_RETRY_DELAY_MS: u32 = 15_000;
const DIVIDEND_BATCH_PATH: &str = "/api/v1/dividend-per-share-estimates";
const DIVIDEND_BATCH_SIZE: usize = 100;
const DIVIDEND_CODES_PER_MINUTE: usize = 4;

#[derive(Clone, Debug, Default)]
pub(crate) struct DividendMaps {
    pub per_share: HashMap<String, f64>,
    pub interim_per_share: HashMap<String, f64>,
    pub final_per_share: HashMap<String, f64>,
    pub fund_distributions: FundDistributions,
    pub status: HashMap<String, String>,
    /// 推定の応答を1度でも受けたか。未応答の空と応答後の欠測を区別する
    pub responded: bool,
    pub stock_failed: bool,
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

pub(crate) fn filtered_fund_distributions<'a>(
    holdings: impl IntoIterator<Item = (&'a str, &'a str)>,
    maps: &DividendMaps,
) -> Decimal {
    self::fund_distributions_by_holding(holdings, maps).sum()
}

pub(crate) fn fund_distributions_by_holding<'a>(
    holdings: impl IntoIterator<Item = (&'a str, &'a str)>,
    maps: &DividendMaps,
) -> impl Iterator<Item = Decimal> {
    let mut seen = std::collections::HashSet::new();
    holdings.into_iter().map(move |(name, account)| {
        self::fund_distribution_keys_for_holding(name, account)
            .filter_map(|key| maps.fund_distributions.by_account.get_key_value(&key))
            .filter_map(|(key, value)| seen.insert(key).then_some(value))
            .sum()
    })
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
    funds: &[FundBalance],
    maps: &DividendMaps,
) -> PortfolioKpi {
    let mut kpi =
        crate::features::asset_balance::calculate_portfolio_kpi(holdings, &maps.per_share);
    let distributions = self::filtered_fund_distributions(
        funds
            .iter()
            .map(|row| (row.fund_name.as_str(), row.account.as_str())),
        maps,
    );
    kpi.total_annual_dividends =
        self::combine_annual_forecast(kpi.total_annual_dividends, distributions);
    kpi
}

pub(crate) fn dividend_pending_max_retries(unique_count: usize) -> u32 {
    // 次の cron が動くまでの最大1分を処理時間に加える。
    let minutes = unique_count.div_ceil(self::DIVIDEND_CODES_PER_MINUTE) + 1;
    u32::try_from(minutes)
        .unwrap_or(u32::MAX)
        .saturating_mul(60_000 / self::DIVIDEND_RETRY_DELAY_MS)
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
        if item.status.as_deref() == Some("zero") {
            maps.per_share.insert(item.security_code.clone(), 0.0);
        } else if let Some(per_share) = item.dividend_per_share
            && match item.status.as_deref() {
                Some("ok") => per_share > 0.0,
                Some("error") => per_share >= 0.0,
                _ => false,
            }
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
    remaining: u32,
}

impl DividendPollBudget {
    pub(crate) fn new(code_count: usize) -> Self {
        Self {
            remaining: self::dividend_pending_max_retries(code_count),
        }
    }

    pub(crate) const fn finish_batch(&mut self, has_pending: bool) -> bool {
        if !has_pending || self.remaining == 0 {
            return true;
        }
        self.remaining -= 1;
        false
    }
}

pub(crate) async fn wait_dividend_retry() {
    gloo_timers::future::TimeoutFuture::new(self::DIVIDEND_RETRY_DELAY_MS).await;
}

pub(crate) struct DividendPollResult {
    pub fund_distributions: FundDistributions,
    pub stock_received: bool,
    pub failed: bool,
}

pub(crate) async fn poll_dividends(
    codes: &[String],
    is_current: impl Fn() -> bool,
    on_batch: impl FnMut(DividendMaps),
) -> Result<Option<DividendPollResult>, ApiError> {
    self::poll_dividends_with(
        codes,
        &is_current,
        on_batch,
        self::fetch_fund_distributions(),
        || {
            self::fetch_dividend_batch(codes, |request| async {
                if !is_current() {
                    return Err(ApiError::Cancelled);
                }
                self::post_dividend_batch(request).await
            })
        },
        self::wait_dividend_retry,
    )
    .await
}

async fn poll_dividends_with<Batch, Wait>(
    codes: &[String],
    is_current: impl Fn() -> bool,
    mut on_batch: impl FnMut(DividendMaps),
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
    let mut stock_complete = codes.is_empty();
    while let Some(result) = next_batch {
        if !is_current() {
            return Ok(None);
        }
        match result {
            Ok(batch) => {
                let (mut maps, has_pending) = self::dividend_maps_from_batch(&batch);
                maps.fund_distributions.clone_from(&fund_distributions);
                on_batch(maps);
                stock_received = true;
                if budget.finish_batch(has_pending) {
                    stock_complete = !has_pending;
                    break;
                }
            }
            Err(error) if error.is_unauthorized() => return Err(error),
            Err(_) => break,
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
        failed: fund_failed || !stock_complete,
    }))
}

/// 本番の HTTP 実行。実ネットワーク境界のため mutation 評価は除外する
pub(crate) async fn post_dividend_batch(
    request: DividendPerShareBatchRequest,
) -> Result<DividendBatchResponse, ApiError> {
    ApiClient::default_client()
        .post_json::<DividendPerShareBatchRequest, DividendBatchResponse>(
            self::DIVIDEND_BATCH_PATH,
            &request,
        )
        .await
}

pub(crate) async fn fetch_dividend_batch<F, Fut>(
    codes: &[String],
    mut post_json: F,
) -> Result<DividendBatchResponse, ApiError>
where
    F: FnMut(DividendPerShareBatchRequest) -> Fut,
    Fut: std::future::Future<Output = Result<DividendBatchResponse, ApiError>>,
{
    let mut items = Vec::with_capacity(codes.len());
    for chunk in codes.chunks(self::DIVIDEND_BATCH_SIZE) {
        let batch = post_json(DividendPerShareBatchRequest {
            security_codes: chunk.iter().cloned().map(SecurityCode::from_raw).collect(),
        })
        .await?;
        items.extend(batch.items);
    }
    Ok(DividendBatchResponse { items })
}

#[cfg(test)]
mod tests;
