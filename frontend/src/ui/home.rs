use crate::session;
use crate::ui::amount::{Amount, AmountKind};
use crate::ui::card::{Card, CardVariant};
use crate::ui::labels;
use crate::ui::more_link::MoreLink;
use crate::ui::state::{ListSkeleton, ListSkeletonVariant, LoadRetry, RetryPad};
use crate::ui::summary::SummaryTone;
use leptos::prelude;
use leptos::prelude::*;

#[component]
pub fn HomePartialError(#[prop(into)] message: String) -> impl IntoView {
    view! { <span class="mt-1 block">{message}</span> }
}

#[component]
pub fn HomeSummarySection(children: Children) -> impl IntoView {
    view! { <div class="content-gutter lg:mt-3">{children()}</div> }
}

pub fn use_recent_below_dividend() -> ReadSignal<bool> {
    let media = prelude::window()
        .match_media("(64rem <= width < 120rem)")
        .ok()
        .flatten();
    let matches = move || media.as_ref().is_some_and(web_sys::MediaQueryList::matches);
    let (below, set_below) = prelude::signal(matches());
    let resize = prelude::window_event_listener(leptos::ev::resize, move |_| {
        let next = matches();
        if next != below.get_untracked() {
            set_below.set(next);
        }
    });
    prelude::on_cleanup(move || resize.remove());
    below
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
        <div class="flex items-center gap-3 px-4 pt-3.5">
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
    forecast_text: Option<String>,
    #[prop(into)] progress_text: String,
) -> impl IntoView {
    view! {
        <div class="flex flex-wrap items-baseline gap-x-2 gap-y-1 px-4 pt-3">
            <span class="text-subhero">
                {labels::DIVIDEND_AMOUNT}
                {" "}
                <strong class="text-subhero">
                    <Amount
                        kind=AmountKind::Delta
                        text=received_text
                        tone=received_tone
                    />
                </strong>
            </span>
            // PC は配当金の横に「/ 予想」を置く(1行に収まるため今の並びのまま)
            <span class="text-label text-text-muted max-sm:hidden">
                {forecast_text.clone().map_or_else(
                    || view! { {labels::HOME_FORECAST_LOADING} }.into_any(),
                    |forecast| {
                        view! {
                            {labels::home_forecast("")}
                            <Amount text=forecast />
                        }
                            .into_any()
                    },
                )}
            </span>
            <span class="ml-auto text-label font-bold max-sm:hidden">
                {labels::HOME_PROGRESS_LABEL}
                {" "}
                <Amount text=progress_text.clone() />
            </span>
            // スマホは配当金の下の1行に「今年の受取予想(税引後) ¥… ・ 進捗率 …」とまとめる。
            // 行頭の「/」は付けない。超えの状態はバーの下の補足に出す
            <span class="hidden text-label text-text-muted max-sm:inline">
                {forecast_text.map_or_else(
                    || view! {
                        {labels::HOME_FORECAST_NAME}
                        {labels::HOME_FORECAST_LOADING_SUFFIX}
                    }
                        .into_any(),
                    |forecast| {
                        view! {
                            {labels::HOME_FORECAST_NAME}
                            {" "}
                            <Amount text=forecast />
                            {labels::HOME_COMPOSITION_DETAIL_SEPARATOR}
                            {labels::HOME_PROGRESS_LABEL}
                            {" "}
                            <Amount text=progress_text />
                        }
                            .into_any()
                    },
                )}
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
