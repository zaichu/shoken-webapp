mod model;
mod store;

use crate::app;
use crate::features::asset_balance::{
    AssetKind, AssetKindTabs, AssetSearch, ListSort, SortOrder, SortTarget,
};
use crate::ui::asset_balance::AssetEmptyPanel;
use crate::ui::labels;
use crate::ui::page_frame::PageFrame;
use crate::ui::page_skeleton::SkeletonTabs;
use crate::ui::performance::{self, PerformanceList, SaleBar};
use crate::ui::state::{ListSkeleton, ListSkeletonVariant, LoadRetry};
use crate::ui::underline_tabs::{self, SwipeArea, SwipeSlide};
use leptos::prelude::*;
pub(crate) use model::{
    Column, Row, RowKey, Sale, Status, Totals, specific_losses, toggle, totals,
};
use serde::{Deserialize, Serialize};
use shared::security_performance::SettlementTax;
use std::collections::HashSet;
pub(crate) use store::PerformanceStore;

/// 一覧の見方。タブを切り替えても、銘柄情報から戻っても同じ状態を続ける
#[derive(Clone, Copy)]
pub(crate) struct ListView {
    pub search: RwSignal<AssetSearch>,
    pub sort: ListSort<Column>,
    pub selected: RwSignal<HashSet<RowKey>>,
}

#[derive(Serialize, Deserialize)]
struct SavedView {
    search: AssetSearch,
    key: String,
    order: String,
    selected: HashSet<RowKey>,
}

impl ListView {
    fn restore() -> Self {
        let saved =
            app::list_state().and_then(|state| serde_json::from_str::<SavedView>(&state).ok());
        let key = saved.as_ref().and_then(|saved| {
            Column::ALL
                .into_iter()
                .find(|column| column.value() == saved.key)
        });
        let order = saved
            .as_ref()
            .and_then(|saved| SortOrder::from_value(&saved.order));
        let (search, selected) = saved.map_or_else(
            || {
                let search = AssetSearch {
                    statuses: vec![Status::Held.label().to_owned()],
                    ..AssetSearch::default()
                };
                (search, HashSet::new())
            },
            |saved| (saved.search, saved.selected),
        );
        let view = Self {
            search: RwSignal::new(search),
            sort: ListSort {
                kind: AssetKind::All,
                options: &Column::ALL,
                key: RwSignal::new(key.unwrap_or(Column::Unrealized)),
                order: RwSignal::new(order.unwrap_or(SortOrder::Asc)),
            },
            selected: RwSignal::new(selected),
        };
        Effect::new(move |_| {
            let saved = SavedView {
                search: view.search.get(),
                key: view.sort.key.get().value().to_owned(),
                order: view.sort.order.get().value().to_owned(),
                selected: view.selected.get(),
            };
            if let Ok(saved) = serde_json::to_string(&saved) {
                app::save_list_state(saved);
            }
        });
        view
    }
}

#[component]
pub fn PerformancePage() -> impl IntoView {
    let (state, retry, after_close) = store::load();
    let view = ListView::restore();
    let rows = Memo::new(move |_| {
        state.with(|state| match state {
            store::State::Ready(data, _) => model::account_rows(data),
            _ => Vec::new(),
        })
    });
    let ready = Memo::new(move |_| state.with(|state| matches!(state, store::State::Ready(..))));
    let counts = Memo::new(move |_| {
        AssetKind::ALL.map(|kind| {
            ready.get().then(|| {
                rows.with(|rows| rows.iter().filter(|row| model::in_kind(row, kind)).count())
            })
        })
    });
    let sale = Memo::new(move |_| {
        state.with(|state| {
            let store::State::Ready(report, date) = state else {
                return None;
            };
            rows.with(|rows| {
                view.selected
                    .with(|selected| model::sale(report, date, after_close.get(), rows, selected))
            })
        })
    });
    let tax = Memo::new(move |_| {
        state.with(|state| match state {
            store::State::Ready(report, date) => report.settlement_tax(date, after_close.get()),
            _ => None,
        })
    });
    let kind = RwSignal::new(AssetKind::url_kind().unwrap_or_default());
    let pick = Callback::new(move |next: AssetKind| {
        if next != kind.get_untracked() {
            // タブごとに出る口座が違うため、資産管理と同じく口座の条件は持ち越さない
            view.search.update(|search| search.accounts.clear());
        }
        kind.set(next);
        app::replace_url(&format!("/performance?tab={}", next.value()));
    });
    let (motion, current, on_select) =
        underline_tabs::tab_swipe(&AssetKind::ALL, kind.into(), pick);
    let tabs: Children = Box::new(move || {
        view! {
            <SkeletonTabs>
                <AssetKindTabs kind=kind pick=pick motion=motion counts=counts suffix="-mobile" />
            </SkeletonTabs>
        }
        .into_any()
    });
    view! {
        <PageFrame title=labels::PERFORMANCE_TITLE full_bleed=true links=Box::new(|| performance::csv_link().into_any())>
            <div class="content-gutter no-print max-lg:hidden">
                <SkeletonTabs>
                    <AssetKindTabs kind=kind pick=pick motion=motion counts=counts />
                </SkeletonTabs>
            </div>
            <SwipeArea testid="performance-workspace" count=AssetKind::ALL.len() current=current
                on_select=on_select motion=motion tabs=tabs page_scroll=true>
                <div aria-busy=move || matches!(state.get(), store::State::Loading).to_string()>
                    {AssetKind::ALL.into_iter().enumerate().map(|(index, kind)| view! {
                        <SwipeSlide index=index current=current motion=motion>
                            <Show when=move || counts.get()[index].is_some_and(|count| count > 0)
                                fallback=move || match state.get() {
                                    store::State::Loading => view! { <ListSkeleton variant=ListSkeletonVariant::Cards /> }.into_any(),
                                    store::State::Failed(message) => view! { <LoadRetry message=message on_retry=move || retry.notify() /> }.into_any(),
                                    store::State::Ready(..) => view! { <AssetEmptyPanel /> }.into_any(),
                                }>
                                <KindList kind=kind all=rows view=view tax=tax />
                            </Show>
                        </SwipeSlide>
                    }).collect_view()}
                </div>
            </SwipeArea>
            <SaleBar sale=sale selected=view.selected />
        </PageFrame>
    }
}

#[component]
fn KindList(
    kind: AssetKind,
    all: Memo<Vec<Row>>,
    view: ListView,
    tax: Memo<Option<SettlementTax>>,
) -> impl IntoView {
    let all = Memo::new(move |_| {
        all.with(|rows| {
            rows.iter()
                .filter(|row| model::in_kind(row, kind))
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let rows = Memo::new(move |_| {
        all.with(|all| {
            view.search.with(|search| {
                model::visible(all, search, view.sort.key.get(), view.sort.order.get())
            })
        })
    });
    view! { <PerformanceList kind=kind all=all rows=rows view=view tax=tax /> }
}
