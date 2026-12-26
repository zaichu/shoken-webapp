mod model;
mod store;

use crate::app;
use crate::features::asset_balance::{ListSort, SortOrder, SortTarget};
use crate::ui::asset_balance::AssetEmptyPanel;
use crate::ui::labels;
use crate::ui::page_frame::PageFrame;
use crate::ui::performance::{self, PerformanceTable, PerformanceTabs, SalePanel, Search};
use crate::ui::state::LoadRetry;
use crate::ui::underline_tabs::{self, SwipeArea, SwipeMotion};
use leptos::prelude::*;
pub(crate) use model::{Column, Position, Row, Sale, SaleColumn, SecurityKey};
use shared::security_performance::Pnl;
use std::collections::HashSet;
pub(crate) use store::PerformanceStore;

pub(crate) const TABS: [&str; 2] = ["securities", "sale"];

#[component]
pub fn PerformancePage() -> impl IntoView {
    let (state, retry, after_close) = store::load();
    let current = RwSignal::new(underline_tabs::url_tab_index(&TABS).unwrap_or_default());
    let counts = Memo::new(move |_| {
        state.with(|state| match state {
            store::State::Ready(data, _) => Some([
                data.securities.len(),
                data.securities.iter().map(|s| s.holdings.len()).sum(),
            ]),
            _ => None,
        })
    });
    let motion = SwipeMotion::new();
    let pick = Callback::new(move |index: usize| {
        current.set(index);
        crate::app::replace_url(&format!("/performance?tab={}", TABS[index]));
    });
    let tabs: Children = Box::new(move || {
        view! {
            <PerformanceTabs counts=counts current=current pick=pick motion=motion suffix="-mobile" />
        }
        .into_any()
    });
    view! {
        <PageFrame title=labels::PERFORMANCE_TITLE full_bleed=true links=Box::new(|| performance::csv_link().into_any())>
            <div class="content-gutter max-lg:hidden">
                <PerformanceTabs counts=counts current=current pick=pick motion=motion suffix="" />
            </div>
            <SwipeArea testid="performance-workspace" count=TABS.len() current=current
                on_select=pick motion=motion tabs=tabs page_scroll=true>
                <div aria-busy=move || matches!(state.get(), store::State::Loading).to_string()>
                    {TABS.into_iter().enumerate().map(|(i, tab)| view! {
                        <section id=format!("panel-{tab}") role="tabpanel" aria-labelledby=format!("tab-{tab}")
                            class="tab-swipe-slide" data-index=i.to_string()
                            data-active=move || (current.get() == i).to_string()
                            hidden=move || current.get() != i && !motion.dragging.get()>
                            <Show when=move || counts.get().is_some_and(|n| n[i] > 0)
                                fallback=move || match state.get() {
                                    store::State::Loading => performance::loading(i == 1).into_any(),
                                    store::State::Failed(message) => view! { <LoadRetry message=message on_retry=move || retry.notify() /> }.into_any(),
                                    store::State::Ready(..) => view! { <AssetEmptyPanel /> }.into_any(),
                                }>
                                {if i == 0 {
                                    view! { <Securities state=state /> }.into_any()
                                } else {
                                    view! { <Simulation state=state after_close=after_close active=Signal::derive(move || current.get() == i) /> }.into_any()
                                }}
                            </Show>
                        </section>
                    }).collect_view()}
                </div>
            </SwipeArea>
        </PageFrame>
    }
}

