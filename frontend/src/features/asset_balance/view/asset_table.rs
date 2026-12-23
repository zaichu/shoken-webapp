use super::asset_columns;
use super::day_change::day_change_cell;
use super::detail_row::{self, DetailRow};
use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::holdings::{HoldingDividend, HoldingView};
use crate::features::asset_balance::model;
use crate::features::asset_balance::model::ValuationInput;
use crate::features::asset_balance::portfolio::{SortKey, SortOrder};
use crate::features::dividend_per_share::DividendMaps;
use crate::ui::amount::{Amount, AmountKind, PnlPair};
use crate::ui::asset_balance::AssetMarker;
use crate::ui::badge::AccountBadge;
use crate::ui::detail_dialog::DetailDialog;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::security_link::{TableNameLink, TableSecurityCode};
use crate::ui::summary::SummaryTone;
use leptos::prelude::*;

#[component]
pub fn AssetHoldingsTable(
    views: Vec<HoldingView>,
    /// 見出しに出している代表の基準日("YYYY-MM-DD")。違う行だけ日付を出す
    #[expect(
        clippy::needless_pass_by_value,
        reason = "Leptos component props are owned by the view"
    )]
    price_date_rep: Option<String>,
    dividends: RwSignal<DividendMaps>,
    sort_key: RwSignal<SortKey>,
    sort_order: RwSignal<SortOrder>,
) -> impl IntoView {
    let price_date_rep = price_date_rep.clone();
    let date_outliers = asset_columns::stock_date_outliers(&views, price_date_rep.as_deref());
    let (average_price_decimals, current_price_decimals, dividend_decimals) =
        asset_columns::stock_table_decimals(&views, &dividends.get());
    let row_dividends: Vec<_> = views
        .iter()
        .map(|view| {
            holdings::holding_dividend(
                &view.code,
                balance_format::dec_to_f64(&view.shares),
                balance_format::dec_to_f64(&view.average_price),
                &dividends.get(),
            )
        })
        .collect();
    let rate_sizer = balance_format::longest_valuation_rate_text(views.iter().map(|view| {
        model::holding_valuation(&ValuationInput::from(view))
            .profit_loss
            .rate
    }));
    let selected = RwSignal::new(None::<HoldingView>);
    view! {
        <div data-testid="asset-holdings-table">
            <table class="asset-table">
                <thead>
                    {asset_columns::stock_table_head(sort_key, sort_order)}
                </thead>
                <tbody>
                    {views
                        .into_iter()
                        .zip(date_outliers)
                        .zip(row_dividends)
                        .map(|((view, is_outlier), dividend)| {
                            view! {
                                <AssetHoldingRow
                                    view=view
                                    is_outlier=is_outlier
                                    dividend=dividend
                                    average_price_decimals=average_price_decimals
                                    current_price_decimals=current_price_decimals
                                    dividend_decimals=dividend_decimals
                                    rate_sizer=rate_sizer.clone()
                                    selected=selected
                                />
                            }
                        })
                        .collect_view()}
                </tbody>
            </table>
            {move || {
                selected.get().map(|dialog| {
                    let (left, right) =
                        asset_columns::holding_detail_cells(&dialog, &dividends.get());
                    let name = dialog.name.clone();
                    let code = dialog.code.clone();
                    let account = dialog.account.clone().unwrap_or_default();
                    let link_code = dialog.code.clone();
                    view! {
                        <DetailDialog
                            name=name
                            code=code
                            account=account
                            left=left
                            right=right
                            on_close=move || selected.set(None)
                            testid="asset-holding-dialog"
                            link_code=link_code
                        />
                    }
                })
            }}
        </div>
    }
}

#[component]
fn AssetHoldingRow(
    view: HoldingView,
    is_outlier: bool,
    dividend: HoldingDividend,
    average_price_decimals: u32,
    current_price_decimals: u32,
    dividend_decimals: u32,
    rate_sizer: String,
    selected: RwSignal<Option<HoldingView>>,
) -> impl IntoView {
    let valuation = model::holding_valuation(&ValuationInput::from(&view));
    let market_text = balance_format::format_row_valuation_amount(valuation.market_value);
    let pnl_text = balance_format::format_signed_row_valuation_amount(valuation.profit_loss.amount);
    let pnl_rate_text = balance_format::format_signed_valuation_rate(valuation.profit_loss.rate, 1);
    let pnl_tone = balance_format::valuation_tone(valuation.profit_loss.amount);
    let rate_tone = balance_format::rate_tone(valuation.profit_loss.rate);
    let href = Some(holdings::holding_stock_href(&view.code));
    let outlier_date = if is_outlier {
        view.price_as_of.clone()
    } else {
        None
    };
    let open_view = view.clone();
    view! {
        <DetailRow on_open=move || selected.set(Some(open_view.clone()))>
            <td class="col-text">
                <TableSecurityCode code=view.code.clone() />
            </td>
            <td class="asset-name-cell asset-name-cell-narrow col-text" title=view.name.clone()>
                <TableNameLink href=href name=view.name.clone() />
            </td>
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
                <Amount text=format::format_price(view.average_price, average_price_decimals) />
            </td>
            <td class="col-num text-text-soft">
                <Amount text=format::format_price(view.current_price, current_price_decimals) />
            </td>
            <td class="col-num">
                {day_change_cell(view.day_change, outlier_date)}
            </td>
            <td class="col-num font-bold text-text-deep"><Amount text=market_text /></td>
            <td class="col-num">
                {if valuation.profit_loss.amount.is_some() {
                    view! {
                        <PnlPair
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
                    &dividend,
                    holdings::format_dividend_per_share(&dividend, dividend_decimals),
                    balance_format::rate_tone(dividend.per_share),
                )}
            </td>
            <td class="col-num">
                {dividend_cell(
                    &dividend,
                    holdings::format_dividend_annual(&dividend),
                    balance_format::valuation_tone(
                        dividend.annual.and_then(format::f64_to_decimal),
                    ),
                )}
            </td>
            <td class="col-num">
                {dividend_cell(
                    &dividend,
                    holdings::format_dividend_yield(&dividend),
                    balance_format::rate_tone(dividend.yield_value),
                )}
                {detail_row::detail_mark()}
            </td>
        </DetailRow>
    }
}

fn dividend_cell(dividend: &HoldingDividend, text: String, tone: SummaryTone) -> AnyView {
    holdings::dividend_marker_text(dividend).map_or_else(
        || view! { <Amount kind=AmountKind::Delta text=text tone=tone /> }.into_any(),
        |marker| view! { <AssetMarker text=marker.to_string() /> }.into_any(),
    )
}
