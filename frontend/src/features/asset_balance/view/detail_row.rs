use crate::ui::labels;
use crate::ui::list_row::RowSelection;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

fn is_row_dialog_key(key: &str) -> bool {
    key == "Enter" || key == " "
}

fn row_inner_action(target: Option<web_sys::EventTarget>) -> bool {
    target
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|element| element.closest("a[href],button,label,input").ok().flatten())
        .is_some()
}

/// 押すと詳細が開く表の行。行の中のリンクとボタンは、それぞれの動きを優先する
#[component]
pub(crate) fn DetailRow(
    on_open: impl Fn() + Clone + Send + 'static,
    /// 売却の試算に選んでいる行
    #[prop(optional, into)]
    picked: Signal<bool>,
    children: Children,
) -> impl IntoView {
    let on_key_open = on_open.clone();
    let selection = RowSelection::default();
    view! {
        <tr
            tabindex="0"
            class="cursor-pointer focus-visible:bg-surface-sunken focus-visible:outline-2 focus-visible:outline-info-focus"
            class:row-picked=picked
            data-testid="asset-table-row"
            on:mousedown=move |event| selection.begin(&event)
            on:click=move |event| {
                if selection.selected_text(&event) || row_inner_action(event.target()) {
                    return;
                }
                on_open();
            }
            on:keydown=move |event| {
                if !is_row_dialog_key(&event.key()) {
                    return;
                }
                if row_inner_action(event.target()) {
                    return;
                }
                event.prevent_default();
                on_key_open();
            }
        >
            {children()}
        </tr>
    }
}

/// 行の最後のセルの末尾に置く、詳細が開くことの読み上げ用の文言
pub(crate) fn detail_hint() -> impl IntoView {
    view! { <span class="sr-only">{labels::ASSET_TABLE_ROW_DETAIL}</span> }
}

#[cfg(test)]
mod tests {
    use super::is_row_dialog_key;

    #[test]
    fn dialog_key_accepts_enter_and_space() {
        assert!(is_row_dialog_key("Enter"));
        assert!(is_row_dialog_key(" "));
        assert!(!is_row_dialog_key("Escape"));
        assert!(!is_row_dialog_key("Tab"));
        assert!(!is_row_dialog_key("a"));
    }
}
