use crate::support::list_search::SearchOption;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::dialog::{DialogField, DialogShell};
use crate::ui::labels;
use crate::ui::search_controls::{SearchBox, SearchTextInput};
use crate::ui::select::Select;
use leptos::prelude::*;

#[component]
pub fn SearchDialog(
    #[prop(into)] title: String,
    on_close: impl Fn() + Clone + Send + 'static,
    on_search: impl Fn() + Clone + Send + 'static,
    on_clear: impl Fn() + Clone + Send + 'static,
    #[prop(optional)] testid: Option<&'static str>,
    children: Children,
) -> impl IntoView {
    let footer_close = on_close.clone();
    let head_title = title.clone();
    let panel_testid = testid.unwrap_or("search-dialog");
    view! {
        <DialogShell title=title on_close=on_close testid=panel_testid>
            <div class="search-dialog-head">
                <h2 class="dialog-title">{head_title}</h2>
            </div>
            <div class="search-dialog-body">{children()}</div>
            <div class="search-dialog-footer">
                <Button
                    variant=ButtonVariant::Ghost
                    testid="search-dialog-clear"
                    on_click=move |_| on_clear()
                >
                    {labels::SHEET_CLEAR}
                </Button>
                <span class="search-dialog-footer-actions">
                    <Button
                        variant=ButtonVariant::Ghost
                        testid="search-dialog-close"
                        on_click=move |_| footer_close()
                    >
                        {labels::DIALOG_CLOSE}
                    </Button>
                    <Button
                        variant=ButtonVariant::Primary(ButtonSize::Md)
                        testid="search-dialog-search"
                        on_click=move |_| on_search()
                    >
                        {labels::SEARCH}
                    </Button>
                </span>
            </div>
        </DialogShell>
    }
}

/// ダイアログの中のキーワード入力の段。資産管理と取引明細で同じ段にする
#[component]
pub fn SearchDialogQuerySection(
    #[prop(into)] placeholder: String,
    #[prop(optional)] testid: Option<&'static str>,
    value: impl Fn() -> String + Copy + 'static + Send + Sync,
    on_input: impl Fn(String) + Copy + 'static + Send + Sync,
    on_enter: Callback<()>,
) -> impl IntoView {
    let hint = placeholder.clone();
    view! {
        <section aria-label=labels::SEARCH>
            <p class="search-dialog-section-title">{labels::SEARCH}</p>
            <div class="search-dialog-field">
                <SearchBox>
                    <SearchTextInput
                        placeholder=placeholder
                        testid=testid.unwrap_or("")
                        value=value
                        on_input=on_input
                        on_enter=on_enter
                    />
                </SearchBox>
                <p class="search-dialog-hint">{hint}</p>
            </div>
        </section>
    }
}

/// ダイアログの中の単一選択の段。資産管理と取引明細で同じ段にする
#[component]
pub fn SearchDialogSelectField(
    label: &'static str,
    #[prop(optional)] testid: Option<&'static str>,
    #[prop(into)] value: Signal<String>,
    #[prop(into)] options: Signal<Vec<SearchOption>>,
    on_select: impl Fn(String) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <div class="search-dialog-field">
            <DialogField label=label>
                <Select
                    value=value
                    aria_label=label.to_string()
                    testid=testid.unwrap_or("")
                    class="search-dialog-select".to_string()
                    on_change=on_select
                >
                    <option value="">{labels::ALL}</option>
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
            </DialogField>
        </div>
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
        <section aria-label=labels::SORT_BY>
            <p class="search-dialog-section-title">{labels::SORT_BY}</p>
            <div class="search-dialog-sort-row">
                <SortSelectField label=labels::SORT_TARGET select=target />
                <SortSelectField label=labels::SORT_ORDER_LABEL select=order />
            </div>
        </section>
    }
}

#[component]
fn SortSelectField(label: &'static str, select: SortSelect) -> impl IntoView {
    let on_change = select.on_change;
    view! {
        <div>
            <DialogField label=label>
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
            </DialogField>
        </div>
    }
}
