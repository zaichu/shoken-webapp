//! メニューの閉じ方とフォーカスの動き

use crate::ui::focus;
use leptos::ev;
use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// ボタンと、それを含めてメニュー全体を包む器
#[derive(Clone, Copy)]
pub(crate) struct PopupMenu {
    pub(crate) container: NodeRef<html::Div>,
    pub(crate) trigger: NodeRef<html::Button>,
}

impl PopupMenu {
    pub(crate) fn new() -> Self {
        Self {
            container: NodeRef::new(),
            trigger: NodeRef::new(),
        }
    }

    pub(crate) fn focus_trigger(self) {
        if let Some(trigger) = self.trigger.get_untracked() {
            let _ = trigger.focus();
        }
    }

    pub(crate) fn bind(self, is_open: Signal<bool>, close: impl Fn() + Copy + 'static) {
        // フォーカスが項目の外へ移った場合も、矢印キーは直前の項目から続ける
        let last_index = StoredValue::new(0);
        self.focus_first_item_on_open(is_open, last_index);
        let close_if_outside = move |target| {
            if is_open.get_untracked() && !self.contains(target) {
                close();
            }
        };
        let on_pointer_down =
            window_event_listener(ev::pointerdown, move |ev| close_if_outside(ev.target()));
        let on_focus_in =
            window_event_listener(ev::focusin, move |ev| close_if_outside(ev.target()));
        let on_key_down = window_event_listener(ev::keydown, move |ev| {
            if !is_open.get_untracked() {
                return;
            }
            match ev.key().as_str() {
                "Escape" => {
                    close();
                    self.focus_trigger();
                }
                "ArrowDown" | "ArrowUp" => self::move_focus_by_key(&self.items(), last_index, &ev),
                _ => {}
            }
        });
        on_cleanup(move || {
            on_pointer_down.remove();
            on_focus_in.remove();
            on_key_down.remove();
        });
    }

    /// 開いたら最初の項目へフォーカスを移す。
    /// 描画を待つ間に利用者が別の場所へ移したフォーカスは奪わない
    fn focus_first_item_on_open(self, is_open: Signal<bool>, last_index: StoredValue<usize>) {
        Effect::new(move |_| {
            if !is_open.get() {
                return;
            }
            last_index.set_value(0);
            gloo_timers::callback::Timeout::new(0, move || {
                if is_open.try_get_untracked() == Some(true)
                    && self.is_trigger_active()
                    && let Some(first) = self.items().first()
                {
                    let _ = first.focus();
                }
            })
            .forget();
        });
    }

    /// ボタンを除いた、選べる項目
    fn items(self) -> Vec<web_sys::HtmlElement> {
        let (Some(container), Some(trigger)) = (
            self.container.try_get_untracked().flatten(),
            self.trigger.try_get_untracked().flatten(),
        ) else {
            return Vec::new();
        };
        focus::focusables_in(&container)
            .into_iter()
            .filter(|item| !focus::same_element(item, &trigger))
            .collect()
    }

    fn contains(self, target: Option<web_sys::EventTarget>) -> bool {
        self.container
            .get_untracked()
            .zip(target.and_then(|target| target.dyn_into::<web_sys::Node>().ok()))
            .is_some_and(|(container, target)| container.contains(Some(&target)))
    }

    fn is_trigger_active(self) -> bool {
        self.trigger
            .try_get_untracked()
            .flatten()
            .zip(focus::active_element())
            .is_some_and(|(trigger, active)| focus::same_element(&trigger, &active))
    }
}

fn move_focus_by_key(
    items: &[web_sys::HtmlElement],
    last_index: StoredValue<usize>,
    event: &web_sys::KeyboardEvent,
) {
    let focused = focus::active_element().and_then(|active| {
        items
            .iter()
            .position(|item| focus::same_element(item, &active))
    });
    if let Some(next) =
        self::next_menu_index(&event.key(), focused, last_index.get_value(), items.len())
    {
        event.prevent_default();
        last_index.set_value(next);
        let _ = items[next].focus();
    }
}

/// 移動先の項目。ブラウザの動きに任せるキーは None
fn next_menu_index(
    key: &str,
    focused: Option<usize>,
    last_index: usize,
    len: usize,
) -> Option<usize> {
    let end = len.checked_sub(1)?;
    let current = focused.unwrap_or(last_index).min(end);
    match key {
        "ArrowDown" => Some((current + 1).min(end)),
        "ArrowUp" => Some(current.saturating_sub(1)),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
