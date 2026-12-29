mod model;
mod store;

use crate::app;
use crate::features::asset_balance::{
    AssetKind, AssetKindTabs, AssetSearch, ListSort, SortOrder, SortTarget,
};
use crate::support::list_search::{self, SearchOption};
use crate::support::period::Period;
use crate::ui::empty_state::CsvEmptyState;
use crate::ui::labels;
use crate::ui::page_frame::PageFrame;
use crate::ui::page_skeleton::SkeletonTabs;
use crate::ui::performance::{PerformanceList, SaleBar};
use crate::ui::period::PeriodFilter;
use crate::ui::state::{ListSkeleton, ListSkeletonVariant, LoadRetry};
use crate::ui::underline_tabs::{self, SwipeArea, SwipeSlide};
use leptos::prelude::*;
pub(crate) use model::{Column, Row, RowKey, Sale, Status, Totals, toggle, totals};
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
    fn switch_sort(self, kind: AssetKind) {
        let current = self.sort.key.get_untracked();
        let (key, order) =
            Column::valid_sort(kind, Some(current), Some(self.sort.order.get_untracked()));
        if key != current {
            self.sort.key.set(key);
            self.sort.order.set(order);
        }
    }

    fn restore(kind: AssetKind, year: i32) -> Self {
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
                    period: Period::current_year(year),
                    ..AssetSearch::default()
                };
                (search, HashSet::new())
            },
            |mut saved| {
                saved.search.period.normalize_range();
                (saved.search, saved.selected)
            },
        );
        let (key, order) = Column::valid_sort(kind, key, order);
        let view = Self {
            search: RwSignal::new(search),
            sort: ListSort {
                kind: AssetKind::All,
                options: &Column::ALL,
                key: RwSignal::new(key),
                order: RwSignal::new(order),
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

fn year_options(state: Memo<store::State>, year: Memo<i32>) -> Memo<Vec<SearchOption>> {
    Memo::new(move |_| {
        let mut years = state.with(|state| match state {
            store::State::Ready(data, ..) => {
                data.available_years.iter().map(i32::to_string).collect()
            }
            _ => Vec::new(),
        });
        years.push(year.get().to_string());
        list_search::create_year_options(&years, String::as_str)
    })
}

fn period_display(
    state: Memo<store::State>,
    requested: Memo<String>,
    selected: RwSignal<HashSet<RowKey>>,
) -> (Memo<String>, Memo<Vec<Row>>, Memo<bool>) {
    let applied = Memo::new(move |_| {
        state.with(|state| match state {
            store::State::Ready(_, _, period) => period.clone(),
            _ => requested.get(),
        })
    });
    let excludes_today = Memo::new(move |_| {
        state.with(|state| match state {
            store::State::Ready(_, date, query) => {
                model::period_includes_today(query, date) == Some(false)
            }
            _ => false,
        })
    });
    let display = Memo::new(move |_| {
        state.with(|state| match state {
            store::State::Ready(report, date, query) => model::period_rows(report, query, date),
            _ => Vec::new(),
        })
    });
    Effect::watch(
        move || applied.get(),
        move |_, _, _| {
            if !excludes_today.get_untracked() || selected.with_untracked(HashSet::is_empty) {
                return;
            }
            let rows = display.read_untracked();
            let keys: HashSet<_> = rows.iter().map(|row| &row.key).collect();
            selected.update(|selected| selected.retain(|key| keys.contains(key)));
        },
        false,
    );
    (applied, display, excludes_today)
}

#[component]
pub fn PerformancePage() -> impl IntoView {
    let kind = RwSignal::new(AssetKind::url_kind().unwrap_or_default());
    let clock = crate::support::clock::use_clock();
    let view = ListView::restore(kind.get_untracked(), clock.year.get_untracked());
    let requested = Memo::new(move |_| {
        view.search
            .with(|s| s.period.query_for_year(clock.year.get()))
    });
    let (state, retry) = store::load(requested, clock.today);
    let years = year_options(state, clock.year);
    let (period, display, excludes_today) = period_display(state, requested, view.selected);
    let rows = Memo::new(move |_| {
        state.with(|state| match state {
            store::State::Ready(data, ..) => model::account_rows(data),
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
            let store::State::Ready(report, date, _) = state else {
                return None;
            };
            rows.with(|rows| {
                view.selected.with(|selected| {
                    model::sale(report, date, clock.after_close.get(), rows, selected)
                })
            })
        })
    });
    let tax = Memo::new(move |_| {
        state.with(|state| match state {
            store::State::Ready(report, _, query) if !query.is_empty() => report.selected_year_tax,
            _ => None,
        })
    });
    let pick = Callback::new(move |next: AssetKind| {
        if next != kind.get_untracked() {
            // タブごとに出る口座が違うため、資産管理と同じく口座の条件は持ち越さない
            view.search.update(|search| search.accounts.clear());
            view.switch_sort(next);
        }
        kind.set(next);
        app::replace_url(&format!("/performance?tab={}", next.value()));
    });
    let (motion, current, on_select) =
        underline_tabs::tab_swipe(&AssetKind::ALL, kind.into(), pick, move || {
            let search = view.search.get();
            (
                search.text,
                search.accounts,
                search.statuses,
                period.get(),
                view.sort.key.get(),
                view.sort.order.get(),
            )
        });
    let tabs: Children = Box::new(move || {
        view! {
            <SkeletonTabs>
                <AssetKindTabs kind=kind on_select motion=motion counts=counts suffix="-mobile" />
            </SkeletonTabs>
        }
        .into_any()
    });
    view! {
        <PageFrame title=labels::PERFORMANCE_TITLE full_bleed=true>
            <div class="content-gutter no-print max-lg:hidden">
                <SkeletonTabs>
                    <AssetKindTabs kind=kind on_select motion=motion counts=counts />
                </SkeletonTabs>
            </div>
            <SwipeArea testid="performance-workspace" count=AssetKind::ALL.len() current=current
                on_select=on_select motion=motion tabs=tabs>
                <div aria-busy=move || (matches!(state.get(), store::State::Loading) || ready.get() && period.get() != requested.get()).to_string()>
                    {AssetKind::ALL.into_iter().enumerate().map(|(index, kind)| view! {
                        <SwipeSlide index=index current=current motion=motion>
                            <Show when=move || counts.get()[index].is_some_and(|count| count > 0)
                                fallback=move || match state.get() {
                                    store::State::Loading => view! { <ListSkeleton variant=ListSkeletonVariant::Cards /> }.into_any(),
                                    store::State::Failed(message, _) => view! { <LoadRetry message=message on_retry=move || retry.notify() /> }.into_any(),
                                    store::State::Ready(..) => view! { <CsvEmptyState title=labels::PERFORMANCE_EMPTY_TITLE description=labels::CSV_EMPTY_DESCRIPTION /> }.into_any(),
                                }>
                                <KindList kind=kind all=rows display=display view=view tax=tax years=years
                                    period=period excludes_today=excludes_today />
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
    display: Memo<Vec<Row>>,
    years: Memo<Vec<SearchOption>>,
    period: Memo<String>,
    excludes_today: Memo<bool>,
    view: ListView,
    tax: Memo<Option<SettlementTax>>,
) -> impl IntoView {
    let in_tab = move |data: Memo<Vec<Row>>| {
        Memo::new(move |_| {
            data.with(|rows| {
                rows.iter()
                    .filter(|row| model::in_kind(row, kind))
                    .cloned()
                    .collect::<Vec<_>>()
            })
        })
    };
    let all = in_tab(all);
    let display = in_tab(display);
    let rows = Memo::new(move |_| {
        display.with(|rows| {
            view.search.with(|search| {
                model::visible(rows, search, view.sort.key.get(), view.sort.order.get())
            })
        })
    });
    let losses = Memo::new(move |_| {
        all.with(|rows| {
            view.search
                .with(|search| model::specific_losses(rows, search))
        })
    });
    view! {
        <PerformanceList kind=kind all=all display=display rows=rows view=view tax=tax
            period=PeriodFilter { years, applied: period } losses=losses excludes_today=excludes_today />
    }
}
