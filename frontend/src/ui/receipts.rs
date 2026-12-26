use leptos::prelude::*;

#[component]
pub fn PeriodOptionWrap(children: Children) -> impl IntoView {
    view! { <div class="mt-2 flex flex-wrap gap-1.5">{children()}</div> }
}

#[component]
pub fn PeriodFlatOptions(children: Children) -> impl IntoView {
    view! { <div class="flex flex-wrap gap-1.5">{children()}</div> }
}

#[component]
pub fn PeriodYearMonthRow(children: Children) -> impl IntoView {
    view! { <div class="flex flex-wrap items-center gap-1">{children()}</div> }
}

#[component]
pub fn PeriodNativeSelect(
    #[prop(into)] aria_label: String,
    value: Memo<String>,
    on_change: impl Fn(String) + Send + Sync + 'static,
    children: Children,
) -> impl IntoView {
    view! {
        <select
            class="h-9 px-3 border border-border-strong bg-surface rounded-lg text-label max-sm:min-h-11"
            aria-label=aria_label
            prop:value=move || value.get()
            on:change=move |ev| on_change(event_target_value(&ev))
        >
            {children()}
        </select>
    }
}

#[component]
fn PeriodDateInput(
    #[prop(into)] aria_label: String,
    value: Memo<String>,
    on_input: impl Fn(String) + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <input
            type="date"
            class="period-date h-10 border border-border-strong bg-surface rounded-lg text-label w-full max-sm:min-h-11"
            aria-label=aria_label
            data-empty=move || value.get().is_empty().then_some("true")
            prop:value=move || value.get()
            on:input=move |ev| on_input(event_target_value(&ev))
        />
    }
}

#[component]
fn PeriodFieldLabel(children: Children) -> impl IntoView {
    view! { <label class="block text-cell text-text-muted mb-1">{children()}</label> }
}

#[component]
pub fn PeriodDateField(
    label: &'static str,
    value: Memo<String>,
    on_input: impl Fn(String) + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <div class="mt-2 max-w-xs">
            <PeriodFieldLabel>{label}</PeriodFieldLabel>
            <PeriodDateInput aria_label=label.to_string() value=value on_input=on_input />
        </div>
    }
}

#[component]
pub fn PeriodRangeWrap(children: Children) -> impl IntoView {
    view! { <div class="mt-2 flex flex-wrap gap-2 items-end">{children()}</div> }
}

#[component]
pub fn PeriodRangeField(
    label: &'static str,
    value: Memo<String>,
    on_input: impl Fn(String) + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <div class="grow basis-40 min-w-0">
            <PeriodFieldLabel>{label}</PeriodFieldLabel>
            <PeriodDateInput aria_label=label.to_string() value=value on_input=on_input />
        </div>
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
