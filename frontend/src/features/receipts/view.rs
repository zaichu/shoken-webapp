mod action_bar;
pub(crate) mod amounts;
mod cards;
mod dividends;
pub(crate) mod main_content;
mod review;
pub(crate) mod summary;
mod table;
mod tabs;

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

#[component]
pub fn ReceiptsPage() -> impl IntoView {
    let store = receipts::use_receipts_data(
        session::use_session(),
        crate::settings::try_use_settings().receipts_initial_tab,
    );
    // 再訪ではストアのキャッシュがそのまま出るので、鮮度だけ裏で更新する
    store.revisit();
    // URL の `?tab=` が有効なら設定の初期タブより優先する(再読み込み・共有・戻る/進む用)。
    // URL にタブが無いときは設定の初期タブに戻し、表示と URL を一致させる
    Effect::new(move |_| {
        if let Some(tab) = receipts::ReceiptsTab::url_tab() {
            if store.active_tab.get_untracked() != tab {
                store.select_tab(tab);
            }
        } else {
            let initial = crate::settings::try_use_settings()
                .receipts_initial_tab
                .get_untracked();
            if store.active_tab.get_untracked() != initial {
                store.select_tab(initial);
            }
        }
    });

    let active_tab = store.active_tab;
    let initial_review = ReceiptsTab::url_tab().filter(|_| {
        crate::urls::tab_query_value(&crate::app::current_location(), "view").as_deref()
            == Some("review")
    });
    let stock_review = RwSignal::new(initial_review == Some(ReceiptsTab::DomesticStock));
    let dividend_review = RwSignal::new(initial_review == Some(ReceiptsTab::Dividend));
    let review_for = move |tab| {
        if tab == ReceiptsTab::Dividend {
            dividend_review
        } else {
            stock_review
        }
    };
    let (motion, current_tab, on_select) = underline_tabs::tab_swipe(
        &ReceiptsTab::ALL,
        active_tab.into(),
        Callback::new(move |tab: ReceiptsTab| {
            store.select_tab(tab);
            tab.sync_tab_url(review_for(tab).get_untracked());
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
        <PageFrame title=labels::RECEIPTS_TITLE full_bleed=true>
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
