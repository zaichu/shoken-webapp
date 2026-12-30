mod action_bar;
pub(crate) mod amounts;
pub(crate) mod cards;
mod dividends;
pub(crate) mod main_content;
mod review;
pub(crate) mod summary;
mod table;
mod tabs;
mod years;

pub use action_bar::{ReceiptsMobileSearchEntry, ReceiptsSearchBar};
pub use main_content::ReceiptsMainContent;
pub use table::{ReceiptTable, ReceiptTotal};
pub use tabs::{ReceiptsTabNav, TabPanel};

use crate::features::receipts;
use crate::features::receipts::ReceiptsTab;
use crate::session;
use crate::ui::labels;
use crate::ui::page_frame::PageFrame;
use crate::ui::page_skeleton::SkeletonTabs;
use crate::ui::underline_tabs::{self, SwipeArea};
use leptos::prelude::*;

fn apply_entry_period(store: receipts::ReceiptsStore, url: &str) {
    if crate::urls::tab_query_value(url, "period").as_deref() == Some("this-year")
        && ReceiptsTab::url_tab() == Some(ReceiptsTab::Dividend)
    {
        let year = crate::support::clock::use_clock().year;
        Effect::new(move |_| {
            if store.session_generation.get().is_some() {
                store.search.update(|s| {
                    s.selected_queries.period =
                        crate::support::period::Period::current_year(year.get_untracked());
                });
            }
        });
    }
}

#[component]
pub fn ReceiptsPage() -> impl IntoView {
    let store = receipts::use_receipts_data(
        session::use_session(),
        crate::settings::try_use_settings().receipts_initial_tab,
    );
    // 再訪ではストアのキャッシュがそのまま出るので、鮮度だけ裏で更新する
    store.revisit();
    let path = expect_context::<crate::app::CurrentPath>();
    let active_tab = store.active_tab;
    let stock_review = RwSignal::new(false);
    let dividend_review = RwSignal::new(false);
    let review_for = move |tab| {
        if tab == ReceiptsTab::Dividend {
            dividend_review
        } else {
            stock_review
        }
    };
    years::provide_selection();
    apply_entry_period(store, &path.url.get_untracked());
    Effect::new(move |_| {
        let url = path.url.get();
        let tab = ReceiptsTab::url_tab().unwrap_or_else(|| {
            crate::settings::try_use_settings()
                .receipts_initial_tab
                .get_untracked()
        });
        if active_tab.get_untracked() != tab {
            store.select_tab(tab);
        }
        if tab != ReceiptsTab::MutualFund {
            review_for(tab)
                .set(crate::urls::tab_query_value(&url, "view").as_deref() == Some("review"));
        }
    });
    let (motion, current_tab, on_select) = underline_tabs::tab_swipe(
        &ReceiptsTab::ALL,
        active_tab.into(),
        Callback::new(move |tab: ReceiptsTab| {
            store.select_tab(tab);
            path.replace(tab.href(review_for(tab).get_untracked()));
        }),
        move || (store.search.get(), store.sort_order.get()),
    );
    let tabs_loading =
        Memo::new(move |_| store.auth_loading() || store.is_loading(active_tab.get()));
    // 帯は面の外に1つだけ置く(全タブで同じ部品・同じ押せる高さ)
    let tabs: Children = Box::new(move || {
        view! {
            <SkeletonTabs><ReceiptsTabNav store=store motion=motion on_select suffix="-mobile" /></SkeletonTabs>
        }
            .into_any()
    });

    // タブはページ名の下の行に置く(資産管理と同じ順序)
    view! {
        <PageFrame title=labels::RECEIPTS_TITLE menu_page=true full_bleed=true>
            <div
                class="flex flex-1 flex-col min-h-0 lg:flex-none"
                aria-busy=move || {
                    if store.auth_loading() || store.any_tab_fetching() {
                        "true"
                    } else {
                        "false"
                    }
                }
            >
                <div class="content-gutter no-print max-lg:hidden">
                    <SkeletonTabs><ReceiptsTabNav store=store motion=motion on_select /></SkeletonTabs>
                </div>
                <SwipeArea
                    testid="receipts-workspace"
                    count=Signal::derive(move || ReceiptsTab::ALL.len())
                    current=current_tab
                    on_select=on_select
                    motion=motion
                    tabs=tabs
                >
                    {move || {
                        let loading = tabs_loading.get();
                        ReceiptsTab::ALL
                            .iter()
                            .copied()
                            .map(|tab| {
                                view! { <TabPanel store=store tab=tab loading=loading motion=motion review=review_for(tab) /> }
                            })
                            .collect_view()
                    }}
                </SwipeArea>
            </div>
        </PageFrame>
    }
}

#[cfg(test)]
mod tests;
