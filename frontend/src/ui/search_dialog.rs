use crate::support::list_search::SearchOption;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::dialog::DialogShell;
use crate::ui::labels;
use crate::ui::search_controls::{ConditionFields, SearchBox, SearchTextInput};
use crate::ui::select::Select;
use leptos::prelude::*;

#[component]
pub fn SearchDialog(
    on_close: impl Fn() + Clone + Send + 'static,
    on_search: impl Fn() + Clone + Send + 'static,
    on_clear: impl Fn() + Clone + Send + 'static,
    #[prop(optional, into)] hide_clear: Signal<bool>,
    #[prop(optional)] filters_only: bool,
    #[prop(optional)] testid: Option<&'static str>,
    #[prop(optional, into)] period: ViewFnOnce,
    #[prop(optional, into)] account: ViewFnOnce,
    #[prop(optional, into)] extra: ViewFnOnce,
    #[prop(into)] sort: ViewFnOnce,
) -> impl IntoView {
    let close = on_close.clone();
    let title = if filters_only {
        labels::CONDITIONS
    } else {
        labels::CONDITIONS_AND_SORT
    };
    let panel_testid = testid.unwrap_or("search-dialog");
    view! {
        <DialogShell title=title on_close=on_close testid=panel_testid>
            <div class="search-dialog-head">
                <h2 class="dialog-title">{title}</h2>
                <Button
                    variant=ButtonVariant::Ghost
                    class="-mr-2 grid size-11 place-items-center"
                    aria_label=labels::DIALOG_CLOSE
                    testid="search-dialog-close"
                    on_click=move |_| close()
                >
                    <svg aria-hidden="true" class="size-6" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
                        <path d="M5 5l14 14M19 5 5 19"></path>
                    </svg>
                </Button>
            </div>
            <div class="search-dialog-body">
                <ConditionFields period=period account=account extra=extra sort=sort />
            </div>
            <div class="search-dialog-footer">
                <Button
                    variant=ButtonVariant::Ghost
                    class="min-h-11"
                    testid="search-dialog-clear"
                    attr:hidden=move || hide_clear.get()
                    on_click=move |_| on_clear()
                >
                    {labels::SEARCH_CLEAR_ALL}
                </Button>
                <Button
                    variant=ButtonVariant::Primary(ButtonSize::Md)
                    testid="search-dialog-search"
                    class="ml-auto"
                    on_click=move |_| on_search()
                >
                    {labels::APPLY_CONDITIONS}
                </Button>
            </div>
        </DialogShell>
    }
}

#[component]
pub fn SearchDialogPeriod(children: Children) -> impl IntoView {
    view! {
        <div class="search-dialog-period" role="group" aria-label=labels::PERIOD data-testid="receipts-dialog-period">
            <p>{labels::PERIOD}</p>
            {children()}
        </div>
    }
}

#[component]
pub fn SearchDialogTextField(
    label: &'static str,
    value: impl Fn() -> String + Copy + Send + Sync + 'static,
    on_input: impl Fn(String) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <div class="search-dialog-row gap-4 py-1.5">
            <div class="w-12 shrink-0">{label}</div>
            <SearchBox>
                <SearchTextInput placeholder=labels::search_placeholder(label) value=value on_input=on_input />
            </SearchBox>
        </div>
    }
}

#[component]
pub fn SearchDialogSelectField(
    label: &'static str,
    #[prop(optional)] testid: Option<&'static str>,
    #[prop(into)] value: Signal<String>,
    #[prop(into)] options: Signal<Vec<SearchOption>>,
    #[prop(optional, into)] summary: Signal<Option<String>>,
    on_select: impl Fn(String) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <label class="search-dialog-row">
            <span>{label}</span>
            <Select
                value=Signal::derive(move || summary.get().unwrap_or_else(|| value.get()))
                aria_label=label.to_string()
                testid=testid.unwrap_or("")
                class="search-dialog-select".to_string()
                on_change=on_select
            >
                <option value="">{labels::ALL}</option>
                {move || summary.get().map(|text| view! {
                    <option disabled>{text}</option>
                })}
                {move || {
                    options
                        .get()
                        .into_iter()
                        .map(|item| {
                            view! { <option value={item.value}>{item.label}</option> }
                        })
                        .collect_view()
                }}
            </Select>
        </label>
    }
}

/// 並べ替えの欄の中の1つの選択。`options` は値と表示名の組
pub struct SortSelect {
    pub testid: &'static str,
    pub value: Signal<String>,
    pub options: Vec<(&'static str, Signal<&'static str>)>,
    pub on_change: Callback<String>,
}

/// ダイアログの中の並べ替えの段。対象と順序を選ぶ。一覧のある画面で同じ段にする
#[component]
pub fn SearchDialogSortSection(target: SortSelect, order: SortSelect) -> impl IntoView {
    view! {
        <div class="search-dialog-row" role="group" aria-label=labels::SORT_BY>
            <span>{labels::SORT_BY}</span>
            <div class="search-dialog-sort-fields">
                <SortSelectField label=labels::SORT_TARGET select=target />
                <SortSelectField label=labels::SORT_ORDER_LABEL select=order />
            </div>
        </div>
    }
}

#[component]
fn SortSelectField(label: &'static str, select: SortSelect) -> impl IntoView {
    let on_change = select.on_change;
    view! {
        <Select
            value=select.value
            aria_label=label.to_string()
            testid=select.testid
            class="search-dialog-select".to_string()
            on_change=move |next| on_change.run(next)
        >
            // option 自体は固定し文言だけ追随させる。要素を作り直すと
            // ブラウザが先頭を選び直す一方 prop:value は当て直されず、
            // 表示と選んだ値が食い違う
            {select
                .options
                .into_iter()
                .map(|(value, label)| {
                    view! { <option value=value>{move || label.get()}</option> }
                })
                .collect_view()}
        </Select>
    }
}
