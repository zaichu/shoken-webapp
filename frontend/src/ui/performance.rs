mod sale;
mod table;

pub(crate) use sale::SalePanel;
pub(crate) use table::PerformanceTable;

use crate::features::asset_balance::{self, DialogSortSection, ListSort, SortTarget};
use crate::features::performance::{self, Column, Row};
use crate::ui::button::TabButton;
use crate::ui::dialog::DialogStack;
use crate::ui::labels;
use crate::ui::more_link::MoreLink;
use crate::ui::page_skeleton::{SkeletonNote, SkeletonSearch, SkeletonSummary, SkeletonTabs};
use crate::ui::search_controls::{AddConditionRow, SearchBox, SearchCount, SearchTextInput};
use crate::ui::search_dialog::{SearchDialog, SearchDialogQuerySection};
use crate::ui::search_entry::{MobileSearchEntryShell, SearchCountAndClear};
use crate::ui::segmented::Segmented;
use crate::ui::summary::{SummaryBand, SummaryItem};
use crate::ui::underline_tabs::{self, SwipeMotion};
use leptos::prelude::*;
use shared::security_performance::Pnl;

#[component]
pub(crate) fn PerformanceTabs(
    counts: Memo<Option<[usize; 2]>>,
    current: RwSignal<usize>,
    pick: Callback<usize>,
    motion: SwipeMotion,
    suffix: &'static str,
) -> impl IntoView {
    let list = NodeRef::<leptos::html::Div>::new();
    Effect::new(move || {
        if let Some(list) = list.get() {
            motion.dragging.track();
            underline_tabs::place_ink(&list, current.get(), motion.progress.get());
        }
    });
    view! {
        <SkeletonTabs>
            <div class="page-tab-list grid-cols-2" role="tablist" aria-label=labels::PERFORMANCE_TITLE
                data-swiping=move || motion.dragging.get().to_string() node_ref=list>
                {performance::TABS.into_iter().zip([labels::BY_SECURITY,labels::SIMULATE_SALE]).enumerate()
                    .map(|(index, (tab, label))| view! {
                        <TabButton id=format!("tab-{tab}{suffix}") controls=format!("panel-{tab}")
                            selected=move || current.get() == index
                            on_click=move |_| pick.run(index)
                            on_keydown=move |event| {
                                if let Some(next) = underline_tabs::next_tab_index(performance::TABS.len(),index,&event.key()) {
                                    event.prevent_default();
                                    pick.run(next);
                                    underline_tabs::focus_tab_by_id_after_paint(format!("tab-{}{suffix}",performance::TABS[next]));
                                }
                            }>
                            {move || counts.get().map_or_else(|| label.to_string(), |items| labels::tab_with_count(label, items[index]))}
                        </TabButton>
                    }).collect_view()}
                <span class="tab-swipe-ink" data-on=move || motion.dragging.get().to_string()></span>
            </div>
        </SkeletonTabs>
    }
}

pub(crate) fn csv_link() -> impl IntoView {
    view! {
        <a class="page-secondary-link-sm max-lg:hidden" href="/csv">{labels::CSV_MANAGE_TITLE}</a>
        <span class="lg:hidden"><MoreLink href="/csv" label=labels::CSV_MANAGE_TITLE /></span>
    }
}

pub(crate) fn loading(sale: bool) -> impl IntoView {
    let condition = if sale { "h-11" } else { "h-11.5 lg:h-9.5" };
    view! {
        <div role="status" data-testid="list-skeleton">
            <span class="sr-only">{labels::LIST_LOADING_MESSAGE}</span>
            <div aria-hidden="true" class="animate-pulse">
                <div class:max-lg:hidden=sale>
                    <SkeletonSummary>
                        <div class="summary-band summary-compact">
                            <div class="summary-band-grid">
                                <div class="summary-band-items flex gap-4 max-lg:flex-col max-lg:gap-0">
                                    {(0..if sale { 4 } else { 5 }).map(|_| view! {
                                        <div class="flex items-center lg:flex-1 max-lg:h-7 max-lg:last:mt-1 max-lg:last:h-7.5">
                                            <div class="h-4 w-full rounded bg-fill"></div>
                                        </div>
                                    }).collect_view()}
                                </div>
                            </div>
                        </div>
                    </SkeletonSummary>
                    {sale.then(|| view! { <SkeletonNote><span class="block h-4 w-1/2 rounded bg-fill"></span></SkeletonNote> })}
                </div>
                <SkeletonSearch>
                    <div class="h-12 rounded-lg bg-fill lg:h-12.5"></div>
                    <div class="mt-2 h-12 rounded-lg bg-fill lg:hidden"></div>
                    <AddConditionRow><div class=format!("w-1/2 rounded-lg bg-fill {condition}")></div></AddConditionRow>
                </SkeletonSearch>
                <div class="asset-list-surface grid gap-4 p-4">
                    {(0..6).map(|_| view! { <div class="h-6 rounded bg-fill"></div> }).collect_view()}
                </div>
            </div>
        </div>
    }
}

