mod sale;
mod table;

pub(crate) use sale::SalePanel;
pub(crate) use table::PerformanceTable;

use crate::features::asset_balance::{self, DialogSortSection, ListSort, SortTarget};
use crate::features::performance::{self, Column, Row};
use crate::ui::button::TabButton;
use crate::ui::dialog::DialogStack;
use crate::ui::labels;
use crate::ui::page_skeleton::{SkeletonSearch, SkeletonSummary, SkeletonTabs};
use crate::ui::search_controls::{SearchBox, SearchCount, SearchTextInput};
use crate::ui::search_dialog::{SearchDialog, SearchDialogQuerySection};
use crate::ui::search_entry::{MobileSearchEntryShell, SearchCountAndClear};
use crate::ui::segmented::Segmented;
use crate::ui::summary::{MetricRow, SummaryItem, SummarySize, SummaryTone};
use crate::ui::underline_tabs::{self, SwipeMotion};
use leptos::prelude::*;
use rust_decimal::Decimal;
use shared::security_performance::Pnl;

#[component]
pub(crate) fn PerformanceTabs(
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
                            {label}
                        </TabButton>
                    }).collect_view()}
                <span class="tab-swipe-ink" data-on=move || motion.dragging.get().to_string()></span>
            </div>
        </SkeletonTabs>
    }
}

fn metric(label: &str, value: Option<Decimal>, signed: bool) -> MetricRow {
    let (value, tone) = if signed {
        (
            asset_balance::format_signed_valuation_amount(value),
            asset_balance::valuation_tone(value),
        )
    } else {
        (
            asset_balance::format_valuation_amount(value),
            SummaryTone::Neutral,
        )
    };
    MetricRow {
        label: label.to_string(),
        value,
        tone,
        pc_note: String::new(),
        mobile_rate: String::new(),
        rate_tone: SummaryTone::Neutral,
    }
}

pub(crate) fn totals(
    pnl: Pnl,
    start: Option<(i32, u32)>,
    price_as_of: Option<&str>,
) -> impl IntoView + use<> {
    let period = start.map_or_else(String::new, |(y, m)| labels::performance_period(y, m));
    let date = labels::price_as_of(price_as_of);
    let total = pnl.total();
    view! {
        <SkeletonSummary>
            <section class="summary-band" aria-label=labels::SUMMARY>
                <div class="summary-band-grid" data-testid="performance-summary">
                    <dl class="summary-band-items summary-band-rows performance-totals">
                        <SummaryItem label=labels::PURCHASE_AMOUNT label_note=period
                            value=asset_balance::format_row_valuation_amount(pnl.purchase) />
                        <SummaryItem label=labels::SALES
                            value=asset_balance::format_row_valuation_amount(Some(pnl.sales)) />
                        <SummaryItem label=labels::DIVIDENDS
                            value=asset_balance::format_row_valuation_amount(Some(pnl.dividends)) />
                        <SummaryItem label=labels::MARKET_VALUE label_note=date
                            value=asset_balance::format_row_valuation_amount(pnl.market) />
                        <SummaryItem label=labels::PERFORMANCE_TOTAL size=SummarySize::Primary
                            value=asset_balance::format_signed_row_valuation_amount(total)
                            tone=asset_balance::valuation_tone(total) />
                    </dl>
                </div>
            </section>
        </SkeletonSummary>
    }
}

#[component]
pub(crate) fn Search(
    query: RwSignal<String>,
    status: RwSignal<String>,
    sort: ListSort<Column>,
    count: usize,
    rows: Memo<Vec<Row>>,
    clear: Callback<()>,
) -> impl IntoView {
    let open = RwSignal::new(false);
    let filtered = move || rows.with(Vec::len);
    let placeholder = labels::search_placeholder(labels::RECEIPT_SEARCH_TARGET);
    view! {
        <SkeletonSearch>
            <SearchBox class="hidden lg:flex">
                <SearchTextInput placeholder=labels::search_placeholder(labels::RECEIPT_SEARCH_TARGET) value=move || query.get()
                    on_input=move |q| query.set(q) />
            </SearchBox>
            <MobileSearchEntryShell entry_testid="performance-sort" search_label=labels::SEARCH
                placeholder=placeholder value=Signal::derive(move || query.get())
                on_input=Callback::new(move |q| query.set(q)) search_input_testid="performance-input"
                sort_summary=Signal::derive(move || labels::sort_summary(sort.key.get().label(), sort.order.get().label()))
                open=open>
                <SearchCount filtered=filtered total=move || count />
            </MobileSearchEntryShell>
            {move || open.get().then(|| view! { <SortDialog query=query sort=sort open=open /> })}
            <div class="mt-2 flex flex-wrap items-center justify-between gap-2">
                <Segmented options=&[("", labels::ALL),("held",labels::HELD),("sold",labels::SOLD)]
                    value=status on_change=move |s| status.set(s) aria_label=labels::HOLDING_STATUS />
                <div class="hidden lg:block">
                    <SearchCountAndClear filtered=filtered total=move || count
                        clear_disabled=move || query.with(String::is_empty) && status.with(String::is_empty)
                        on_clear=move || clear.run(()) />
                </div>
            </div>
        </SkeletonSearch>
    }
}

#[component]
fn SortDialog(
    query: RwSignal<String>,
    sort: ListSort<Column>,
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
        <SearchDialog title=labels::SEARCH_AND_SORT on_close=move || open.set(false)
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
