use super::use_asset_balance_state;
use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::fund;
use crate::features::asset_balance::fund::FundView;
use crate::features::asset_balance::store;
use crate::session;
use crate::ui::amount::{Amount, AmountKind, PnlPair};
use crate::ui::asset_balance::{
    AssetPageError, FundDetailBody, FundDetailCard, FundDetailHeader, FundDetailMeta,
};
use crate::ui::badge::AccountBadge;
use crate::ui::empty_state::EmptyPanel;
use crate::ui::format;
use crate::ui::holding_tiles::{HoldingTile, HoldingTiles};
use crate::ui::labels;
use crate::ui::page_frame::PageFrame;
use crate::ui::state::{ListLoadError, ListSkeleton, ListSkeletonVariant};
use leptos::prelude::*;

#[component]
pub fn AssetFundHoldingPage(id: String) -> impl IntoView {
    let session = session::use_session();
    let state = use_asset_balance_state(session);
    state.refresh_funds(session);
    view! {
        <PageFrame
            title=labels::ASSET_FUND_DETAIL_TITLE
            back_href="/assetbalance"
            back_label=labels::ASSET_BALANCE_BACK
        >
            <div class="flex flex-1 flex-col">
                {move || {
                    state
                        .data_ops
                        .with(|ops| ops.refresh_error.clone())
                        .map(|message| {
                            view! { <AssetPageError message=message /> }
                        })
                }}
                {move || {
                    let generation = session.generation.get();
                    let list_error = state.funds.with(|slot| store::list_error(generation, slot));
                    let view = state
                        .funds
                        .with(|slot| store::csv::resolve_fund_balance(generation, slot));
                    if let Some(message) = list_error {
                        return view! {
                            <ListLoadError
                                message=message
                                on_retry=move || state.reload_funds(session)
                            />
                        }
                            .into_any();
                    }
                    match view {
                        None => view! { <ListSkeleton variant=ListSkeletonVariant::Cards /> }.into_any(),
                        Some(view) => {
                            let found = view.rows.iter().find(|row| {
                                row.id.to_string() == id
                            });
                            let Some(row) = found else {
                                return view! {
                                    <EmptyPanel title=labels::ASSET_FUND_NOT_FOUND />
                                }
                                    .into_any();
                            };
                            view! { <FundDetail view=fund::fund_view(row) /> }.into_any()
                        }
                    }
                }}
            </div>
        </PageFrame>
    }
}

#[component]
fn FundDetail(view: FundView) -> impl IntoView {
    let shares_text = labels::fund_units_label(&shared::format::format_number(view.shares, 2));
    let average_price_text = format::format_price(
        view.average_purchase_price,
        format::price_decimals(std::iter::once(view.average_purchase_price)),
    );
    let day_text = if view.nav_pending() {
        labels::PENDING_UPDATE.to_string()
    } else {
        balance_format::format_signed_row_valuation_amount(view.base_price_day_change)
    };
    let as_of_text = view.price_as_of.map_or_else(
        || labels::MISSING.to_string(),
        |date| format::format_iso_date(&date),
    );
    view! {
        <FundDetailCard>
            <FundDetailHeader>
                <h2 class="text-heading font-bold text-text">{view.name}</h2>
                <FundDetailMeta>
                    <AccountBadge label=view.account />
                    {view.course.map(|course| labels::course_with_dot(&course))}
                </FundDetailMeta>
            </FundDetailHeader>
            <FundDetailBody>
                <HoldingTiles>
                    <HoldingTile label=labels::MARKET_VALUE.to_string() wide=true>
                        <Amount text=balance_format::format_row_valuation_amount(
                            Some(view.market_value),
                        ) />
                    </HoldingTile>
                    <HoldingTile label=labels::VALUATION_PROFIT_LOSS.to_string() wide=true>
                        <PnlPair
                            amount=balance_format::format_signed_row_valuation_amount(
                                Some(view.profit_loss),
                            )
                            amount_tone=balance_format::valuation_tone(Some(view.profit_loss))
                            rate=balance_format::format_signed_valuation_rate(
                                view.profit_loss_rate,
                                1,
                            )
                            rate_tone=balance_format::rate_tone(view.profit_loss_rate)
                            small_rate=true
                        />
                    </HoldingTile>
                    <HoldingTile label=labels::BASE_PRICE.to_string()>
                        <Amount text=shared::format::format_currency(view.base_price) />
                    </HoldingTile>
                    <HoldingTile label=labels::BASE_PRICE_DAY_CHANGE.to_string()>
                        <Amount
                            kind=AmountKind::Delta
                            class="tabular-nums"
                            text=day_text
                            tone=balance_format::valuation_tone(view.base_price_day_change)
                        />
                    </HoldingTile>
                    <HoldingTile label=labels::BASE_PRICE_MONTH_CHANGE.to_string()>
                        <Amount
                            kind=AmountKind::Delta
                            class="tabular-nums"
                            text=balance_format::format_signed_row_valuation_amount(
                                view.base_price_month_change,
                            )
                            tone=balance_format::valuation_tone(view.base_price_month_change)
                        />
                    </HoldingTile>
                    <HoldingTile label=labels::BASE_PRICE_AS_OF.to_string()>{as_of_text}</HoldingTile>
                    <HoldingTile label=labels::FUND_SHARES.to_string()>
                        <span class="tabular-nums">{shares_text}</span>
                    </HoldingTile>
                    <HoldingTile label=labels::AVERAGE_PRICE_PER_10K.to_string()>
                        <Amount text=average_price_text />
                    </HoldingTile>
                    <HoldingTile label=labels::TOTAL_ACQUISITION.to_string()>
                        <Amount text=shared::format::format_currency(view.purchase) />
                    </HoldingTile>
                    <HoldingTile label=labels::TOTAL_RETURN.to_string()>
                        <Amount
                            kind=AmountKind::Delta
                            class="tabular-nums"
                            text=balance_format::format_signed_row_valuation_amount(
                                view.total_return,
                            )
                            tone=balance_format::valuation_tone(view.total_return)
                        />
                    </HoldingTile>
                </HoldingTiles>
            </FundDetailBody>
        </FundDetailCard>
    }
}