#[component]
fn Securities(state: Memo<store::State>) -> impl IntoView {
    let [query, status, key, order] = app::list_state()
        .filter(|_| !crate::ui::dialog::is_pc_width())
        .and_then(|state| serde_json::from_str::<[String; 4]>(&state).ok())
        .unwrap_or_default();
    let query = RwSignal::new(query);
    let status = RwSignal::new(status);
    let sort = ListSort {
        options: &Column::ALL,
        key: RwSignal::new(
            Column::ALL
                .into_iter()
                .find(|column| column.value() == key)
                .unwrap_or(Column::Total),
        ),
        order: RwSignal::new(SortOrder::from_value(&order).unwrap_or(SortOrder::Desc)),
    };
    let remember = Callback::new(move |()| {
        let state = (
            query.get_untracked(),
            status.get_untracked(),
            sort.key.get_untracked().value(),
            sort.order.get_untracked().value(),
        );
        if let Ok(state) = serde_json::to_string(&state) {
            app::save_list_state(state);
        }
    });
    let start = Memo::new(move |_| match state.get() {
        store::State::Ready(data, _) => model::first_month(&data),
        _ => None,
    });
    let all = Memo::new(move |_| match state.get() {
        store::State::Ready(data, _) => data.securities.iter().map(Row::from).collect::<Vec<_>>(),
        _ => Vec::new(),
    });
    let count = Memo::new(move |_| all.with(Vec::len));
    let max_digits = Memo::new(move |_| {
        all.with(|all| {
            let full = Pnl::sum(all.iter().map(|r| r.pnl));
            let market = all.iter().filter_map(|r| r.pnl.market).sum();
            crate::ui::summary::amount_digits([
                full.purchase.unwrap_or_default(),
                full.sales,
                full.dividends,
                market,
                Pnl {
                    market: Some(market),
                    ..full
                }
                .total()
                .unwrap_or_default(),
            ])
        })
    });
    let rows = Memo::new(move |_| {
        all.with(|all| {
            model::rows(
                all,
                &query.get(),
                &status.get(),
                sort.key.get(),
                sort.order.get(),
            )
        })
    });
    let totals = Memo::new(move |_| rows.with(|rows| Pnl::sum(rows.iter().map(|r| r.pnl))));
    let price_as_of = Memo::new(move |_| {
        rows.with(|rows| {
            rows.iter()
                .filter(|r| r.held && r.pnl.market.is_some())
                .map(|r| r.price_as_of.as_ref())
                .min()
                .flatten()
                .cloned()
        })
    });
    let clear = Callback::new(move |()| {
        query.set(String::new());
        status.set(String::new());
    });
    view! {
        {move || performance::totals(totals.get(), max_digits.get(), start.get(), price_as_of.get().as_deref())}
        <Search query=query status=status sort=sort count=count rows=rows clear=clear />
        <PerformanceTable all=all rows=rows price_as_of=price_as_of sort=sort clear=clear remember=remember />
    }
}

#[component]
fn Simulation(
    state: Memo<store::State>,
    after_close: ReadSignal<bool>,
    active: Signal<bool>,
) -> impl IntoView {
    let sort = ListSort {
        options: &SaleColumn::ALL,
        key: RwSignal::new(SaleColumn::Pnl),
        order: RwSignal::new(SortOrder::Asc),
    };
    let previous = StoredValue::new(Vec::new());
    let selected = RwSignal::new(HashSet::new());
    let query = RwSignal::new(String::new());
    move || {
        let store::State::Ready(data, sale_date) = state.get() else {
            return ().into_any();
        };
        let positions = model::positions(&data);
        previous.update_value(|keys| {
            selected.update(|ids| {
                if !ids.is_empty() {
                    *ids = model::refreshed_selection(keys, ids, &positions);
                }
            });
            *keys = positions.iter().map(|p| p.key.clone()).collect();
        });
        let losses = StoredValue::new(model::losses(&positions));
        let positions = StoredValue::new(positions);
        let visible = Memo::new(move |_| {
            positions.with_value(|rows| {
                query.with(|q| model::visible_positions(rows, q, sort.key.get(), sort.order.get()))
            })
        });
        let tax = {
            let data = data.clone();
            let date = sale_date.clone();
            Memo::new(move |_| data.settlement_tax(&date, after_close.get()))
        };
        let sale = Memo::new(move |_| {
            positions.with_value(|rows| {
                selected.with(|ids| model::sale(&data, &sale_date, after_close.get(), rows, ids))
            })
        });
        view! {
            <SalePanel sort=sort positions=positions visible=visible query=query selected=selected
                losses=losses sale=sale tax=tax active=active />
        }
        .into_any()
    }
}
