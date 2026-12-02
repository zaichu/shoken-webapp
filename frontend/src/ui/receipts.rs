use crate::ui::amount::{Amount, AmountKind};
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
    view! { <div class="flex items-center gap-1">{children()}</div> }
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
            class="h-10 px-3 border border-border-strong bg-surface rounded-lg text-label w-full max-sm:min-h-11"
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
        <div class="flex-1 min-w-40">
            <PeriodFieldLabel>{label}</PeriodFieldLabel>
            <PeriodDateInput aria_label=label.to_string() value=value on_input=on_input />
        </div>
    }
}

#[component]
pub fn ReceiptItemHead(children: Children) -> impl IntoView {
    view! { <div class="flex min-w-0 flex-col gap-1.5 px-3 py-3">{children()}</div> }
}

#[component]
pub fn ReceiptItemTitleRow(children: Children) -> impl IntoView {
    view! { <div class="flex min-w-0 items-center gap-2">{children()}</div> }
}

/// 明細カードの銘柄名行。銘柄名は見出しとして 700 に寄せる
#[component]
pub fn ReceiptItemTitleName(title: Option<String>, children: Children) -> impl IntoView {
    view! {
        <div class="min-w-0 break-words text-body font-bold text-ink" title=title>
            {children()}
        </div>
    }
}

#[component]
pub fn ReceiptItemMeta(children: Children) -> impl IntoView {
    view! { <div class="flex items-center gap-2 text-cell text-text-muted">{children()}</div> }
}

#[component]
pub fn ReceiptItemDetails(children: Children) -> impl IntoView {
    view! { <dl class="space-y-1.5 border-t border-ink/10 px-3 py-2.5">{children()}</dl> }
}

#[component]
pub fn ReceiptMobileGroupList(children: Children) -> impl IntoView {
    view! { <div class="mt-2 space-y-2">{children()}</div> }
}

#[component]
pub fn ReceiptGroupCount(#[prop(into)] text: String) -> impl IntoView {
    view! { <span class="ml-2 text-cell font-normal text-text-muted">{text}</span> }
}

/// カード群ラベルの銘柄区分名。区分名は 700 に寄せる
#[component]
pub fn ReceiptGroupLabel(children: Children) -> impl IntoView {
    view! { <span class="text-label font-bold text-text-soft">{children()}</span> }
}

/// 開閉ヘッダーの銘柄区分名。区分名は 700 に寄せる
#[component]
pub fn ReceiptGroupHeadLabel(children: Children) -> impl IntoView {
    view! {
        <span class="min-w-0 flex-1 truncate text-label font-bold text-text-soft">
            {children()}
        </span>
    }
}

/// 開閉ヘッダーの集計値。金額は 700 に寄せる
#[component]
pub fn ReceiptGroupSummaryValue(
    kind: AmountKind,
    #[prop(into)] text: String,
    negative: bool,
    positive: bool,
) -> impl IntoView {
    view! {
        <Amount
            kind=kind
            text=text
            negative=negative
            positive=positive
            class="text-body font-bold"
        />
    }
}

#[component]
pub fn ReceiptGroupSummaryMeta(children: Children) -> impl IntoView {
    view! {
        <span class="flex shrink-0 items-baseline gap-1 whitespace-nowrap" aria-hidden="true">
            {children()}
        </span>
    }
}

#[component]
pub fn ReceiptGroupDetails(
    #[prop(into)] id: String,
    #[prop(into)] labelledby: String,
    expanded: Memo<bool>,
    children: Children,
) -> impl IntoView {
    view! {
        <div
            id=id
            role="region"
            aria-labelledby=labelledby
            hidden=move || !expanded.get()
            class="border-t border-border-subtle bg-surface px-3 py-1"
        >
            {children()}
        </div>
    }
}

#[component]
pub fn ReceiptGroupBreakdown(children: Children) -> impl IntoView {
    view! { <dl class="space-y-1.5">{children()}</dl> }
}

#[component]
pub fn ReceiptTableBody(children: Children) -> impl IntoView {
    view! { <div class="p-0" data-testid="receipt-table-body">{children()}</div> }
}

#[component]
pub fn ReceiptTableGroupCount(#[prop(into)] text: String) -> impl IntoView {
    view! { <span class="ml-2 font-normal">{text}</span> }
}

#[component]
pub fn ReceiptMobileCardList(children: Children) -> impl IntoView {
    view! { <div class="space-y-3 p-2">{children()}</div> }
}
