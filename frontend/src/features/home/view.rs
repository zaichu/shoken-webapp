//! ホームダッシュボードの表示。集計は model、取得は store に寄せ、
//! ここではスロットの値を表示用の部品に展開する。

mod composition_card;
mod dividend_card;
mod introduction;
mod pnl_ranking;
mod recent_dividends;
mod summary_band;

use self::composition_card::CompositionCard;
use self::dividend_card::DividendCard;
use self::introduction::HomeIntroduction;
use self::pnl_ranking::PnlRankingCard;
use self::recent_dividends::RecentDividendsCard;
use self::summary_band::SummaryBand;
use super::model;
use super::store::{self, Fetched, HomeOverviewData};
use crate::api::dto::{AssetBalance, FundBalance};
use crate::features::asset_balance;
use crate::features::asset_balance::{LoadedAssetBalances, LoadedFundBalances};
use crate::session;
use crate::ui::home::{HomeMain, HomePartialError, HomeStatusNote, HomeSummarySection};
use crate::ui::labels;
use crate::ui::page_frame::PageFrame;
use crate::ui::page_skeleton::SkeletonSummary;
use leptos::prelude::*;

pub(crate) fn stocks_of(assets: Option<&Fetched<LoadedAssetBalances>>) -> Option<&[AssetBalance]> {
    assets
        .and_then(Fetched::loaded)
        .map(|loaded| loaded.rows.as_slice())
}

pub(crate) fn stock_market(assets: Option<&Fetched<LoadedAssetBalances>>) -> f64 {
    assets.and_then(Fetched::loaded).map_or(0.0, |loaded| {
        loaded.summary.as_ref().map_or_else(
            || {
                asset_balance::dec_to_f64(
                    &asset_balance::stock_summary_from_rows(&loaded.rows).total_market_value,
                )
            },
            |summary| asset_balance::dec_to_f64(&summary.total_market_value),
        )
    })
}

pub(crate) fn funds_of(funds: Option<&Fetched<LoadedFundBalances>>) -> Option<&[FundBalance]> {
    funds
        .and_then(Fetched::loaded)
        .map(|loaded| loaded.rows.as_slice())
}

pub(crate) fn fund_market(funds: Option<&Fetched<LoadedFundBalances>>) -> f64 {
    funds.and_then(Fetched::loaded).map_or(0.0, |loaded| {
        loaded.summary.as_ref().map_or_else(
            || {
                asset_balance::dec_to_f64(
                    &model::fund_summary_from_rows(&loaded.rows).total_market_value,
                )
            },
            |summary| asset_balance::dec_to_f64(&summary.total_market_value),
        )
    })
}

#[component]
pub fn HomePage() -> impl IntoView {
    let session = session::use_session();
    let data = store::use_home_overview(session, crate::support::clock::use_clock().year);
    view! {
        <PageFrame title=labels::HOME_TITLE full_bleed=true hide_guest_header=true>
            <HomeDashboard data=data />
        </PageFrame>
    }
}

#[component]
fn HomeDashboard(data: HomeOverviewData) -> impl IntoView {
    let session = session::use_session();
    view! {
        <Show
            when=move || session.user.get().is_some()
            fallback=move || {
                session.connection_error.get().map_or_else(
                    || view! { <HomeIntroduction /> }.into_any(),
                    |error| {
                        view! {
                            <crate::ui::state::ListLoadError
                                message=error.user_message()
                                on_retry=move || {
                                    let session = session;
                                    leptos::task::spawn_local(async move { session.check().await; });
                                }
                            />
                        }
                        .into_any()
                    },
                )
            }
        >
            <div class="page-gutter">
                <HomeStatusNote>
                    {move || {
                        let generation = session.generation.get();
                        let failed = data.failed_kinds(generation);
                        (!failed.is_empty()).then(|| {
                            let names: Vec<&str> =
                                failed.iter().map(|kind| kind.label()).collect();
                            let retry = failed.iter().any(|kind| matches!(kind, store::SummaryKind::Assets | store::SummaryKind::Funds))
                                .then(|| Callback::new(move |()| data.retry_balances(generation)));
                            view! {
                                <HomePartialError message=labels::home_partial_error(&names) on_retry=retry />
                            }
                        })
                    }}
                </HomeStatusNote>
            </div>
            <HomeSummarySection>
                <SkeletonSummary>
                    <SummaryBand data=data />
                </SkeletonSummary>
            </HomeSummarySection>
            <HomeMain>
                <div class="home-card-grid">
                    <div class="home-card-col">
                        <DividendCard data=data />
                        <CompositionCard data=data />
                    </div>
                    <div class="home-card-col">
                        <RecentDividendsCard data=data />
                        <PnlRankingCard data=data />
                    </div>
                </div>
            </HomeMain>
        </Show>
    }
}

#[cfg(test)]
mod tests;