pub(crate) fn totals(
    pnl: Pnl,
    max_digits: usize,
    start: Option<(i32, u32)>,
    price_as_of: Option<&str>,
) -> impl IntoView + use<> {
    let period = start.map_or_else(String::new, |(y, m)| labels::performance_period(y, m));
    let date = labels::price_as_of(price_as_of);
    let total = pnl.total();
    view! {
        <SkeletonSummary>
            <section class="summary-band summary-compact" aria-label=labels::SUMMARY>
                <SummaryBand max_digits=max_digits primary_label=labels::PERFORMANCE_TOTAL
                    primary_value=asset_balance::format_signed_row_valuation_amount(total)
                    primary_tone=asset_balance::valuation_tone(total) testid_band="performance-summary">
                    <SummaryItem label=labels::PURCHASE_AMOUNT label_note=period.clone()
                        value=asset_balance::format_row_valuation_amount(pnl.purchase) />
                    <SummaryItem label=labels::RECEIVED_SALES
                        value=asset_balance::format_row_valuation_amount(Some(pnl.sales)) />
                    <SummaryItem label=labels::RECEIVED_DIVIDEND_AFTER_TAX
                        value=asset_balance::format_row_valuation_amount(Some(pnl.dividends)) />
                    <SummaryItem label=labels::MARKET_VALUE label_note=date.clone()
                        value=asset_balance::format_row_valuation_amount(pnl.market) />
                </SummaryBand>
            </section>
        </SkeletonSummary>
    }
}

#[component]
pub(crate) fn Search(
    query: RwSignal<String>,
    status: RwSignal<String>,
    sort: ListSort<Column>,
    count: Memo<usize>,
    rows: Memo<Vec<Row>>,
    clear: Callback<()>,
) -> impl IntoView {
    view! {
        <ListSearch query=query sort=sort count=count filtered=Signal::derive(move || rows.with(Vec::len))
            clear_disabled=Signal::derive(move || query.with(String::is_empty) && status.with(String::is_empty))
            clear=clear entry="performance-sort" input="performance-input">
            <Segmented options=&[("", labels::ALL),("held",labels::HELD),("sold",labels::SOLD)]
                class="segmented segmented-equal max-lg:flex-1"
                value=status on_change=move |s| status.set(s) aria_label=labels::HOLDING_STATUS />
        </ListSearch>
    }
}

#[component]
fn ListSearch<K: SortTarget>(
    query: RwSignal<String>,
    sort: ListSort<K>,
    count: Memo<usize>,
    filtered: Signal<usize>,
    clear_disabled: Signal<bool>,
    clear: Callback<()>,
    entry: &'static str,
    input: &'static str,
    children: Children,
) -> impl IntoView {
    let open = RwSignal::new(false);
    let placeholder = labels::search_placeholder(labels::RECEIPT_SEARCH_TARGET);
    view! {
        <SkeletonSearch>
            <SearchBox class="hidden lg:flex">
                <SearchTextInput placeholder=labels::search_placeholder(labels::RECEIPT_SEARCH_TARGET) value=move || query.get()
                    on_input=move |q| query.set(q) />
            </SearchBox>
            <MobileSearchEntryShell entry_testid=entry search_label=labels::SEARCH
                placeholder=placeholder value=Signal::derive(move || query.get())
                on_input=Callback::new(move |q| query.set(q)) search_input_testid=input
                sort_summary=Signal::derive(move || labels::sort_summary(sort.key.get().label(), sort.order.get().label()))
                open=open />
            {move || open.get().then(|| view! { <SortDialog query=query sort=sort open=open /> })}
            <AddConditionRow>
                {children()}
                <div class="ml-auto lg:hidden">
                    <SearchCount filtered=move || filtered.get() total=move || count.get() />
                </div>
                <div class="hidden lg:contents">
                    <SearchCountAndClear filtered=move || filtered.get() total=move || count.get()
                        clear_disabled=move || clear_disabled.get()
                        on_clear=move || clear.run(()) />
                </div>
            </AddConditionRow>
        </SkeletonSearch>
    }
}

#[component]
fn SortDialog<K: SortTarget>(
    query: RwSignal<String>,
    sort: ListSort<K>,
    open: RwSignal<bool>,
) -> impl IntoView {
    let draft = RwSignal::new(query.get_untracked());
    let draft_sort = ListSort {
        options: sort.options,
        key: RwSignal::new(sort.key.get_untracked()),
        order: RwSignal::new(sort.order.get_untracked()),
    };
    let apply = move || {
        query.set(draft.get_untracked());
        sort.key.set(draft_sort.key.get_untracked());
        sort.order.set(draft_sort.order.get_untracked());
        open.set(false);
    };
    view! {
        <SearchDialog title=labels::SORT_BY on_close=move || open.set(false)
            on_search=apply on_clear=move || draft.set(String::new())>
            <DialogStack>
                <SearchDialogQuerySection placeholder=labels::search_placeholder(labels::RECEIPT_SEARCH_TARGET)
                    value=move || draft.get() on_input=move |value| draft.set(value)
                    on_enter=Callback::new(move |()| apply()) />
                <DialogSortSection sort=draft_sort />
            </DialogStack>
        </SearchDialog>
    }
}
