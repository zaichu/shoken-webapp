use super::condition::search_category_memos;
use super::search_row::{ConditionTags, ReceiptSearchCount};
use crate::features::receipts::filter::{ReceiptSearch, ReceiptSortOrder, SearchKey};
use crate::features::receipts::{ReceiptsStore, ReceiptsTab};
use crate::support::list_search::SearchOption;
use crate::support::period::Period;
use crate::ui::labels;
use crate::ui::more_link::MoreLink;
use crate::ui::period::PeriodDraftContent;
use crate::ui::search_dialog::{
    SearchDialog, SearchDialogPeriod, SearchDialogSelectField, SearchDialogSortSection, SortSelect,
};
use crate::ui::search_entry::{MobileSearchEntryShell, SearchMetaRow};
use leptos::prelude::*;

pub(crate) fn apply_receipt_sheet_draft(search: RwSignal<ReceiptSearch>, draft: &ReceiptSearch) {
    search.set(draft.clone());
}

pub(crate) fn clear_receipt_dialog_draft(draft: RwSignal<ReceiptSearch>, has_years: bool) {
    draft.update(|s| s.clear(has_years));
}

#[component]
fn DialogConditionSection(
    draft: RwSignal<ReceiptSearch>,
    period: RwSignal<Period>,
    years: Memo<Vec<SearchOption>>,
    products: Memo<Vec<SearchOption>>,
    accounts: Memo<Vec<SearchOption>>,
    has_years: impl Fn() -> bool + Copy + 'static + Send + Sync,
) -> impl IntoView {
    let account_value = Memo::new(move |_| draft.with(|s| s.selected_queries.accounts.clone()));
    let product_value = Memo::new(move |_| draft.with(|s| s.selected_queries.products.clone()));
    view! {
        <SearchDialogPeriod>
            <PeriodDraftContent draft=period years=years has_years=has_years />
        </SearchDialogPeriod>
        {move || {
            (!accounts.get().is_empty())
                .then(|| {
                    view! {
                        <SearchDialogSelectField
                            label=labels::ACCOUNT
                            testid="receipts-dialog-account"
                            value=account_value
                            options=accounts
                            on_select=move |next: String| {
                                draft.update(|s| {
                                    if next.is_empty() {
                                        s.clear_key(SearchKey::Accounts, has_years());
                                    } else {
                                        s.selected_queries.accounts = next;
                                        s.rebuild_query();
                                    }
                                });
                            }
                        />
                    }
                })
        }}
        {move || {
            (!products.get().is_empty())
                .then(|| {
                    view! {
                        <SearchDialogSelectField
                            label=labels::PRODUCT
                            testid="receipts-dialog-product"
                            value=product_value
                            options=products
                            on_select=move |next: String| {
                                draft.update(|s| {
                                    if next.is_empty() {
                                        s.clear_key(SearchKey::Products, has_years());
                                    } else {
                                        s.selected_queries.products = next;
                                        s.rebuild_query();
                                    }
                                });
                            }
                        />
                    }
                })
        }}
    }
}

#[component]
fn ReceiptDialogFields(
    draft: RwSignal<ReceiptSearch>,
    period: RwSignal<Period>,
    draft_order: RwSignal<ReceiptSortOrder>,
    #[prop(into)] tab: Signal<ReceiptsTab>,
    years: Memo<Vec<SearchOption>>,
    products: Memo<Vec<SearchOption>>,
    accounts: Memo<Vec<SearchOption>>,
    has_years: impl Fn() -> bool + Copy + 'static + Send + Sync,
) -> impl IntoView {
    let target = SortSelect {
        testid: "receipts-dialog-sort-target",
        value: "date".into(),
        options: vec![("date", Signal::derive(move || tab.get().date_label()))],
        on_change: Callback::new(|_| {}),
    };
    let order = SortSelect {
        testid: "receipts-dialog-sort-order",
        value: Signal::derive(move || draft_order.get().value().to_string()),
        options: [ReceiptSortOrder::Newest, ReceiptSortOrder::Oldest]
            .map(|order| (order.value(), order.label().into()))
            .into(),
        on_change: Callback::new(move |next: String| {
            if let Some(order) = ReceiptSortOrder::from_value(&next) {
                draft_order.set(order);
            }
        }),
    };
    view! {
        <DialogConditionSection
            draft=draft
            period=period
            years=years
            products=products
            accounts=accounts
            has_years=has_years
        />
        <SearchDialogSortSection target=target order=order />
    }
}

