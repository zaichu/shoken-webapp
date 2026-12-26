use leptos::prelude::*;
use wasm_bindgen::JsCast;

const FOCUSABLE_SELECTOR: &str =
    "button:not([disabled]), [href], input, select, textarea, [tabindex]:not([tabindex=\"-1\"])";

/// 開いた面を閉じたとき、開く前の操作位置へ戻す。
/// 間に一覧が作り直されて要素が外れていたら、同じ id の要素へ戻す
pub(crate) fn restore_on_cleanup() {
    let previous = active_element();
    on_cleanup(move || {
        let Some(previous) = previous else { return };
        if previous.is_connected() {
            focus_without_scroll(&previous);
        } else {
            focus_by_id(&previous.id());
        }
    });
}

/// フォーカス中の要素が作り直しで外れるとき、描き直した同じ id の要素へ戻す
pub(crate) fn keep_across_rerender() {
    let Some(id) = active_element()
        .map(|element| element.id())
        .filter(|id| !id.is_empty())
    else {
        return;
    };
    gloo_timers::callback::Timeout::new(0, move || {
        if active_element().is_none_or(|element| element.tag_name() == "BODY") {
            focus_by_id(&id);
        }
    })
    .forget();
}

pub(crate) fn active_element() -> Option<web_sys::HtmlElement> {
    web_sys::window()?
        .document()?
        .active_element()?
        .dyn_into::<web_sys::HtmlElement>()
        .ok()
}

fn focus_by_id(id: &str) {
    if let Some(element) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(id))
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    {
        focus_without_scroll(&element);
    }
}

pub(crate) fn focus_without_scroll(element: &web_sys::HtmlElement) {
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(true);
    let _ = element.focus_with_options(&options);
}

pub(crate) fn same_element(a: &web_sys::HtmlElement, b: &web_sys::HtmlElement) -> bool {
    a.unchecked_ref::<web_sys::Node>()
        .is_same_node(Some(b.unchecked_ref()))
}

pub(crate) fn focusables_in(container: &web_sys::Element) -> Vec<web_sys::HtmlElement> {
    let Ok(nodes) = container.query_selector_all(FOCUSABLE_SELECTOR) else {
        return Vec::new();
    };
    (0..nodes.length())
        .filter_map(|index| nodes.item(index))
        .filter_map(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
        .collect()
}

/// 開いた面の外へ Tab・Shift+Tab でフォーカスが出ないようにする。
/// 背景の面で操作を塞いでいるあいだ、下の操作要素をキーボードで触れなくするため
pub(crate) fn trap_focus(event: &web_sys::KeyboardEvent) {
    let Some(container) = event
        .current_target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
    else {
        return;
    };
    let focusables = self::focusables_in(&container);
    if focusables.is_empty() {
        event.prevent_default();
        return;
    }
    let first = &focusables[0];
    let last = &focusables[focusables.len() - 1];
    let active = active_element();
    let in_trap = active
        .as_ref()
        .is_some_and(|active| focusables.iter().any(|item| same_element(item, active)));
    if !in_trap {
        // dialog 自体にフォーカスがある等、トラップ対象外の場合: Shift+Tab は末尾、Tab は先頭へ
        event.prevent_default();
        let _ = if event.shift_key() { last } else { first }.focus();
    } else if let Some(active) = active {
        let edge = if event.shift_key() { first } else { last };
        if same_element(&active, edge) {
            event.prevent_default();
            let _ = if event.shift_key() { last } else { first }.focus();
        }
    }
}
