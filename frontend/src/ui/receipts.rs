use super::{labels, list_row};
use leptos::prelude::*;

pub(crate) fn fill_badge(count: usize) -> impl IntoView {
    (count > 1)
        .then(|| view! { <span class="receipt-fill-count">{labels::fill_count(count)}</span> })
}

pub(crate) fn sale_name(code: Option<String>, name: String, count: usize) -> AnyView {
    if count < 2 {
        return list_row::security_name(code, name).into_any();
    }
    view! {
        <span class="flex min-w-0 items-baseline gap-1">
            <span class="truncate">{list_row::security_name(code,name)}</span>
            {fill_badge(count)}
        </span>
    }
    .into_any()
}

#[component]
pub fn PeriodNativeSelect(
    aria_label: &'static str,
    value: Memo<String>,
    on_change: impl Fn(String) + Send + Sync + 'static,
    children: Children,
) -> impl IntoView {
    view! {
        <select
            class="period-input"
            aria-label=aria_label
            prop:value=move || value.get()
            on:change=move |ev| on_change(event_target_value(&ev))
        >
            {children()}
        </select>
    }
}

#[component]
pub fn PeriodDateField(
    label: &'static str,
    value: Memo<String>,
    on_input: impl Fn(String) + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <label class="period-date">
            <input
                type="date"
                class="period-input"
                aria-label=label
                data-empty=move || value.get().is_empty().then_some("true")
                prop:value=move || value.get()
                on:input=move |ev| on_input(event_target_value(&ev))
            />
            <span>{label}</span>
        </label>
    }
}

#[component]
pub fn ReceiptTableBody(children: Children) -> impl IntoView {
    view! { <div class="p-0" data-testid="receipt-table-body">{children()}</div> }
}

#[component]
pub fn ReceiptTableGroupCount(#[prop(into)] text: String) -> impl IntoView {
    view! { <span class="ml-2 font-normal">{text}</span> }
}
