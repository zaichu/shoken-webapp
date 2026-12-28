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

    pub(crate) fn close_on_outside_or_escape(
        self,
        is_open: Signal<bool>,
        close: impl Fn() + Copy + 'static,
    ) {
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
            if is_open.get_untracked() && ev.key() == "Escape" {
                close();
                self.focus_trigger();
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
    pub(crate) fn focus_first_item_on_open(self, is_open: Signal<bool>) {
        Effect::new(move |_| {
            if !is_open.get() {
                return;
            }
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
    pub(crate) fn items(self) -> Vec<web_sys::HtmlElement> {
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
