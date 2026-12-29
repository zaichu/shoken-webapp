use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::labels;
use crate::ui::search_controls::{
    ConditionRowEnd, SearchBox, SearchClearButton, SearchCount, SearchTextInput,
};
use leptos::prelude::*;

#[component]
pub fn MobileSearchEntryShell(
    #[prop(into)] entry_testid: &'static str,
    #[prop(into)] search_label: String,
    placeholder: &'static str,
    #[prop(into)] value: Signal<String>,
    on_input: Callback<String>,
    search_input_testid: &'static str,
    open: RwSignal<bool>,
    #[prop(optional, into)] filters_only: Signal<bool>,
    #[prop(optional, into)] loading: Signal<bool>,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="no-print lg:hidden" role="search" aria-label=search_label>
            <div class="mobile-search-row">
                <SearchBox loading=loading>
                    <SearchTextInput
                        placeholder=placeholder
                        testid=search_input_testid
                        value=move || value.get()
                        on_input=move |value| on_input.run(value)
                    />
                </SearchBox>
                <Button
                    variant=ButtonVariant::MobileSortEntry
                    aria_expanded=Signal::derive(move || open.get())
                    aria_haspopup="dialog"
                    testid=entry_testid
                    on_click=move |_| open.set(true)
                >
                    <span class="inline-grid">
                        <span class="col-start-1 row-start-1" class:invisible=move || filters_only.get()>
                            {labels::CONDITIONS_AND_SORT}
                        </span>
                        <Show when=move || filters_only.get()>
                            <span class="col-start-1 row-start-1">{labels::CONDITIONS}</span>
                        </Show>
                    </span>
                </Button>
            </div>
            <div class="search-sort-entry-tags">{children()}</div>
        </div>
    }
}

/// PC の条件の行の右端。件数と「条件をクリア」を1つの段にまとめる
#[component]
pub fn SearchCountAndClear(
    filtered: impl Fn() -> usize + Copy + 'static + Send + Sync,
    total: impl Fn() -> usize + Copy + 'static + Send + Sync,
    clear_disabled: impl Fn() -> bool + Copy + 'static + Send + Sync,
    on_clear: impl Fn() + Copy + 'static + Send + Sync,
    #[prop(optional)] testid: Option<&'static str>,
    #[prop(optional)] clear_testid: Option<&'static str>,
) -> impl IntoView {
    let testid = testid.unwrap_or("");
    let clear_testid = clear_testid.unwrap_or("");
    view! {
        <ConditionRowEnd>
            <SearchCount filtered=filtered total=total testid=testid />
            <SearchClearButton disabled=clear_disabled testid=clear_testid on_clear=on_clear />
        </ConditionRowEnd>
    }
}

/// スマホの件数と入口の行。資産管理と取引明細で同じ並びにする
#[component]
pub fn SearchMetaRow(children: Children) -> impl IntoView {
    view! {
        <div class="flex w-full flex-wrap items-center justify-between gap-2">
            {children()}
        </div>
    }
}

/// 一覧の末尾の「もっと見る」。設定のログイン履歴と管理者の一覧で同じ文言・同じ配置にする
#[component]
pub fn ShowMoreButton(
    #[prop(into)] testid: &'static str,
    disabled: Signal<bool>,
    on_click: impl Fn() + Copy + 'static + Send + Sync,
) -> impl IntoView {
    view! {
        <div class="mt-4 flex justify-center">
            <Button
                variant=ButtonVariant::Secondary(ButtonSize::Sm)
                testid=testid
                disabled=disabled
                on_click=move |_| on_click()
            >
                {labels::LOGIN_HISTORY_SHOW_MORE}
            </Button>
        </div>
    }
}
