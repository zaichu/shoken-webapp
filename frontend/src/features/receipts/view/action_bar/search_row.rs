use super::condition::condition_count;
use crate::features::receipts::filter::{ReceiptSearch, SearchKey};
use crate::support::period;
use crate::ui::badge;
use crate::ui::labels;
use crate::ui::search_controls::{
    ConditionFields, SearchClearButton, SearchCount, SearchTag, SearchTextInput,
};
use leptos::prelude::*;

#[component]
pub(crate) fn ConditionTags(
    comparing: Memo<bool>,
    search: RwSignal<ReceiptSearch>,
    has_years: impl Fn() -> bool + Copy + 'static + Send + Sync,
) -> impl IntoView {
    let date_value = Memo::new(move |_| {
        if comparing.get() {
            return String::new();
        }
        search.with(|s| period::date_tag_text(&s.selected_queries.period.query))
    });
    let products_value = Memo::new(move |_| search.with(|s| s.selected_queries.products.clone()));
    let accounts_value = Memo::new(move |_| {
        search.with(|s| {
            badge::account_display_name(s.selected_queries.accounts.trim_matches('"')).to_string()
        })
    });
    view! {
        <ConditionFields
            period=move || view! {
                <SearchTag label=labels::PERIOD value=date_value
                    on_clear=move || search.update(|s| s.clear_key(SearchKey::Date, has_years())) />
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
pub(crate) fn SecuritiesInput(search: RwSignal<ReceiptSearch>) -> impl IntoView {
    view! {
        <SearchTextInput
            placeholder=labels::SECURITY_SEARCH_TARGET
            value=move || search.with(|s| s.selected_queries.get(SearchKey::Securities).to_string())
            on_input=move |value| search.update(|s| s.set_securities_query(value))
        />
    }
}

#[component]
pub(crate) fn ReceiptSearchCount(
    count: Memo<Option<(usize, usize)>>,
    #[prop(optional)] testid: Option<&'static str>,
) -> impl IntoView {
    move || {
        count.get().map(|(filtered, total)| {
            view! {
                <SearchCount filtered=move || filtered total=move || total testid=testid.unwrap_or("") />
            }
        })
    }
}

#[component]
pub(crate) fn ClearAllButton(
    comparing: Memo<bool>,
    search: RwSignal<ReceiptSearch>,
    has_years: impl Fn() -> bool + Copy + 'static + Send + Sync,
) -> impl IntoView {
    let nothing_to_clear = move || {
        search.with(|s| {
            if comparing.get() {
                s.query.is_empty()
            } else {
                condition_count(s) == 0 && s.selected_queries.securities.is_empty()
            }
        })
    };
    view! {
        <SearchClearButton
            disabled=nothing_to_clear
            on_clear=move || search.update(|s| s.clear_visible(has_years(), comparing.get_untracked()))
        />
    }
}
