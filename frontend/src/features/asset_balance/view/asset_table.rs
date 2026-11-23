use super::asset_columns;
use super::day_change::day_change_cell;
use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::holdings::HoldingView;
use crate::features::asset_balance::model;
use crate::features::asset_balance::model::ValuationInput;
use crate::features::asset_balance::portfolio::{SortKey, SortOrder};
use crate::features::dividend_per_share::DividendMaps;
use crate::ui::amount::{Amount, AmountKind};
use crate::ui::asset_balance::{AssetMarker, AssetRateAmount};
use crate::ui::badge::AccountBadge;
use crate::ui::detail_dialog::DetailDialog;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::security_link::{TableNameLink, TableSecurityCode};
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
                view.shares,
                view.average_price,
                &dividends.get(),
            )
        })
        .collect();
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
                            let valuation = model::holding_valuation(&ValuationInput::from(&view));
                            let market_text = balance_format::format_row_valuation_amount(valuation.market_value);
                            let pnl_text = balance_format::format_signed_row_valuation_amount(
                                valuation.profit_loss.amount,
                            );
                            let pnl_rate_text = balance_format::format_signed_valuation_rate(
                                valuation.profit_loss.rate,
                                1,
                            );
                            let pnl_negative =
                                balance_format::is_negative_valuation(valuation.profit_loss.amount);
                            let pnl_positive =
                                balance_format::is_positive_valuation(valuation.profit_loss.amount);
                            let rate_negative = balance_format::is_negative_rate(valuation.profit_loss.rate);
                            let rate_positive = balance_format::is_positive_rate(valuation.profit_loss.rate);
                            let dividend_annual = holdings::format_dividend_annual(&dividend);
                            let dividend_per_share =
                                holdings::format_dividend_per_share(&dividend, dividend_decimals);
                            let dividend_yield = holdings::format_dividend_yield(&dividend);
                            let dividend_yield_negative = balance_format::is_negative_rate(dividend.yield_value);
                            let dividend_yield_positive = balance_format::is_positive_rate(dividend.yield_value);
                            let href = Some(holdings::holding_stock_href(&view.code));
                            let outlier_date = if is_outlier {
                                view.price_as_of.clone()
                            } else {
                                None
                            };
                            let open_view = view.clone();
                            let key_view = view.clone();
                            view! {
                                <tr
                                    tabindex="0"
                                    class="cursor-pointer focus-visible:bg-surface-sunken focus-visible:outline-2 focus-visible:outline-info-focus"
                                    data-testid="asset-table-row"
                                    on:click=move |event| {
                                        if asset_columns::row_inner_action(event.target()) {
                                            return;
                                        }
                                        selected.set(Some(open_view.clone()));
                                    }
                                    on:keydown=move |event| {
                                        if !asset_columns::is_row_dialog_key(&event.key()) {
                                            return;
                                        }
                                        if asset_columns::row_inner_action(event.target()) {
                                            return;
                                        }
                                        event.prevent_default();
                                        selected.set(Some(key_view.clone()));
                                    }
                                >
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
                                            &format::format_number_value(view.shares),
                                        )}
                                    </td>
                                    <td class="col-num text-text-soft hidden xl:table-cell print:table-cell">
                                        <Amount text=format::format_unit_price(view.average_price, average_price_decimals) />
                                    </td>
                                    <td class="col-num text-text-soft">
                                        <Amount text=format::format_unit_price(view.current_price, current_price_decimals) />
                                    </td>
                                    <td class="col-num">
                                        {day_change_cell(view.day_change, outlier_date)}
                                    </td>
                                    <td class="col-num font-bold text-text-deep"><Amount text=market_text /></td>
                                    <td class="col-num">
                                        {if valuation.profit_loss.amount.is_some() {
                                            view! {
                                                <Amount
                                                    kind=AmountKind::Delta
                                                    text=pnl_text
                                                    negative=pnl_negative
                                                    positive=pnl_positive
                                                    class="font-bold"
                                                />
                                                {valuation.profit_loss.rate.is_some().then(|| {
                                                    view! {
                                                        " "
                                                        <AssetRateAmount
                                                            text=pnl_rate_text.clone()
                                                            negative=rate_negative
                                                            positive=rate_positive
                                                        />
                                                    }
                                                })}
                                            }
                                                .into_any()
                                        } else {
                                            view! { {labels::MISSING} }.into_any()
                                        }}
                                    </td>
                                    <td class="col-num hidden xl:table-cell print:table-cell">
                                        {holdings::dividend_marker_text(&dividend).map_or_else(
                                            || view! {
                                                <Amount
                                                    kind=AmountKind::Delta
                                                    text=dividend_per_share.clone()
                                                    negative=balance_format::is_negative_rate(dividend.per_share)
                                                    positive=balance_format::is_positive_rate(dividend.per_share)
                                                />
                                            }.into_any(),
                                            |marker| view! { <AssetMarker text=marker.to_string() /> }.into_any(),
                                        )}
                                    </td>
                                    <td class="col-num">
                                        {holdings::dividend_marker_text(&dividend).map_or_else(
                                            || view! {
                                                <Amount
                                                    kind=AmountKind::Delta
                                                    text=dividend_annual.clone()
                                                    negative=balance_format::is_negative_valuation(dividend.annual)
                                                    positive=balance_format::is_positive_valuation(dividend.annual)
                                                />
                                            }.into_any(),
                                            |marker| view! { <AssetMarker text=marker.to_string() /> }.into_any(),
                                        )}
                                    </td>
                                    <td class="col-num">
                                        {holdings::dividend_marker_text(&dividend).map_or_else(
                                            || view! {
                                                <Amount
                                                    kind=AmountKind::Delta
                                                    text=dividend_yield.clone()
                                                    negative=dividend_yield_negative
                                                    positive=dividend_yield_positive
                                                />
                                            }.into_any(),
                                            |marker| view! { <AssetMarker text=marker.to_string() /> }.into_any(),
                                        )}
                                        <span aria-hidden="true" class="text-text-muted">{" ›"}</span>
                                        <span class="sr-only">{labels::ASSET_TABLE_ROW_DETAIL}</span>
                                    </td>
                                </tr>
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
