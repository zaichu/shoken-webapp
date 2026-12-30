use crate::session;
use crate::ui::amount::{Amount, AmountKind, CopyAmount};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::card::{Card, CardVariant};
use crate::ui::labels;
use crate::ui::more_link::MoreLink;
use crate::ui::state::{ListSkeleton, ListSkeletonVariant, LoadRetry, RetryPad};
use crate::ui::summary::SummaryTone;
use leptos::prelude::*;

#[component]
pub fn HomePartialError(
    #[prop(into)] message: String,
    #[prop(optional_no_strip)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <span class="mt-1 flex items-center">
            <span>{message}</span>
            {on_retry.map(|retry| view! {
                <Button
                    variant=ButtonVariant::Ghost
                    class="hit-area-44-y ml-1 shrink-0 underline"
                    on_click=move |_| retry.run(())
                >
                    {labels::RETRY}
                </Button>
            })}
        </span>
    }
}

#[component]
pub fn HomeSummarySection(children: Children) -> impl IntoView {
    view! { <div class="content-gutter lg:mt-3">{children()}</div> }
}

#[component]
pub fn HomeMain(children: Children) -> impl IntoView {
    view! { <div class="page-gutter flex flex-1 flex-col pb-4 lg:pb-0">{children()}</div> }
}

#[component]
pub fn HomeCardHead(
    title: &'static str,
    href: &'static str,
    link_label: &'static str,
    #[prop(optional, into)] on_open: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <div class="flex flex-wrap items-center gap-x-3 px-4 pt-3.5">
            <h2 class="text-heading font-bold text-text">{title}</h2>
            <MoreLink
                href=href.to_string()
                label=link_label.to_string()
                on:click=move |_| {
                    if let Some(on_open) = on_open {
                        on_open.run(());
                    }
                }
            />
        </div>
    }
}

#[component]
pub fn HomeCardSkeleton() -> impl IntoView {
    view! { <ListSkeleton variant=ListSkeletonVariant::Cards /> }
}

#[component]
pub fn HomeCardError(#[prop(into)] message: String) -> impl IntoView {
    let session = session::use_session();
    view! {
        <LoadRetry
            message=message
            pad=RetryPad::Card
            on_retry=move || session.generation.update(|generation| *generation = generation.next())
        />
    }
}

#[component]
pub fn HomeDetailCard(testid: &'static str, children: Children) -> impl IntoView {
    view! {
        <Card variant=CardVariant::Panel class="pb-4" testid=testid>
            {children()}
        </Card>
    }
}

#[component]
pub fn HomeListCard(testid: &'static str, children: Children) -> impl IntoView {
    view! {
        <Card variant=CardVariant::Panel class="overflow-clip" testid=testid>
            {children()}
        </Card>
    }
}

#[component]
pub fn HomeCompositionTop(children: Children) -> impl IntoView {
    view! { <div class="px-4 pt-3.5">{children()}</div> }
}

#[component]
pub fn HomeCompositionAccounts(children: Children) -> impl IntoView {
    view! { <div class="px-4 pt-4">{children()}</div> }
}

/// 構成比カードの補足文。補足は 400 のままにする
#[component]
pub fn HomeCompositionNote(children: Children) -> impl IntoView {
    view! { <p class="text-label font-normal text-text-muted">{children()}</p> }
}

/// 一部取得失敗の注意書き。補足は 400 のままにする
#[component]
pub fn HomeStatusNote(children: Children) -> impl IntoView {
    view! {
        <p class="text-label font-normal text-text-muted" role="status" aria-live="polite">
            {children()}
        </p>
    }
}

#[component]
pub fn HomeStackedBar(#[prop(optional)] secondary: bool, children: Children) -> impl IntoView {
    let class = if secondary {
        "home-stacked-bar mt-1.5"
    } else {
        "home-stacked-bar mt-3"
    };
    view! { <div class=class>{children()}</div> }
}

#[component]
pub fn HomeCompositionRows(children: Children) -> impl IntoView {
    view! { <ul class="home-composition-rows mt-1.5">{children()}</ul> }
}

#[component]
pub fn HomeDividendHead(
    #[prop(into)] received_text: String,
    received_tone: SummaryTone,
    received_yen: Option<rust_decimal::Decimal>,
    forecast_yen: Option<rust_decimal::Decimal>,
    forecast_text: String,
    #[prop(into)] progress_text: String,
) -> impl IntoView {
    view! {
        <div class="flex flex-wrap items-baseline gap-x-2 gap-y-1 px-4 pt-3">
            <span class="text-subhero">
                {labels::DIVIDEND_AND_DISTRIBUTION}
                {" "}
                <strong class="text-subhero">
                    <CopyAmount label=labels::HOME_THIS_YEAR_DIVIDEND yen=received_yen
                        kind=AmountKind::Delta
                        text=received_text
                        tone=received_tone
                    />
                </strong>
            </span>
            <span class="text-label max-sm:basis-full max-sm:text-text-muted sm:contents">
                <span class="text-text-muted">
                    <span class="max-sm:hidden">{labels::HOME_FORECAST_SEPARATOR}</span>
                    {labels::HOME_FORECAST_NAME}
                    {" "}
                    <CopyAmount label=labels::HOME_FORECAST_NAME yen=forecast_yen text=forecast_text />
                </span>
                <span class="sm:hidden">{labels::HOME_COMPOSITION_DETAIL_SEPARATOR}</span>
                <span class="sm:ml-auto sm:font-bold">
                    {labels::HOME_PROGRESS_LABEL}
                    {" "}
                    <Amount text=progress_text />
                </span>
            </span>
        </div>
    }
}

#[component]
pub fn HomeChartSection(#[prop(into)] label: String, children: Children) -> impl IntoView {
    view! {
        <div class="mt-3 px-4" role="group" aria-label=label>
            {children()}
        </div>
    }
}
