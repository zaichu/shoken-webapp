use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::dialog;
use crate::ui::focus;
use crate::ui::labels;
use crate::ui::state::{Spinner, SpinnerSize};
use leptos::ev;
use leptos::prelude::*;

#[component]
pub fn ConfirmDeleteModal(
    title: String,
    description: String,
    #[prop(into, optional)] warning: Option<ViewFn>,
    #[prop(optional_no_strip)] item_count: Option<usize>,
    confirm_label: String,
    loading: Memo<bool>,
    /// 実行の前提(件数の確定など)が整っているか。未整列の間は実行を押せない
    #[prop(optional)]
    confirm_ready: Option<Memo<bool>>,
    #[prop(into, optional)] error: Option<Signal<Option<String>>>,
    on_confirm: impl Fn() + Clone + 'static,
    on_cancel: impl Fn() + Copy + 'static,
) -> impl IntoView {
    let cancel_button_ref = NodeRef::<leptos::html::Button>::new();
    let root_ref = NodeRef::<leptos::html::Div>::new();
    dialog::use_page_scroll_lock();
    dialog::move_root_to_body(root_ref);
    Effect::new(move |_| {
        focus::restore_on_cleanup();
        if let Some(button) = cancel_button_ref.get() {
            focus::focus_without_scroll(&button);
        }
    });
    let confirm = move || {
        // ボタンが無効になるとキー入力が背景へ移るため、送信前にダイアログへ移す
        if let Some(root) = root_ref.get_untracked() {
            focus::focus_without_scroll(&root);
        }
        on_confirm();
    };
    // 削除要求が飛んでいる間に閉じると結果を追えなくなるため、閉じ操作は完了まで無効化する
    let try_cancel = move || {
        if !loading.get() {
            on_cancel();
        }
    };
    view! {
        <div
            class="fixed inset-0 z-50 flex items-center justify-center bg-scrim/50 p-4"
            node_ref=root_ref
            on:click=move |_| try_cancel()
            on:keydown=move |event| {
                if event.key() == "Escape" {
                    try_cancel();
                    return;
                }
                if event.key() == "Tab" {
                    focus::trap_focus(&event);
                }
            }
            role="dialog"
            aria-modal="true"
            aria-labelledby="confirm-delete-title"
            aria-describedby="confirm-delete-desc"
            tabindex="-1"
        >
            <div
                class="w-full max-w-md"
                role="presentation"
                on:click=move |event| event.stop_propagation()
            >
                <div class="dialog-panel flex w-full flex-col overflow-hidden">
                    <div class="flex items-center justify-between border-b border-border px-4 py-3">
                        <h5 id="confirm-delete-title" class="text-negative font-bold">
                            {title}
                        </h5>
                        <Button
                            variant=ButtonVariant::Secondary(ButtonSize::Xs)
                            class="shrink-0 whitespace-nowrap"
                            disabled=move || loading.get()
                            on_click=move |_| try_cancel()
                        >
                            {labels::DIALOG_CLOSE}
                        </Button>
                    </div>
                    <ConfirmDescription description warning item_count loading error />
                    <ConfirmFooter
                        cancel_button_ref
                        confirm_label
                        loading
                        confirm_ready
                        on_cancel=try_cancel
                        on_confirm=confirm
                    />
                </div>
            </div>
        </div>
    }
}

#[component]
fn ConfirmDescription(
    description: String,
    warning: Option<ViewFn>,
    item_count: Option<usize>,
    loading: Memo<bool>,
    error: Option<Signal<Option<String>>>,
) -> impl IntoView {
    let description_ref = NodeRef::<leptos::html::Div>::new();
    let alert_ref = NodeRef::<leptos::html::P>::new();
    let sync_tab_index = move || {
        if let Some(description) = description_ref.get_untracked() {
            let scrollable = description.scroll_height() > description.client_height();
            description.set_tab_index(if scrollable { 0 } else { -1 });
        }
    };
    Effect::new(move |_| {
        loading.track();
        let failed = error.is_some_and(|error| error.get().is_some());
        sync_tab_index();
        if failed && let Some(alert) = alert_ref.get() {
            alert.scroll_into_view();
        }
    });
    let resize = window_event_listener(ev::resize, move |_| sync_tab_index());
    on_cleanup(move || resize.remove());
    view! {
        <div
            id="confirm-delete-desc"
            node_ref=description_ref
            class="min-h-0 flex-1 overflow-y-auto px-4 py-4 text-body text-text-deep"
        >
            <p>{description}</p>
            {item_count
                .map(|count| {
                    view! {
                        <p class="mt-2 text-cell text-text-quiet">
                            {labels::CONFIRM_TARGET_PREFIX}
                            <strong class="text-negative">{labels::count(count)}</strong>
                            {labels::CONFIRM_TARGET_SUFFIX}
                        </p>
                    }
                })}
            {warning.map(|warning| view! { <IrreversibleNotice>{warning.run()}</IrreversibleNotice> })}
            {move || {
                error
                    .and_then(|error| error.get())
                    .map(|message| {
                        view! {
                            <p
                                class="mt-3 rounded-md border border-negative-border bg-negative-soft px-3 py-2 text-body text-negative-vivid"
                                role="alert"
                                node_ref=alert_ref
                            >
                                {message}
                            </p>
                        }
                    })
            }}
        </div>
    }
}

#[component]
fn IrreversibleNotice(children: Children) -> impl IntoView {
    view! {
        <div class="mt-3 flex items-start gap-2 rounded-md bg-negative/10 px-3 py-2 text-body text-negative">
            <svg
                class="mt-0.5 h-4 w-4 shrink-0"
                fill="none"
                stroke="currentColor"
                viewBox="0 0 24 24"
                aria-hidden="true"
            >
                <path
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    stroke-width="2"
                    d="M12 9v4m0 4h.01M10.29 3.86L1.82 18a2 2 0 001.71 3h16.94a2 2 0 001.71-3L13.71 3.86a2 2 0 00-3.42 0z"
                />
            </svg>
            <p>{children()}</p>
        </div>
    }
}

#[component]
fn ConfirmFooter(
    cancel_button_ref: NodeRef<leptos::html::Button>,
    confirm_label: String,
    loading: Memo<bool>,
    confirm_ready: Option<Memo<bool>>,
    on_cancel: impl Fn() + 'static,
    on_confirm: impl Fn() + 'static,
) -> impl IntoView {
    view! {
        <div class="flex justify-end gap-2 border-t border-border px-4 py-3">
            <Button
                variant=ButtonVariant::Secondary(ButtonSize::Md)
                class="no-print"
                disabled=move || loading.get()
                on_click=move |_| on_cancel()
                node_ref=cancel_button_ref
            >
                {labels::CANCEL}
            </Button>
            <Button
                variant=ButtonVariant::DangerSolid(ButtonSize::Md)
                class="no-print"
                disabled=move || {
                    loading.get()
                        || confirm_ready.is_some_and(|ready| !ready.get())
                }
                on_click=move |_| on_confirm()
            >
                {move || {
                    loading
                        .get()
                        .then(|| view! { <Spinner size=SpinnerSize::Sm class="mr-2" /> })
                }}
                {confirm_label}
            </Button>
        </div>
    }
}
