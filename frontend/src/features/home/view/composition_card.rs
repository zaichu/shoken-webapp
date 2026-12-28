use super::super::model::{self, CompositionSlice, ProductCompositionSlice};
use super::super::store::{Fetched, HomeOverviewData};
use super::{fund_market, funds_of, stock_market, stocks_of};
use crate::features::asset_balance;
use crate::session;
use crate::ui::amount::Amount;
use crate::ui::badge;
use crate::ui::empty_state::EmptyPanel;
use crate::ui::format;
use crate::ui::home::{
    HomeCardError, HomeCardHead, HomeCardSkeleton, HomeCompositionAccounts, HomeCompositionNote,
    HomeCompositionRows, HomeCompositionTop, HomeDetailCard, HomeStackedBar,
};
use crate::ui::labels;
use crate::ui::more_link::MoreLink;
use leptos::prelude::*;

pub(super) fn product_chart_swatch(label: &str) -> &'static str {
    asset_balance::composition_fill_class(asset_balance::composition_color(label))
}

pub(super) fn account_chart_swatch(label: &str) -> &'static str {
    asset_balance::composition_fill_class(asset_balance::composition_color(
        badge::account_display_name(label),
    ))
}

#[component]
pub(super) fn CompositionCard(data: HomeOverviewData) -> impl IntoView {
    let session = session::use_session();
    let card = move || {
        let generation = session.generation.get();
        let assets = data.assets(generation);
        let funds = data.funds(generation);
        (assets, funds)
    };
    view! {
        <HomeDetailCard testid="home-composition-card">
            <HomeCardHead title=labels::HOME_COMPOSITION_TITLE href="/assetbalance/composition" link_label=labels::COMPOSITION_VIEW_LINK />
            {move || {
                let (assets, funds) = card();
                if assets.is_none() && funds.is_none() {
                    return view! { <HomeCardSkeleton /> }.into_any();
                }
                if matches!(assets, Some(Fetched::Failed)) && matches!(funds, Some(Fetched::Failed)) {
                    return view! { <HomeCardError message=labels::HOME_ASSET_FETCH_FAILED.to_string() /> }
                        .into_any();
                }
                let empty_holdings = stocks_of(assets.as_ref()).is_none_or(<[_]>::is_empty)
                    && funds_of(funds.as_ref()).is_none_or(<[_]>::is_empty);
                if matches!((&assets, &funds), (Some(_), Some(_))) && empty_holdings {
                    return view! {
                        <EmptyPanel title=labels::HOME_NO_HOLDINGS>
                            <MoreLink
                                href="/csv".to_string()
                                label=labels::CSV_MANAGE_LINK
                            />
                        </EmptyPanel>
                    }
                        .into_any();
                }
                let (stock_market, stock_weight) = stock_market(assets.as_ref());
                let fund_market = fund_market(funds.as_ref());
                let products = model::product_slices(
                    stocks_of(assets.as_ref()).unwrap_or_default(),
                    funds_of(funds.as_ref()).unwrap_or_default(),
                    stock_market,
                    stock_weight,
                    fund_market,
                );
                let accounts =
                    funds_of(funds.as_ref()).map_or_else(Vec::new, model::account_slices);
                let total_weight: f64 = products.iter().map(|s| s.weight).sum();
                view! {
                    {if total_weight <= 0.0 {
                        view! { <EmptyPanel title=labels::HOME_NO_MARKET_VALUE /> }
                            .into_any()
                    } else {
                        view! { <ProductDonut products=products total_weight /> }.into_any()
                    }}
                    {if accounts.is_empty() {
                        ().into_any()
                    } else {
                        view! { <AccountFundBar accounts=accounts total=total_weight /> }.into_any()
                    }}
                }
                    .into_any()
            }}
        </HomeDetailCard>
    }
}

#[component]
fn ProductDonut(products: Vec<ProductCompositionSlice>, total_weight: f64) -> impl IntoView {
    let product_total: f64 = products.iter().map(|slice| slice.amount).sum();
    let rows = products
        .iter()
        .map(|slice| {
            let pct = slice.weight / total_weight * 100.0;
            view! {
                <CompositionRow
                    label=slice.label.clone()
                    swatch=product_chart_swatch(&slice.label)
                    amount=slice.amount
                    detail_rate=pct
                    detail_suffix=labels::count(slice.item_count)
                />
            }
        })
        .collect_view();
    let bar = products
        .iter()
        .map(|slice| {
            let width = slice.weight / total_weight * 100.0;
            let class = product_chart_swatch(&slice.label);
            view! {
                <span
                    class=format!("block h-full {class}")
                    style:width=format!("{width:.2}%")
                    data-fill=class
                />
            }
        })
        .collect_view();
    view! {
        <HomeCompositionTop>
            <div class="home-composition-total">
                <span class="text-text-muted">{labels::HOME_COMPOSITION_TOTAL}</span>
                <Amount class="font-bold" text=asset_balance::format_valuation_amount(format::f64_to_decimal(product_total)) />
            </div>
            <HomeStackedBar>{bar}</HomeStackedBar>
            <HomeCompositionRows>{rows}</HomeCompositionRows>
        </HomeCompositionTop>
    }
}

#[component]
fn AccountFundBar(accounts: Vec<CompositionSlice>, total: f64) -> impl IntoView {
    let bars = accounts
        .iter()
        .map(|slice| {
            let width = model::account_share_percent(slice.amount, total);
            let class = account_chart_swatch(&slice.label);
            view! {
                <span
                    class=format!("block h-full {class}")
                    style:width=format!("{width:.2}%")
                    data-fill=class
                />
            }
        })
        .collect_view();
    let rows = accounts
        .iter()
        .map(|slice| {
            let pct = model::account_share_percent(slice.amount, total);
            view! {
                <CompositionRow
                    label=slice.label.clone()
                    swatch=account_chart_swatch(&slice.label)
                    amount=slice.amount
                    detail_rate=pct
                    detail_suffix=String::new()
                />
            }
        })
        .collect_view();
    view! {
        <HomeCompositionAccounts>
            <HomeCompositionNote>{labels::HOME_ACCOUNT_FUND_LABEL}</HomeCompositionNote>
            <HomeStackedBar secondary=true>{bars}</HomeStackedBar>
            <HomeCompositionRows>{rows}</HomeCompositionRows>
        </HomeCompositionAccounts>
    }
}

#[component]
fn CompositionRow(
    label: String,
    swatch: &'static str,
    amount: f64,
    detail_rate: f64,
    detail_suffix: String,
) -> impl IntoView {
    view! {
        <li class="home-composition-row">
            <div class="home-composition-name">
                <span class=format!("home-swatch {swatch}") data-fill=swatch aria-hidden="true"></span>
                <div class="min-w-0 flex-1">
                    <span class="block truncate text-body text-text">{label}</span>
                    <span class="block text-cell tabular-nums text-text-muted">
                        <Amount
                            text=format::format_integer_percent(detail_rate)
                        />
                        {(!detail_suffix.is_empty()).then(|| view! {
                            {labels::HOME_COMPOSITION_DETAIL_SEPARATOR}{detail_suffix}
                        })}
                    </span>
                </div>
            </div>
            <span class="shrink-0 text-right text-body font-bold tabular-nums text-text">
                <Amount
                    text=asset_balance::format_valuation_amount(format::f64_to_decimal(amount))
                />
            </span>
        </li>
    }
}
