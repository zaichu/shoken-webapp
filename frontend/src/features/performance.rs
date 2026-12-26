mod model;
mod store;

use crate::features::asset_balance::{ListSort, SortOrder};
use crate::ui::asset_balance::AssetEmptyPanel;
use crate::ui::labels;
use crate::ui::page_frame::PageFrame;
use crate::ui::performance::{self, PerformanceTable, PerformanceTabs, SalePanel, Search};
use crate::ui::state::{ListSkeleton, ListSkeletonVariant, LoadRetry};
use crate::ui::underline_tabs::{self, SwipeArea, SwipeMotion};
use leptos::prelude::*;
pub(crate) use model::{Column, Position, Row, Sale, SaleColumn};
use shared::security_performance::{Pnl, SecurityPerformanceResponse};
use std::collections::HashSet;
use std::sync::Arc;

pub(crate) const TABS: [&str; 2] = ["securities", "sale"];

#[component]
pub fn PerformancePage() -> impl IntoView {
    let (state, retry) = store::load();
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
                            {move || match state.get() {
                                store::State::Loading => view! { <ListSkeleton variant=ListSkeletonVariant::Table /> }.into_any(),
                                store::State::Failed(message) => view! { <LoadRetry message=message on_retry=move || retry.notify() /> }.into_any(),
                                store::State::Ready(data, _) if data.securities.is_empty() => view! { <AssetEmptyPanel /> }.into_any(),
                                store::State::Ready(data, sale_date) => if i == 0 {
                                    view! { <Securities data=data /> }.into_any()
                                } else {
                                    view! { <Simulation data=data sale_date=sale_date /> }.into_any()
                                }
                            }}
                        </section>
                    }).collect_view()}
                </div>
            </SwipeArea>
        </PageFrame>
    }
}

#[component]
fn Securities(data: Arc<SecurityPerformanceResponse>) -> impl IntoView {
    let query = RwSignal::new(String::new());
    let status = RwSignal::new(String::new());
    let sort = ListSort {
        options: &Column::ALL,
        key: RwSignal::new(Column::Total),
        order: RwSignal::new(SortOrder::Desc),
    };
    let start = model::first_month(&data);
    let all: Vec<_> = data.securities.iter().map(Row::from).collect();
    let count = all.len();
    let full = Pnl::sum(all.iter().map(|r| r.pnl));
    let market = all.iter().filter_map(|r| r.pnl.market).sum();
    let max_digits = crate::ui::summary::amount_digits([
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
    ]);
    let all = StoredValue::new(all);
    let rows = Memo::new(move |_| {
        all.with_value(|all| {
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
                .filter_map(|r| r.price_as_of.as_ref())
                .min()
                .cloned()
        })
    });
    let clear = Callback::new(move |()| {
        query.set(String::new());
        status.set(String::new());
    });
    view! {
        {move || performance::totals(totals.get(), max_digits, start, price_as_of.get().as_deref())}
        <Search query=query status=status sort=sort count=count rows=rows clear=clear />
        <PerformanceTable all=all rows=rows price_as_of=price_as_of sort=sort clear=clear />
    }
}

#[component]
fn Simulation(data: Arc<SecurityPerformanceResponse>, sale_date: String) -> impl IntoView {
    let positions = model::positions(&data);
    let Some(tax) = data.settlement_tax(&sale_date) else {
        return ().into_any();
    };
    if positions.is_empty() {
        return view! { <AssetEmptyPanel /> }.into_any();
    }
    let sort = ListSort {
        options: &SaleColumn::ALL,
        key: RwSignal::new(SaleColumn::Pnl),
        order: RwSignal::new(SortOrder::Asc),
    };
    let losses = StoredValue::new(model::losses(&positions));
    let selected = RwSignal::new(HashSet::new());
    let positions = StoredValue::new(positions);
    let query = RwSignal::new(String::new());
    let visible = Memo::new(move |_| {
        positions.with_value(|rows| {
            query.with(|q| model::visible_positions(rows, q, sort.key.get(), sort.order.get()))
        })
    });
    let sale = Memo::new(move |_| {
        positions.with_value(|rows| selected.with(|ids| model::sale(&data, &sale_date, rows, ids)))
    });
    view! {
        <SalePanel sort=sort positions=positions visible=visible query=query selected=selected
            losses=losses sale=sale tax=tax />
    }
    .into_any()
}
