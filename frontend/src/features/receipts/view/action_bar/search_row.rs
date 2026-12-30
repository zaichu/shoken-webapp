use super::condition::condition_count;
use crate::features::receipts::filter::{ReceiptSearch, SearchKey};
use crate::support::period;
use crate::ui::labels;
use crate::ui::search_controls::{
    ConditionFields, SearchClearButton, SearchCount, SearchTag, SearchTextInput,
};
use leptos::prelude::*;

#[component]
pub(crate) fn ConditionTags(
    reviewing: Memo<bool>,
    search: RwSignal<ReceiptSearch>,
    has_years: impl Fn() -> bool + Copy + 'static + Send + Sync,
) -> impl IntoView {
    let date_value = Memo::new(move |_| {
        search.with(|s| period::date_tag_text(&s.selected_queries.period.query))
    });
    let products_value = Memo::new(move |_| search.with(|s| s.selected_queries.products.clone()));
    let accounts_value = Memo::new(move |_| {
        search.with(|s| {
            s.selected_queries
                .accounts
                .join(labels::CONDITION_SEPARATOR)
        })
    });
    view! {
        <ConditionFields
            period=move || view! {
                <div class="contents" class:review-period-space=move || reviewing.get()>
                    <SearchTag label=labels::PERIOD value=date_value
                        on_clear=move || search.update(|s| s.clear_key(SearchKey::Date, has_years())) />
                </div>
            }
            account=move || view! {
                <SearchTag label=labels::ACCOUNT value=accounts_value
                    on_clear=move || search.update(|s| s.clear_key(SearchKey::Accounts, has_years())) />
            }
            extra=move || view! {
                <SearchTag label=labels::PRODUCT value=products_value
                    on_clear=move || search.update(|s| s.clear_key(SearchKey::Products, has_years())) />
            }
        />
    }
}

#[component]
pub(crate) fn SecuritiesInput(
    placeholder: &'static str,
    search: RwSignal<ReceiptSearch>,
) -> impl IntoView {
    view! {
        <SearchTextInput
            placeholder
            value=move || search.with(|s| s.selected_queries.securities.clone())
            on_input=move |value| search.update(|s| s.set_securities_query(value))
        />
    }
}

#[component]
pub(crate) fn ReceiptSearchCount(
    reviewing: Memo<bool>,
    count: Memo<Option<(usize, usize)>>,
    #[prop(optional)] testid: Option<&'static str>,
) -> impl IntoView {
    move || {
        count.get().map(|(filtered, total)| {
            let testid = testid.unwrap_or("");
            if reviewing.get() {
                view! { <SearchCount total=move || filtered testid /> }.into_any()
            } else {
                view! { <SearchCount filtered=move || filtered total=move || total testid /> }
                    .into_any()
            }
        })
    }
}

#[component]
pub(crate) fn ClearAllButton(
    reviewing: Memo<bool>,
    search: RwSignal<ReceiptSearch>,
    has_years: impl Fn() -> bool + Copy + 'static + Send + Sync,
) -> impl IntoView {
    let nothing_to_clear = move || {
        search.with(|s| {
            if reviewing.get() {
                s.query.is_empty() && s.selected_queries.accounts.is_empty()
            } else {
                condition_count(s) == 0 && s.selected_queries.securities.is_empty()
            }
        })
    };
    view! {
        <SearchClearButton
            disabled=nothing_to_clear
            on_clear=move || search.update(|s| s.clear_visible(has_years(), reviewing.get_untracked()))
        />
    }
}
