use super::condition::{ConditionControls, ConditionKind, SearchCategories, search_category_memos};
use super::search_row::{ClearAllButton, ConditionTags, ReceiptSearchCount, SecuritiesInput};
use crate::features::receipts::filter::{ReceiptSearch, SearchKey};
use crate::features::receipts::{ReceiptsStore, ReceiptsTab};
use crate::support::list_search::SearchOption;
use crate::support::period::Period;
use crate::ui::period::PeriodPopover;
use crate::ui::search_controls::{
    AddConditionButton, AddConditionRow, ConditionOptionList, ConditionPanel, ConditionRowEnd,
    SearchBox,
};
use leptos::prelude::*;

pub(crate) fn apply_period_draft(search: RwSignal<ReceiptSearch>, period: Period) {
    search.update(|s| s.selected_queries.period = period);
}

#[component]
fn ReceiptAddConditionButton(
    kind: ConditionKind,
    open: RwSignal<Option<ConditionKind>>,
    node_ref: NodeRef<leptos::html::Button>,
) -> impl IntoView {
    let is_open = move || open.get() == Some(kind);
    view! {
        <AddConditionButton
            label=kind.label()
            expanded=move || open.get() == Some(kind)
            node_ref=node_ref
            on_click=move || {
                if is_open() {
                    open.set(None);
                } else {
                    open.set(Some(kind));
                }
            }
        />
    }
}

#[component]
fn ConditionPopover(
    kind: ConditionKind,
    search: RwSignal<ReceiptSearch>,
    years: Memo<Vec<SearchOption>>,
    products: Memo<Vec<SearchOption>>,
    accounts: Memo<Vec<SearchOption>>,
    on_close: impl Fn(ConditionKind) + Copy + 'static + Send + Sync,
) -> impl IntoView {
    let select_option = move |key: SearchKey, value: String| {
        search.update(|s| s.select_quick(key, value));
        on_close(kind);
    };
    let selected_accounts = single_selected(search, |s| s.selected_queries.accounts.clone());
    let selected_products = single_selected(search, |s| s.selected_queries.products.clone());

    let close = move || on_close(kind);
    match kind {
        ConditionKind::Period => view! {
            <PeriodPopover
                period=search.with_untracked(|s| s.selected_queries.period.clone())
                years=years
                on_apply=move |period| apply_period_draft(search, period)
                on_close=close
            />
        }
        .into_any(),
        ConditionKind::Account | ConditionKind::Product => {
            let (options, selected, key) = if kind == ConditionKind::Account {
                (accounts, selected_accounts, SearchKey::Accounts)
            } else {
                (products, selected_products, SearchKey::Products)
            };
            view! {
                <ConditionPanel title=kind.title() on_close=close>
                    <ConditionOptionList options=options selected=selected on_toggle=move |value| select_option(key, value) />
                </ConditionPanel>
            }.into_any()
        }
    }
}

fn single_selected(
    search: RwSignal<ReceiptSearch>,
    get: fn(&ReceiptSearch) -> String,
) -> Memo<Vec<String>> {
    Memo::new(move |_| {
        let value = search.with(get);
        if value.is_empty() {
            Vec::new()
        } else {
            vec![value]
        }
    })
}

#[component]
fn ConditionButtons(
    accounts: Memo<Vec<SearchOption>>,
    products: Memo<Vec<SearchOption>>,
    controls: ConditionControls,
) -> impl IntoView {
    view! {
        <ReceiptAddConditionButton kind=ConditionKind::Period open=controls.open node_ref=controls.period_ref />
        {move || {
            (!accounts.get().is_empty()).then(|| {
                view! {
                    <ReceiptAddConditionButton kind=ConditionKind::Account open=controls.open node_ref=controls.account_ref />
                }
            })
        }}
        {move || {
            (!products.get().is_empty()).then(|| {
                view! {
                    <ReceiptAddConditionButton kind=ConditionKind::Product open=controls.open node_ref=controls.product_ref />
                }
            })
        }}
    }
}

#[component]
pub fn ReceiptsSearchBar(
    store: ReceiptsStore,
    #[prop(into)] tab: Signal<ReceiptsTab>,
    count: Memo<Option<(usize, usize)>>,
    #[prop(optional, default = "h-4 w-4")] icon_size: &'static str,
) -> impl IntoView {
    let search = store.search;
    let SearchCategories {
        years,
        products,
        accounts,
    } = search_category_memos(store, tab);
    let has_years = move || !years.get().is_empty();

    let controls = ConditionControls::new();
    let on_close = move |kind: ConditionKind| controls.finish(kind);

    view! {
        <div class="pc-search-area no-print">
            <SearchBox icon_size=icon_size>
                <ConditionTags search=search has_years=has_years />
                <SecuritiesInput search=search />
            </SearchBox>
            <AddConditionRow show_label=true>
                <ConditionButtons accounts=accounts products=products controls=controls />
                {move || {
                    controls.open.get().map(|kind| {
                        view! {
                            <ConditionPopover
                                kind=kind
                                search=search
                                years=years
                                products=products
                                accounts=accounts
                                on_close=on_close
                            />
                        }
                    })
                }}
                <ConditionRowEnd>
                    <ReceiptSearchCount count=count testid="receipts-search-count" />
                    <ClearAllButton search=search has_years=has_years />
                </ConditionRowEnd>
            </AddConditionRow>
        </div>
    }
}
