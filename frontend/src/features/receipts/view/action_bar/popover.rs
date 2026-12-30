use super::super::years::{ReviewYear, Years};
use super::condition::{ConditionControls, ConditionKind, SearchCategories, search_category_memos};
use super::search_row::{ClearAllButton, ReceiptSearchCount, SecuritiesInput};
use crate::features::receipts::filter::{ReceiptSearch, SearchKey};
use crate::features::receipts::{ReceiptsStore, ReceiptsTab};
use crate::support::list_search::SearchOption;
use crate::support::period::Period;
use crate::ui::labels;
use crate::ui::period::PeriodPopover;
use crate::ui::search_controls::{
    AddConditionButton, ConditionFields, ConditionOptionList, ConditionPanel, ConditionValue,
    MultiChoicePanel,
};
use crate::ui::search_entry::PcSearchEntry;
use leptos::prelude::*;

pub(crate) fn apply_period_draft(search: RwSignal<ReceiptSearch>, period: Period) {
    search.update(|s| s.selected_queries.period = period);
}

#[component]
fn ReceiptAddConditionButton(
    search: RwSignal<ReceiptSearch>,
    kind: ConditionKind,
    open: RwSignal<Option<ConditionKind>>,
    node_ref: NodeRef<leptos::html::Button>,
) -> impl IntoView {
    let is_open = move || open.get() == Some(kind);
    view! {
        <AddConditionButton
            label=kind.label()
            value=Memo::new(move |_| search.with(|s| {
                let selected = &s.selected_queries;
                match kind {
                    ConditionKind::Period => ConditionValue::period(&selected.period.query),
                    ConditionKind::Account => ConditionValue::choices(&selected.accounts.iter().map(String::as_str).collect::<Vec<_>>()),
                    ConditionKind::Product => ConditionValue::choices(&[selected.products.as_str()]),
                }
            }))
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
    let selected_accounts =
        Memo::new(move |_| search.with(|s| s.selected_queries.accounts.clone()));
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
        ConditionKind::Account => view! {
            <MultiChoicePanel label=kind.label() options=accounts selected=selected_accounts
                on_toggle=move |value| search.update(|s| s.select_quick(SearchKey::Accounts, value))
                on_close=close />
        }.into_any(),
        ConditionKind::Product => {
            view! {
                <ConditionPanel title=kind.title() on_close=close>
                    <ConditionOptionList options=products selected=selected_products on_toggle=move |value| select_option(SearchKey::Products, value) />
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
    search: RwSignal<ReceiptSearch>,
    reviewing: Memo<bool>,
    accounts: Memo<Vec<SearchOption>>,
    products: Memo<Vec<SearchOption>>,
    controls: ConditionControls,
) -> impl IntoView {
    let button = move |kind, node_ref| {
        view! {
            <ReceiptAddConditionButton search kind=kind open=controls.open node_ref=node_ref />
        }
    };
    let optional = move |kind, node_ref, options: Memo<Vec<SearchOption>>| {
        move || (!options.read().is_empty()).then(|| button(kind, node_ref))
    };
    view! {
        <ConditionFields
            period=move || move || (!reviewing.get()).then(|| button(ConditionKind::Period, controls.period_ref))
            account=move || optional(ConditionKind::Account, controls.account_ref, accounts)
            extra=move || optional(ConditionKind::Product, controls.product_ref, products)
        />
    }
}

#[component]
pub fn ReceiptsSearchBar(
    placeholder: &'static str,
    store: ReceiptsStore,
    #[prop(into)] tab: Signal<ReceiptsTab>,
    count: Memo<Option<(usize, usize)>>,
    reviewing: Memo<bool>,
    review_years: Years,
    children: Children,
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
        <PcSearchEntry
            label=labels::RECEIPT_SEARCH_REGION
            input=move || view! {
                <SecuritiesInput placeholder search=search />
            }
            count=move || view! { <ReceiptSearchCount reviewing count=count testid="receipts-search-count" /> }
            clear=move || view! { <ClearAllButton reviewing search=search has_years=has_years /> }
            link=children
        >
            <Show when=move || reviewing.get()><ReviewYear years=review_years /></Show>
            <ConditionButtons search reviewing accounts=accounts products=products controls=controls />
            {move || {
                controls.open.get().filter(|kind| *kind != ConditionKind::Period || !reviewing.get()).map(|kind| {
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
        </PcSearchEntry>
    }
}
