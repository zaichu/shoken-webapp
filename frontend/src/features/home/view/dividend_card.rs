use super::super::model;
use super::super::store::{self, Fetched, HomeOverviewData};
use super::{funds_of, stocks_of};
use crate::features::asset_balance;
use crate::features::receipts;
use crate::session;
use crate::ui::cumulative_chart::CumulativeChart;
use crate::ui::format;
use crate::ui::home::{
    HomeCardError, HomeCardHead, HomeCardSkeleton, HomeChartSection, HomeDetailCard,
    HomeDividendHead,
};
use crate::ui::labels;
use leptos::prelude::*;

#[component]
pub(super) fn DividendCard(data: HomeOverviewData) -> impl IntoView {
    let session = session::use_session();
    let year_month = crate::support::clock::use_clock().year_month;
    let card = Memo::new(move |_| {
        let (year, month) = year_month.get();
        if year != data.dividend_year.get() {
            return None;
        }
        let generation = session.generation.get();
        let current = store::current_summary(data.dividends_current, generation)?;
        let previous = store::current_summary(data.dividends_previous, generation)?;
        let Some(current_rows) = current.into_loaded() else {
            return Some(Fetched::Failed);
        };
        let assets = data.assets(generation);
        let funds = data.funds(generation);
        let estimates = data.estimates(assets.as_ref(), funds.as_ref());
        let model = model::build_dividend_card(
            &current_rows,
            previous.loaded().map(Vec::as_slice),
            stocks_of(assets.as_ref()).unwrap_or_default(),
            funds_of(funds.as_ref()).unwrap_or_default(),
            estimates.as_ref().and_then(Fetched::loaded),
            month,
        );
        Some(Fetched::Loaded((u32::try_from(year).ok()?, month, model)))
    });
    let chart = Memo::new(move |_| {
        card.with(|card| {
            let (year, month, model) = card.as_ref()?.loaded()?;
            Some((*year, *month, model.current_monthly, model.previous_monthly))
        })
    });
    let period = Memo::new(move |_| {
        let generation = session.generation.get();
        chart.with(|chart| chart.as_ref().map(|(year, ..)| (generation, *year)))
    });
    view! {
        <HomeDetailCard testid="home-dividend-card">
            <HomeCardHead
                title=labels::HOME_THIS_YEAR_DIVIDEND
                href="/receipts?tab=dividend&period=this-year"
                link_label=labels::HOME_RECEIPTS_LINK
                on_open=receipts::reset_search()
            />
            {move || match card.get() {
                None => view! { <HomeCardSkeleton /> }.into_any(),
                Some(Fetched::Failed) => view! {
                    <HomeCardError message=labels::HOME_DIVIDEND_FETCH_FAILED.to_string() />
                }.into_any(),
                Some(Fetched::Loaded((_, _, model))) => dividend_progress(&model).into_any(),
            }}
            {move || period.get().map(|(_, year)| {
                let selected = RwSignal::new(None);
                let previous_year = year - 1;
                let chart_label = labels::home_cumulative_aria(year, previous_year);
                let to_f64 = |amount| asset_balance::dec_to_f64(&amount);
                view! {
                    <HomeChartSection label=chart_label.clone()>
                        {move || chart.get().map(|(_, current_month, current, previous)| view! {
                            <CumulativeChart
                                selected
                                current=current.map(to_f64)
                                previous=previous.map(|months| months.map(to_f64))
                                current_year=year
                                previous_year
                                aria_label=chart_label.clone()
                                current_month
                            />
                        })}
                    </HomeChartSection>
                }
            })}
        </HomeDetailCard>
    }
}

fn dividend_progress(model: &model::DividendCardModel) -> impl IntoView {
    let received_value = Some(model.received);
    let received = asset_balance::format_signed_valuation_amount(received_value);
    let forecast = model.forecast_net.and_then(format::f64_to_decimal);
    let progress = model::progress_display(model.progress);
    view! {
        <HomeDividendHead
            received_text=received received_yen=received_value.map(shared::price::yen)
            received_tone=asset_balance::valuation_tone(received_value)
            forecast_text=asset_balance::format_valuation_amount(forecast) forecast_yen=forecast.map(shared::price::yen)
            progress_text=progress.text
        />
        <div class="home-progress">
            <div
                class="home-progress-fill"
                style:width=format!("{}%", progress.bar_pct)
            />
        </div>
    }
}
