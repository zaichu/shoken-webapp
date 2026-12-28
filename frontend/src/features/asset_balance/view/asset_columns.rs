use super::sort_header::{sort_header, sort_header_titled};
use crate::api::dto::FundPriceSource;
use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::fund::{FundSortKey, FundView};
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::holdings::{HoldingDividend, HoldingRow, HoldingView};
use crate::features::asset_balance::model;
use crate::features::asset_balance::model::ValuationInput;
use crate::features::asset_balance::portfolio;
use crate::features::asset_balance::portfolio::{SortKey, SortOrder};
use crate::features::dividend_per_share::DividendMaps;
use crate::ui::amount::{Amount, AmountKind};
use crate::ui::asset_balance::DayChangeNote;
use crate::ui::detail_dialog::{DetailCell, ToneText};
use crate::ui::format;
use crate::ui::labels;
use crate::ui::summary;
use crate::ui::summary::SummaryTone;
use crate::urls;
use leptos::prelude::*;
use rust_decimal::Decimal;

pub(crate) fn stock_table_decimals(rows: &[HoldingRow]) -> (u32, u32, u32) {
    let average_price_decimals =
        format::price_decimals(rows.iter().map(|row| row.view.average_price));
    let current_price_decimals = format::price_decimals(
        rows.iter()
            .filter_map(|row| shared::price::available(row.view.current_price)),
    );
    let dividend_decimals =
        format::unit_price_decimals(rows.iter().filter_map(|row| row.dividend.per_share));
    (
        average_price_decimals,
        current_price_decimals,
        dividend_decimals,
    )
}

pub(crate) fn stock_date_outliers(rows: &[HoldingRow], price_date_rep: Option<&str>) -> Vec<bool> {
    balance_format::price_date_outliers(
        &rows
            .iter()
            .map(|row| row.view.price_as_of.clone())
            .collect::<Vec<_>>(),
        price_date_rep,
    )
}

pub(crate) fn mark_stock_date_outliers(rows: &mut [UnifiedRow], rep: Option<&str>) {
    for row in rows {
        row.date_outlier = balance_format::price_date_is_outlier(row.price_as_of.as_deref(), rep);
    }
}

pub(crate) fn fund_base_price_decimals(views: &[FundView]) -> u32 {
    format::price_decimals(views.iter().filter_map(|view| view.base_price))
}

pub(crate) fn merged_dividend_decimals(rows: &[UnifiedRow]) -> u32 {
    format::unit_price_decimals(
        rows.iter()
            .filter_map(|row| row.dividend.as_ref()?.per_share),
    )
}

pub(crate) fn stock_table_head(
    sort_key: RwSignal<SortKey>,
    sort_order: RwSignal<SortOrder>,
) -> impl IntoView {
    view! {
        <tr>
            <th scope="col" class="col-text">{labels::CODE_COLUMN}</th>
            <th scope="col" class="col-text">{labels::SECURITY_NAME}</th>
            <th scope="col" class="col-text">{labels::ACCOUNT}</th>
            <th scope="col" class="col-num">{labels::QUANTITY}</th>
            <th scope="col" class="col-num asset-tier-wider">{labels::AVERAGE_PRICE}</th>
            <th scope="col" class="col-num">{labels::STOCK_PRICE}</th>
            <th scope="col" class="col-num">
                {labels::DAY_CHANGE}
                <br />
                {labels::PER_SHARE_UNIT}
            </th>
            {sort_header(labels::MARKET_VALUE, SortKey::MarketValue, sort_key, sort_order)}
            {sort_header(
                labels::VALUATION_PROFIT_LOSS,
                SortKey::ProfitLoss,
                sort_key,
                sort_order,
            )}
            <th scope="col" class="col-num asset-tier-wider">{labels::PER_SHARE_DIVIDEND}</th>
            {sort_header_titled(
                labels::ANNUAL_DIVIDEND_HEAD,
                Some(labels::TAX_SUB),
                None,
                SortKey::Dividend,
                sort_key,
                sort_order,
            )}
            {sort_header_titled(
                labels::ACQUISITION_YIELD,
                Some(labels::TAX_SUB),
                None,
                SortKey::Yield,
                sort_key,
                sort_order,
            )}
        </tr>
    }
}

