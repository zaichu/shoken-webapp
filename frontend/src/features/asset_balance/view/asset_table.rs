use super::asset_columns;
use super::day_change::day_change_cell;
use super::detail_row::{self, DetailRow};
use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::holdings::{HoldingDividend, HoldingRow, HoldingView};
use crate::features::asset_balance::model;
use crate::features::asset_balance::model::ValuationInput;
use crate::features::asset_balance::portfolio::{SortKey, SortOrder};
use crate::ui::amount::{AmountKind, CopyAmount, PnlPair};
use crate::ui::asset_balance::AssetMarker;
use crate::ui::badge::AccountBadge;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::security_link::{TableNameLink, TableSecurityCode};
use crate::ui::summary::SummaryTone;
use leptos::prelude::*;

#[component]
pub(super) fn AssetHoldingsTable(
    rows: Memo<Vec<HoldingRow>>,
    all: Memo<Vec<HoldingRow>>,
    selected: RwSignal<Option<HoldingView>>,
    /// 見出しに出している代表の基準日("YYYY-MM-DD")。違う行だけ日付を出す
    price_date_rep: Option<String>,
    sort_key: RwSignal<SortKey>,
    sort_order: RwSignal<SortOrder>,
) -> impl IntoView {
    let filtered = Memo::new(move |_| rows.with(Vec::len) < all.with(Vec::len));
    let sizing_date = price_date_rep.clone();
    let sizing = move || {
        if !filtered.get() {
            return None;
        }
        Some(all.with(|all| {
            let decimals = asset_columns::stock_table_decimals(all);
            let outliers = asset_columns::stock_date_outliers(all, sizing_date.as_deref());
            let rate_sizer = rate_width(all);
            view! {
                <tfoot aria-hidden="true" class="collapse print:hidden">
                    {all.iter().zip(outliers).map(|(row, outlier)| view! {
                        <tr>
                            <td class="col-text">{row.view.code.clone()}</td>
                            <td></td>
                            {holding_values(row, outlier, decimals, rate_sizer.clone())}
                        </tr>
                    }).collect_view()}
                </tfoot>
            }
        }))
    };
    let body = move || {
        let rows = rows.get();
        let date_outliers = asset_columns::stock_date_outliers(&rows, price_date_rep.as_deref());
        let (average_price_decimals, current_price_decimals, dividend_decimals) =
            asset_columns::stock_table_decimals(&rows);
        let rate_sizer = rate_width(&rows);
        rows.into_iter()
            .zip(date_outliers)
            .map(|(row, is_outlier)| {
                view! {
                    <AssetHoldingRow
                        row=row
                        is_outlier=is_outlier
                        average_price_decimals=average_price_decimals
                        current_price_decimals=current_price_decimals
                        dividend_decimals=dividend_decimals
                        rate_sizer=rate_sizer.clone()
                        selected=selected
                    />
                }
            })
            .collect_view()
    };
    view! {
        <div data-testid="asset-holdings-table">
            <table class="asset-table">
                <thead>
                    {asset_columns::stock_table_head(sort_key, sort_order)}
                </thead>
                <tbody>{body}</tbody>
                {sizing}
            </table>
        </div>
    }
}

#[component]
fn AssetHoldingRow(
    row: HoldingRow,
    is_outlier: bool,
    average_price_decimals: u32,
    current_price_decimals: u32,
    dividend_decimals: u32,
    rate_sizer: String,
    selected: RwSignal<Option<HoldingView>>,
) -> impl IntoView {
    let open_row = row.view.clone();
    let href = Some(holdings::holding_stock_href(&row.view.code));
    view! {
        <DetailRow on_open=move || selected.set(Some(open_row.clone()))>
            <td class="col-text">
                <TableSecurityCode code=row.view.code.clone() />
            </td>
            <td class="asset-name-cell asset-name-cell-narrow col-text" title=row.view.name.clone()>
                <TableNameLink href=href name=row.view.name.clone() />
            </td>
            {holding_values(&row, is_outlier, (average_price_decimals, current_price_decimals, dividend_decimals), rate_sizer)}
        </DetailRow>
    }
}

fn rate_width(rows: &[HoldingRow]) -> String {
    balance_format::longest_valuation_rate_text(rows.iter().map(|row| {
        model::holding_valuation(&ValuationInput::from(&row.view))
            .profit_loss
            .rate
    }))
}