#[component]
fn ReceiptSearchDialog(
    search: RwSignal<ReceiptSearch>,
    sort_order: RwSignal<ReceiptSortOrder>,
    #[prop(into)] tab: Signal<ReceiptsTab>,
    years: Memo<Vec<SearchOption>>,
    products: Memo<Vec<SearchOption>>,
    accounts: Memo<Vec<SearchOption>>,
    has_years: impl Fn() -> bool + Copy + 'static + Send + Sync,
    on_close: impl Fn() + Copy + 'static + Send + Sync,
) -> impl IntoView {
    let draft = RwSignal::new(search.get_untracked());
    let period = RwSignal::new(search.with_untracked(|s| s.selected_queries.period.clone()));
    let draft_order = RwSignal::new(sort_order.get_untracked());
    let do_search = move || {
        let mut next = draft.get_untracked();
        next.selected_queries.period = period.get_untracked();
        apply_receipt_sheet_draft(search, &next);
        sort_order.set(draft_order.get_untracked());
        on_close();
    };
    let years_flag = has_years();
    let do_clear = move || {
        clear_receipt_dialog_draft(draft, years_flag);
        period.set(Period::new(years_flag));
    };
    view! {
        <SearchDialog
            on_close=on_close
            on_search=do_search
            on_clear=do_clear
            testid="receipts-search-sheet"
        >
            <ReceiptDialogFields
                draft=draft
                period=period
                draft_order=draft_order
                tab=tab
                years=years
                products=products
                accounts=accounts
                has_years=has_years
            />
        </SearchDialog>
    }
}

#[component]
pub fn ReceiptsMobileSearchEntry(
    store: ReceiptsStore,
    count: Memo<Option<(usize, usize)>>,
) -> impl IntoView {
    let tab = store.active_tab;
    let search = store.search;
    let sort_order = store.sort_order;
    let open = RwSignal::new(false);

    let categories = search_category_memos(store, tab.into());
    let years = categories.years;
    let products = categories.products;
    let accounts = categories.accounts;
    let has_years = move || categories.has_years();
    let close = move || open.set(false);
    view! {
        <MobileSearchEntryShell
            entry_testid="receipts-search-sheet-entry"
            search_label=labels::SEARCH.to_string()
            placeholder=labels::SECURITY_SEARCH_TARGET
            value=Signal::derive(move || search.with(|s| s.selected_queries.securities.clone()))
            on_input=Callback::new(move |value| search.update(|s| s.set_securities_query(value)))
            search_input_testid="receipts-search-input-inline"
            open=open
        >
            <ConditionTags search=search has_years=has_years />
            <SearchMetaRow>
                <ReceiptSearchCount count=count testid="receipts-search-count-mobile" />
                <MoreLink
                    href="/csv"
                    label=labels::CSV_MANAGE_TITLE.to_string()
                    testid="receipts-csv-link".to_string()
                />
            </SearchMetaRow>
        </MobileSearchEntryShell>
        {move || {
            open.get()
                .then(|| {
                    view! {
                        <ReceiptSearchDialog
                            search=search
                            sort_order=sort_order
                            tab=tab
                            years=years
                            products=products
                            accounts=accounts
                            has_years=has_years
                            on_close=close
                        />
                    }
                })
        }}
    }
}
