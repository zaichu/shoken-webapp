use crate::support::list_search;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::labels;
use leptos::prelude::*;
use shared::normalize::normalize_security_code;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

fn security_link_classes(base: &str, extra: Option<String>, has_font_weight: bool) -> String {
    format!(
        "{base}{}{}",
        if has_font_weight { "" } else { " font-bold" },
        extra.map_or_default(|extra| format!(" {extra}")),
    )
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum SecurityLinkVariant {
    #[default]
    Code,
    Details,
}

#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub(crate) fn SecurityCodeLink(
    #[prop(into)] value: String,
    #[prop(optional)] class: Option<String>,
    #[prop(optional)] variant: SecurityLinkVariant,
    #[prop(optional)] has_font_weight: bool,
) -> impl IntoView {
    let code = normalize_security_code(&value);
    if code.is_empty() {
        return view! { <span>{labels::MISSING}</span> }.into_any();
    }
    if !list_search::is_searchable_code(&code) {
        return view! { <span>{code}</span> }.into_any();
    }
    let href = format!("/search?code={}", urlencoding::encode(&code));
    if variant == SecurityLinkVariant::Details {
        let classes = security_link_classes("more-link", class, has_font_weight);
        return view! {
            <a href=href class=classes data-search=code>
                {labels::security_details_label(&code)}
                <span aria-hidden="true">" ›"</span>
            </a>
        }
        .into_any();
    }
    let label = code.clone();
    let classes = security_link_classes(
        "security-code-link hit-area-44-x hit-area-44-y",
        class,
        has_font_weight,
    );
    view! { <a href=href class=classes data-search=code>{label}</a> }.into_any()
}

/// 表のコード列の中身。コードを持たない行(投資信託など)は空欄にする
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub(crate) fn TableSecurityCode(#[prop(into)] code: String) -> impl IntoView {
    let code = normalize_security_code(&code);
    if code.is_empty() {
        return ().into_any();
    }
    view! { <SecurityCodeLink value=code class="table-code font-normal".to_string() has_font_weight=true /> }.into_any()
}

/// 資産管理の表の名前列。リンクなしの行も同じ flex+min-w-0 の構造にして、
/// table-auto の名前列が常に最小幅を持ち残り幅を取れるようにする。
/// リンクがある行は、省略された名前の全文(詳細ページ)への導線だと
/// 見た目で分かるよう、リンク色(text-accent-text)を付ける
#[component]
pub(crate) fn TableNameLink(href: Option<String>, name: String) -> impl IntoView {
    let inner = view! { <span class="min-w-0 truncate">{name}</span> };
    match href {
        Some(href) => view! {
            <a href=href class="flex min-h-6 items-center text-accent-text no-underline hover:underline">
                {inner}
            </a>
        }
        .into_any(),
        None => view! { <span class="flex min-h-6 items-center">{inner}</span> }.into_any(),
    }
}

fn display_text(value: &str) -> String {
    let text = value.trim();
    if text.is_empty() {
        labels::MISSING.to_string()
    } else {
        text.to_string()
    }
}

fn instrument_copy_text(name: &str, code: Option<&str>) -> String {
    let display = display_text(name);
    let normalized = normalize_security_code(code.unwrap_or_default());
    if normalized.is_empty() {
        display
    } else {
        format!("{display}({normalized})")
    }
}

/// clipboard API が無い環境では何もしない
pub(crate) fn copy_to_clipboard(text: String) {
    leptos::task::spawn_local(async move {
        let _ = try_copy_to_clipboard(text).await;
    });
}

/// clipboard API が無い・拒否された場合は false を返す
pub(crate) async fn try_copy_to_clipboard(text: String) -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    let navigator = window.navigator();
    let Ok(clipboard) = js_sys::Reflect::get(&navigator, &JsValue::from_str("clipboard")) else {
        return false;
    };
    if clipboard.is_null() || clipboard.is_undefined() {
        return false;
    }
    let Ok(write_text) = js_sys::Reflect::get(&clipboard, &JsValue::from_str("writeText")) else {
        return false;
    };
    let Ok(write_text) = write_text.dyn_into::<js_sys::Function>() else {
        return false;
    };
    let Ok(promise) = write_text
        .call1(&clipboard, &JsValue::from_str(&text))
        .and_then(wasm_bindgen::JsCast::dyn_into::<js_sys::Promise>)
    else {
        return false;
    };
    match JsFuture::from(promise).await {
        Ok(_) => true,
        Err(error) => {
            web_sys::console::warn_2(
                &JsValue::from_str("クリップボードへのコピーに失敗しました"),
                &error,
            );
            false
        }
    }
}

/// コピー成功時に押したボタンの右上へ2秒出す札。カーソルはボタンの上にあるため、
/// ボタン基準の配置でカーソルの右上に出る。座標のインライン指定は使わない。
#[component]
pub(crate) fn CopyDonePopup(show: bool) -> impl IntoView {
    view! {
        {show
            .then(|| view! {
                <span role="status" class="copy-done-cursor">
                    {labels::COPY_DONE}
                </span>
            })}
    }
}

#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub(crate) fn CopyableInstrumentName(
    #[prop(into)] name: String,
    #[prop(optional)] code: Option<String>,
    #[prop(into, optional)] class: Option<String>,
) -> impl IntoView {
    let display = display_text(&name);
    let copy_text = instrument_copy_text(&name, code.as_deref());
    let aria_label = labels::copy_aria_label(&copy_text);
    let button_class = class.unwrap_or_default();
    let copied = RwSignal::new(false);
    // 連打時は世代で最新だけ消し、画面離脱後は生存フラグで更新しない
    let epoch = RwSignal::new(0u32);
    let alive = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    on_cleanup({
        let alive = alive.clone();
        move || alive.store(false, std::sync::atomic::Ordering::Relaxed)
    });
    view! {
        <Button
            variant=ButtonVariant::CopyName
            class=move || format!("group {button_class}")
            aria_label=aria_label
            on_click=move |_| {
                let text = copy_text.clone();
                let alive = alive.clone();
                let now = epoch.get_untracked().wrapping_add(1);
                epoch.set(now);
                leptos::task::spawn_local(async move {
                    let current =
                        |now: u32| alive.load(std::sync::atomic::Ordering::Relaxed) && epoch.get_untracked() == now;
                    if try_copy_to_clipboard(text).await {
                        if current(now) {
                            copied.set(true);
                            gloo_timers::future::TimeoutFuture::new(2000).await;
                            if current(now) {
                                copied.set(false);
                            }
                        }
                    } else if current(now) {
                        copied.set(false);
                    }
                });
            }
        >
            <span>{display}</span>
            {move || view! { <CopyDonePopup show=copied.get() /> }}
            <svg
                xmlns="http://www.w3.org/2000/svg"
                width="12"
                height="12"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true"
                class="copy-icon shrink-0"
            >
                <rect x="9" y="9" width="13" height="13" rx="2" ry="2" />
                <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
            </svg>
        </Button>
    }
}

#[cfg(test)]
mod tests;