pub(crate) fn fund_table_head(
    sort_key: RwSignal<FundSortKey>,
    sort_order: RwSignal<SortOrder>,
) -> impl IntoView {
    view! {
        <tr>
            <th scope="col" class="col-text">{labels::FUND_NAME}</th>
            <th scope="col" class="col-text">{labels::ACCOUNT}</th>
            <th scope="col" class="col-text">{labels::DISTRIBUTION_COURSE}</th>
            {sort_header(labels::FUND_SHARES, FundSortKey::Shares, sort_key, sort_order)}
            {sort_header(labels::BASE_PRICE, FundSortKey::BasePrice, sort_key, sort_order)}
            <th scope="col" class="col-num">
                {labels::DAY_CHANGE}
                <br />
                {labels::PER_10K_UNIT}
            </th>
            {sort_header(labels::MARKET_VALUE, FundSortKey::MarketValue, sort_key, sort_order)}
            {sort_header(
                labels::VALUATION_PROFIT_LOSS,
                FundSortKey::ProfitLoss,
                sort_key,
                sort_order,
            )}
            <th scope="col" class="col-num">
                {labels::ANNUAL_DIVIDEND_HEAD}
                <br />
                {labels::TAX_SUB}
            </th>
        </tr>
    }
}

pub(crate) fn merged_table_head(
    sort_key: RwSignal<FundSortKey>,
    sort_order: RwSignal<SortOrder>,
) -> impl IntoView {
    view! {
        <tr>
            <th scope="col" class="col-text">{labels::CODE_COLUMN}</th>
            <th scope="col" class="col-text">{labels::SECURITY_AND_FUND}</th>
            <th scope="col" class="col-text">{labels::KIND}</th>
            <th scope="col" class="col-text">{labels::ACCOUNT}</th>
            <th scope="col" class="col-text">{labels::DISTRIBUTION_COURSE}</th>
            <th scope="col" class="col-num">{labels::PER_SHARE_DIVIDEND}</th>
            <th scope="col" class="col-num">{labels::DAY_CHANGE_RATE}</th>
            {sort_header(labels::MARKET_VALUE, FundSortKey::MarketValue, sort_key, sort_order)}
            {sort_header(
                labels::VALUATION_PROFIT_LOSS,
                FundSortKey::ProfitLoss,
                sort_key,
                sort_order,
            )}
        </tr>
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct UnifiedRow {
    pub id: Option<String>,
    pub name: String,
    pub kind: &'static str,
    pub sub: String,
    pub code: Option<String>,
    pub account: Option<String>,
    pub course: Option<String>,
    pub quantity: String,
    pub day_change: Option<Decimal>,
    pub day_change_total: Option<Decimal>,
    pub price_as_of: Option<String>,
    pub date_outlier: bool,
    pub nav_pending: bool,
    pub day_change_title: Option<String>,
    pub market: Option<Decimal>,
    pub unrounded_market: Option<Decimal>,
    pub profit: Option<Decimal>,
    pub rate: Option<f64>,
    pub href: Option<String>,
    pub dividend: Option<HoldingDividend>,
    pub fund_annual: Option<f64>,
    pub current_price: Option<Decimal>,
    pub average_price: Option<Decimal>,
    pub purchase: Option<Decimal>,
}

pub(crate) fn unified_from_stock(view: &HoldingView, dividends: &DividendMaps) -> UnifiedRow {
    let valuation = model::holding_valuation(&ValuationInput::from(view));
    UnifiedRow {
        id: view.id.clone(),
        name: view.name.clone(),
        kind: labels::DOMESTIC_STOCK,
        sub: view.code.clone(),
        code: Some(view.code.clone()),
        account: view.account.clone(),
        course: None,
        quantity: labels::stock_shares_label(&shared::format::format_number(view.shares, 2)),
        day_change: view.day_change,
        day_change_total: view.day_change.map(|change| change * view.shares),
        price_as_of: view.price_as_of.clone(),
        date_outlier: false,
        nav_pending: false,
        day_change_title: None,
        market: valuation.market_value,
        unrounded_market: valuation.unrounded_market,
        profit: valuation.profit_loss.amount,
        rate: valuation.profit_loss.rate,
        href: Some(holdings::holding_stock_href(&view.code)),
        dividend: Some(holdings::view_dividend(view, dividends)),
        fund_annual: None,
        current_price: shared::price::available(view.current_price),
        average_price: Some(view.average_price),
        purchase: Some(view.purchase),
    }
}

pub(crate) fn unified_from_fund(view: &FundView, maps: &DividendMaps) -> UnifiedRow {
    let fund_annual =
        crate::features::dividend_per_share::fund_distribution_for(&view.name, &view.account, maps);
    UnifiedRow {
        id: view.id.clone(),
        name: view.name.clone(),
        kind: labels::MUTUAL_FUND,
        sub: view.course.clone().unwrap_or_default(),
        code: None,
        account: Some(view.account.clone()),
        course: view.course.clone(),
        quantity: labels::fund_units_label(&shared::format::format_number(view.shares, 2)),
        day_change: view.view_day_change(),
        day_change_total: view
            .view_day_change()
            .map(|change| change * view.shares / model::FUND_UNITS_PER_BASE_PRICE),
        price_as_of: view.price_as_of.clone(),
        date_outlier: false,
        nav_pending: view.nav_pending(),
        day_change_title: view.day_change_title(),
        market: view.market_value,
        unrounded_market: view.market_value,
        profit: view.profit_loss,
        rate: view.profit_loss_rate,
        href: view.id.as_ref().map(urls::fund_holding_href),
        dividend: None,
        fund_annual,
        current_price: view.base_price,
        average_price: Some(view.average_purchase_price),
        purchase: Some(view.purchase),
    }
}

pub(crate) fn unified_day_change_rate(row: &UnifiedRow) -> Option<f64> {
    if row.nav_pending {
        return None;
    }
    summary::daily_rate(row.unrounded_market, row.day_change_total)
}

pub(crate) fn day_change_rate_cell(rate: Option<f64>, date: Option<String>) -> impl IntoView {
    let tone = balance_format::rate_tone(rate);
    let text = balance_format::format_signed_valuation_rate(rate, 1);
    let date_text = date.map(|date| format::format_price_date(&date));
    view! {
        <Amount
            kind=AmountKind::Delta
            text=text
            tone=tone
            class="font-bold"
        />
        {date_text.map(|date| {
            view! { <DayChangeNote text=format!("({date})") /> }
        })}
    }
}

pub(crate) fn sort_unified(rows: &[UnifiedRow], key: FundSortKey, order: SortOrder) -> Vec<usize> {
    let mut indexed: Vec<usize> = (0..rows.len()).collect();
    let value: fn(&UnifiedRow) -> Option<Decimal> = match key {
        FundSortKey::MarketValue => |row| row.market,
        FundSortKey::ProfitLoss => |row| row.profit,
        FundSortKey::Shares | FundSortKey::BasePrice => return indexed,
    };
    indexed.sort_by(|&a, &b| {
        portfolio::compare_sort_values(
            value(&rows[a]),
            value(&rows[b]),
            Decimal::cmp,
            order,
            rows[a].name.cmp(&rows[b].name),
        )
    });
    indexed
}

pub(crate) fn holding_detail_cells(
    HoldingRow { view, dividend }: &HoldingRow,
) -> (Vec<DetailCell>, Vec<DetailCell>) {
    let valuation = model::holding_valuation(&ValuationInput::from(view));
    let (day_text, day_tone) = (
        balance_format::format_signed_row_valuation_amount(view.day_change),
        balance_format::valuation_tone(view.day_change),
    );
    let current_text = format::format_current_price(view.current_price);
    let average_text = shared::format::format_currency(view.average_price);
    let purchase_text = shared::format::format_currency(view.purchase);
    let shares_text = labels::stock_shares_label(&shared::format::format_number(view.shares, 2));
    let per_share = holdings::format_dividend_per_share(
        dividend,
        format::unit_price_decimals(dividend.per_share.into_iter()),
    );
    let annual = holdings::format_dividend_annual(dividend);
    let yield_text = holdings::format_dividend_yield(dividend);
    let as_of = labels::stock_price_point_value(view.price_as_of.as_deref());
    let left = vec![
        DetailCell::plain(labels::CURRENT_PRICE, current_text).with_sub((day_text, day_tone), None),
        DetailCell::plain(labels::AVERAGE_PRICE, average_text),
        DetailCell::delta(
            labels::ACQUISITION_YIELD,
            (yield_text, balance_format::rate_tone(dividend.yield_value)),
        ),
        DetailCell::delta(
            labels::PER_SHARE_DIVIDEND,
            (per_share, balance_format::rate_tone(dividend.per_share)),
        ),
    ];
    let right = vec![
        DetailCell::plain(labels::QUANTITY, shares_text),
        DetailCell::plain(labels::TOTAL_ACQUISITION, purchase_text),
        self::market_cell(
            valuation.market_value,
            valuation.profit_loss.amount,
            valuation
                .profit_loss
                .rate
                .map(|_| self::signed_rate(valuation.profit_loss.rate)),
        ),
        DetailCell::plain(labels::ANNUAL_EXPECTED_DIVIDEND, annual),
        DetailCell::plain(labels::STOCK_PRICE, as_of),
    ];
    (left, right)
}

pub(crate) fn fund_detail_cells(
    view: &FundView,
    maps: &DividendMaps,
) -> (Vec<DetailCell>, Vec<DetailCell>) {
    let fund_annual =
        crate::features::dividend_per_share::fund_distribution_for(&view.name, &view.account, maps);
    let annual_text =
        fund_annual.map_or_else(|| labels::MISSING.to_string(), format::format_currency);
    let base_text = format::format_optional_price(
        view.base_price,
        format::price_decimals(view.base_price.into_iter()),
    );
    let day_text = if view.nav_pending() {
        labels::PENDING_UPDATE.to_string()
    } else {
        balance_format::format_signed_row_valuation_amount(view.view_day_change())
    };
    let day_tone = balance_format::valuation_tone(view.view_day_change());
    let month_text = if view.nav_pending() && view.price_source == FundPriceSource::Csv {
        labels::PENDING_UPDATE.to_string()
    } else {
        balance_format::format_signed_row_valuation_amount(view.base_price_month_change)
    };
    let month_tone = balance_format::valuation_tone(view.base_price_month_change);
    let average_text = format::format_price(
        view.average_purchase_price,
        format::price_decimals(std::iter::once(view.average_purchase_price)),
    );
    let course_text = view
        .course
        .clone()
        .unwrap_or_else(|| labels::FETCH_UNAVAILABLE.to_string());
    let shares_text = labels::fund_units_label(&shared::format::format_number(view.shares, 2));
    let purchase_text = shared::format::format_currency(view.purchase);
    let as_of = view.price_as_of.clone().map_or_else(
        || labels::FETCH_UNAVAILABLE.to_string(),
        |date| format::format_iso_date(&date),
    );
    let left = vec![
        DetailCell::plain(labels::BASE_PRICE, base_text).with_sub((day_text, day_tone), None),
        DetailCell::delta(labels::BASE_PRICE_MONTH_CHANGE, (month_text, month_tone)),
        DetailCell::plain(labels::AVERAGE_PRICE_PER_10K, average_text),
        DetailCell::plain(labels::DISTRIBUTION_COURSE, course_text),
    ];
    let right = vec![
        DetailCell::plain(labels::FUND_SHARES, shares_text),
        DetailCell::plain(labels::TOTAL_ACQUISITION, purchase_text),
        self::market_cell(
            view.market_value,
            view.profit_loss,
            Some(self::signed_rate(view.profit_loss_rate)),
        ),
        DetailCell::plain(labels::ANNUAL_EXPECTED_DIVIDEND, annual_text),
        DetailCell::plain(labels::BASE_PRICE_AS_OF, as_of),
    ];
    (left, right)
}

pub(crate) fn unified_detail_cells(row: &UnifiedRow) -> (Vec<DetailCell>, Vec<DetailCell>) {
    if row.kind == labels::MUTUAL_FUND {
        unified_fund_detail_cells(row)
    } else {
        unified_stock_detail_cells(row)
    }
}

fn unified_stock_detail_cells(row: &UnifiedRow) -> (Vec<DetailCell>, Vec<DetailCell>) {
    let dividend = row.dividend.as_ref();
    let dividend_text = |format_text: fn(&HoldingDividend) -> String| {
        dividend.map_or_else(|| labels::FETCH_UNAVAILABLE.to_string(), format_text)
    };
    let left = vec![
        unified_price_cell(labels::CURRENT_PRICE, row),
        DetailCell::plain(
            labels::AVERAGE_PRICE,
            currency_or_missing(row.average_price),
        ),
        DetailCell::delta(
            labels::ACQUISITION_YIELD,
            (
                dividend_text(holdings::format_dividend_yield),
                balance_format::rate_tone(dividend.and_then(|dividend| dividend.yield_value)),
            ),
        ),
        DetailCell::delta(
            labels::PER_SHARE_DIVIDEND,
            (
                dividend_text(|dividend| {
                    holdings::format_dividend_per_share(
                        dividend,
                        format::unit_price_decimals(dividend.per_share.into_iter()),
                    )
                }),
                balance_format::rate_tone(dividend.and_then(|dividend| dividend.per_share)),
            ),
        ),
    ];
    let right = vec![
        DetailCell::plain(labels::QUANTITY, row.quantity.clone()),
        DetailCell::plain(labels::TOTAL_ACQUISITION, currency_or_missing(row.purchase)),
        self::market_cell(
            row.market,
            row.profit,
            row.rate.map(|_| self::signed_rate(row.rate)),
        ),
        DetailCell::plain(
            labels::ANNUAL_EXPECTED_DIVIDEND,
            dividend_text(holdings::format_dividend_annual),
        ),
        DetailCell::plain(
            labels::STOCK_PRICE,
            labels::stock_price_point_value(row.price_as_of.as_deref()),
        ),
    ];
    (left, right)
}

fn unified_fund_detail_cells(row: &UnifiedRow) -> (Vec<DetailCell>, Vec<DetailCell>) {
    let course_text = row
        .course
        .clone()
        .unwrap_or_else(|| labels::FETCH_UNAVAILABLE.to_string());
    let as_of = row.price_as_of.as_deref().map_or_else(
        || labels::FETCH_UNAVAILABLE.to_string(),
        format::format_iso_date,
    );
    let left = vec![
        unified_price_cell(labels::BASE_PRICE, row),
        DetailCell::plain(
            labels::AVERAGE_PRICE_PER_10K,
            currency_or_missing(row.average_price),
        ),
        DetailCell::plain(labels::DISTRIBUTION_COURSE, course_text),
    ];
    let right = vec![
        DetailCell::plain(labels::FUND_SHARES, row.quantity.clone()),
        DetailCell::plain(labels::TOTAL_ACQUISITION, currency_or_missing(row.purchase)),
        self::market_cell(
            row.market,
            row.profit,
            row.rate.map(|_| self::signed_rate(row.rate)),
        ),
        DetailCell::plain(
            labels::ANNUAL_EXPECTED_DIVIDEND,
            row.fund_annual
                .map_or_else(|| labels::MISSING.to_string(), format::format_currency),
        ),
        DetailCell::plain(labels::BASE_PRICE_AS_OF, as_of),
    ];
    (left, right)
}

fn currency_or_missing(value: Option<Decimal>) -> String {
    value.map_or_else(
        || labels::MISSING.to_string(),
        shared::format::format_currency,
    )
}

fn signed_rate(rate: Option<f64>) -> ToneText {
    (
        balance_format::format_signed_valuation_rate(rate, 1),
        balance_format::rate_tone(rate),
    )
}

fn unified_price_cell(label: &'static str, row: &UnifiedRow) -> DetailCell {
    let day_change = if row.nav_pending {
        (labels::PENDING_UPDATE.to_string(), SummaryTone::Neutral)
    } else {
        self::signed_rate(unified_day_change_rate(row))
    };
    DetailCell::plain(label, currency_or_missing(row.current_price)).with_sub(day_change, None)
}

/// 評価額。損益が出せないときは損益も率も添えない
fn market_cell(
    market: Option<Decimal>,
    profit: Option<Decimal>,
    rate: Option<ToneText>,
) -> DetailCell {
    let cell = DetailCell::plain(
        labels::MARKET_VALUE,
        balance_format::format_row_valuation_amount(market),
    );
    if profit.is_none() {
        return cell;
    }
    cell.strong().with_sub(
        (
            balance_format::format_signed_row_valuation_amount(profit),
            balance_format::valuation_tone(profit),
        ),
        rate,
    )
}