fn holding_values(
    row: &HoldingRow,
    is_outlier: bool,
    (average_price_decimals, current_price_decimals, dividend_decimals): (u32, u32, u32),
    rate_sizer: String,
) -> impl IntoView + use<> {
    let HoldingRow { view, dividend } = row;
    let valuation = model::holding_valuation(&ValuationInput::from(view));
    let market_text = balance_format::format_row_valuation_amount(valuation.market_value);
    let pnl_text = balance_format::format_signed_row_valuation_amount(valuation.profit_loss.amount);
    let pnl_rate_text = balance_format::format_signed_valuation_rate(valuation.profit_loss.rate, 1);
    let pnl_tone = balance_format::valuation_tone(valuation.profit_loss.amount);
    let rate_tone = balance_format::rate_tone(valuation.profit_loss.rate);
    let outlier_date = if is_outlier {
        view.price_as_of.clone()
    } else {
        None
    };
    view! {
        <td class="col-text">
            {view.account.clone().map_or_else(
                || view! { <AssetMarker text=labels::unavailable_text(labels::UnavailableKind::Unassigned).to_string() soft=true /> }.into_any(),
                |account| {
                    view! { <AccountBadge label=account /> }.into_any()
                },
            )}
        </td>
        <td class="col-num text-text-soft">
            {labels::stock_shares_label(
                &shared::format::format_number(view.shares, 2),
            )}
        </td>
        <td class="col-num text-text-soft asset-tier-wider">
            <CopyAmount row=true label=labels::AVERAGE_PRICE yen=view.average_price text=format::format_price(view.average_price, average_price_decimals) />
        </td>
        <td class="col-num text-text-soft">
            <CopyAmount row=true label=labels::CURRENT_PRICE yen=shared::price::available(view.current_price) text=format::format_optional_price(shared::price::available(view.current_price), current_price_decimals) />
        </td>
        <td class="col-num">
            {day_change_cell(view.day_change, outlier_date)}
        </td>
        <td class="col-num font-bold text-text-deep"><CopyAmount row=true label=labels::MARKET_VALUE yen=valuation.market_value text=market_text /></td>
        <td class="col-num">
            {if valuation.profit_loss.amount.is_some() {
                view! {
                    <PnlPair row=true yen=valuation.profit_loss.amount.map(shared::price::yen)
                        amount=pnl_text
                        amount_tone=pnl_tone
                        rate=valuation.profit_loss.rate.map_or_default(|_| pnl_rate_text.clone())
                        rate_tone=rate_tone
                        bold=true
                        small_rate=true
                        rate_sizer=rate_sizer
                    />
                }
                    .into_any()
            } else {
                view! { {labels::MISSING} }.into_any()
            }}
        </td>
        <td class="col-num asset-tier-wider">
            {dividend_cell(
                dividend, labels::PER_SHARE_DIVIDEND, dividend.per_share.and_then(format::f64_to_decimal),
                holdings::format_dividend_per_share(dividend, dividend_decimals),
                balance_format::rate_tone(dividend.per_share),
            )}
        </td>
        <td class="col-num">
            {dividend_cell(
                dividend, labels::ANNUAL_EXPECTED_DIVIDEND, dividend.annual.and_then(format::f64_to_decimal),
                holdings::format_dividend_annual(dividend),
                balance_format::valuation_tone(
                    dividend.annual.and_then(format::f64_to_decimal),
                ),
            )}
        </td>
        <td class="col-num">
            {dividend_cell(
                dividend, labels::ACQUISITION_YIELD, None,
                holdings::format_dividend_yield(dividend),
                balance_format::rate_tone(dividend.yield_value),
            )}
            {detail_row::detail_hint()}
        </td>
    }
}

fn dividend_cell(
    dividend: &HoldingDividend,
    label: &'static str,
    yen: Option<rust_decimal::Decimal>,
    text: String,
    tone: SummaryTone,
) -> AnyView {
    holdings::dividend_marker_text(dividend).map_or_else(
        || {
            view! { <CopyAmount row=true label yen kind=AmountKind::Delta text=text tone=tone /> }
                .into_any()
        },
        |marker| view! { <AssetMarker text=marker.to_string() /> }.into_any(),
    )
}
