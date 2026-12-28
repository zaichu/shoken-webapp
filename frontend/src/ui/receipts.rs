use leptos::prelude::*;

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
