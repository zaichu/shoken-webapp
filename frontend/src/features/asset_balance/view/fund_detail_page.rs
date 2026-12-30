use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::fund;
use crate::features::asset_balance::fund::FundView;
use crate::features::asset_balance::store;
use crate::session;
use crate::ui::amount::{AmountKind, CopyAmount, PnlPair};
use crate::ui::asset_balance::{
    AssetPageError, FundDetailBody, FundDetailCard, FundDetailHeader, FundDetailMeta,
};
use crate::ui::badge::AccountBadge;
use crate::ui::empty_state::EmptyState;
use crate::ui::format;
use crate::ui::holding_tiles::{HoldingTile, HoldingTiles};
use crate::ui::labels;
use crate::ui::page_frame::PageFrame;
use crate::ui::state::{ListLoadError, ListSkeleton, ListSkeletonVariant};
use leptos::prelude::*;

#[component]
pub fn AssetFundHoldingPage(id: String) -> impl IntoView {
    let session = session::use_session();
    let state = super::use_asset_balance_state(session, store::BalancePage::Fund);
    view! {
        <PageFrame title=labels::ASSET_FUND_DETAIL_TITLE back=true>
            <div class="flex flex-1 flex-col">
                {move || {
                    state.refresh_error()
                        .map(|message| {
                            view! { <AssetPageError message=message /> }
                        })
                }}
                {move || {
                    let generation = session.generation.get();
                    let list_error = state.holdings.funds.with(|slot| store::list_error(generation, slot));
                    let view = state.holdings
                        .funds
                        .with(|slot| store::resolve_fund_balance(generation, slot));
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
                                    <EmptyState title=labels::ASSET_FUND_NOT_FOUND />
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
    let average_price_text = format::format_single_price(view.average_purchase_price);
    let day_text = view.day_change_text();
    let day_change = view.view_day_change();
    let month_change = view.view_month_change();
    let month_pending = view.month_pending();
    let month_text = view.month_change_text();
    let as_of_text = view.price_date_text();
    let optional_delta = |label: &'static str, amount: Option<rust_decimal::Decimal>| {
        amount.map(|value| {
            view! {
                <HoldingTile label=label.to_string()>
                    <CopyAmount label=label yen=shared::price::yen(value)
                        kind=AmountKind::Delta
                        class="tabular-nums"
                        text=balance_format::format_signed_row_valuation_amount(Some(value))
                        tone=balance_format::valuation_tone(Some(value))
                    />
                </HoldingTile>
            }
        })
    };
    view! {
        <FundDetailCard>
            <FundDetailHeader>
                <h2 class="text-heading font-bold text-text">{view.name}</h2>
                <FundDetailMeta>
                    <AccountBadge label=view.account />
                    {labels::course_with_dot(format::text_or_missing(view.course.as_deref()))}
                </FundDetailMeta>
            </FundDetailHeader>
            <FundDetailBody>
                <HoldingTiles>
                    <HoldingTile label=labels::MARKET_VALUE.to_string() wide=true>
                        <CopyAmount label=labels::MARKET_VALUE yen=view.market_value.map(shared::price::yen) text=balance_format::format_row_valuation_amount(
                            view.market_value,
                        ) />
                    </HoldingTile>
                    <HoldingTile label=labels::VALUATION_PROFIT_LOSS.to_string() wide=true>
                        <PnlPair yen=view.profit_loss.map(shared::price::yen)
                            amount=balance_format::format_signed_row_valuation_amount(
                                view.profit_loss,
                            )
                            amount_tone=balance_format::valuation_tone(view.profit_loss)
                            rate=view.profit_loss.map_or_default(|_| balance_format::format_signed_valuation_rate(view.profit_loss_rate, 1))
                            rate_tone=balance_format::rate_tone(view.profit_loss_rate)
                            small_rate=true
                        />
                    </HoldingTile>
                    <HoldingTile label=labels::BASE_PRICE.to_string()>
                        <CopyAmount label=labels::BASE_PRICE yen=view.base_price text=view.base_price.map_or_else(|| labels::MISSING.to_string(), format::format_single_price) />
                    </HoldingTile>
                    <HoldingTile label=labels::BASE_PRICE_DAY_CHANGE.to_string()>
                        <CopyAmount label=labels::BASE_PRICE_DAY_CHANGE yen=day_change.map(shared::price::yen)
                            kind=AmountKind::Delta
                            class="tabular-nums"
                            text=day_text
                            tone=balance_format::valuation_tone(day_change)
                        />
                    </HoldingTile>
                    {if month_pending {
                        view! { <HoldingTile label=labels::BASE_PRICE_MONTH_CHANGE.to_string()>{month_text}</HoldingTile> }.into_any()
                    } else {
                        optional_delta(labels::BASE_PRICE_MONTH_CHANGE, month_change).into_any()
                    }}
                    <HoldingTile label=labels::BASE_PRICE_DATE.to_string()>{as_of_text}</HoldingTile>
                    <HoldingTile label=labels::FUND_SHARES.to_string()>
                        <span class="tabular-nums">{shares_text}</span>
                    </HoldingTile>
                    <HoldingTile label=labels::AVERAGE_PRICE_PER_10K.to_string()>
                        <CopyAmount label=labels::AVERAGE_PRICE_PER_10K yen=view.average_purchase_price text=average_price_text />
                    </HoldingTile>
                    <HoldingTile label=labels::TOTAL_ACQUISITION.to_string()>
                        <CopyAmount label=labels::TOTAL_ACQUISITION yen=view.purchase text=balance_format::format_row_valuation_amount(Some(view.purchase)) />
                    </HoldingTile>
                    {optional_delta(labels::TOTAL_RETURN, view.total_return)}
                </HoldingTiles>
            </FundDetailBody>
        </FundDetailCard>
    }
}
