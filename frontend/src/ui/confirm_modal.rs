use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::dialog;
use crate::ui::focus;
use crate::ui::labels;
use crate::ui::state::{Spinner, SpinnerSize};
use leptos::prelude::*;

#[component]
#[expect(
    clippy::too_many_lines,
    reason = "splitting the function is handled separately"
)]
pub fn ConfirmDeleteModal(
    title: String,
    description: String,
    #[prop(into, optional)] item_count: Option<usize>,
    confirm_label: String,
    loading: Memo<bool>,
    /// 実行の前提(件数の確定など)が整っているか。未整列の間は実行を押せない
    #[prop(optional)]
    confirm_ready: Option<Memo<bool>>,
    #[prop(into, optional)] error: Option<Signal<Option<String>>>,
    on_confirm: impl Fn() + Clone + 'static,
    on_cancel: impl Fn() + Clone + 'static,
) -> impl IntoView {
    let cancel_button_ref = NodeRef::<leptos::html::Button>::new();
    let root_ref = NodeRef::<leptos::html::Div>::new();
    dialog::use_page_scroll_lock();
    dialog::move_root_to_body(root_ref);
    Effect::new(move |_| {
        if let Some(button) = cancel_button_ref.get() {
            dialog::focus_without_scroll(&button);
        }
    });
    // 削除要求が飛んでいる間に閉じると結果を追えなくなるため、閉じ操作は完了まで無効化する
    let try_cancel = move || {
        if !loading.get() {
            on_cancel();
        }
    };
    let overlay_cancel = try_cancel.clone();
    let key_cancel = try_cancel.clone();
    let close_cancel = try_cancel.clone();
    let cancel = try_cancel.clone();
    view! {
        <div
            class="fixed inset-0 z-50 flex items-center justify-center bg-scrim/50 p-4"
            node_ref=root_ref
            on:click=move |_| overlay_cancel()
            on:keydown=move |event| {
                if event.key() == "Escape" {
                    key_cancel();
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
                            disabled=move || loading.get()
                            on_click=move |_| close_cancel()
                        >
                            {labels::DIALOG_CLOSE}
                        </Button>
                    </div>
                    <div id="confirm-delete-desc" class="min-h-0 flex-1 overflow-y-auto px-4 py-4 text-body text-text-deep">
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
                            <p>
                                <strong>{labels::CONFIRM_IRREVERSIBLE}</strong>
                                {labels::CONFIRM_UNRECOVERABLE}
                            </p>
                        </div>
                        {move || {
                            error
                                .and_then(|error| error.get())
                                .map(|message| {
                                    view! {
                                        <p
                                            class="mt-3 rounded-md border border-negative-border bg-negative-soft px-3 py-2 text-body text-negative-vivid"
                                            role="alert"
                                        >
                                            {message}
                                        </p>
                                    }
                                })
                        }}
                    </div>
                    <div class="flex justify-end gap-2 border-t border-border px-4 py-3">
                        <Button
                            variant=ButtonVariant::Secondary(ButtonSize::Md)
                            class="no-print"
                            disabled=move || loading.get()
                            on_click=move |_| cancel()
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
                </div>
            </div>
        </div>
    }
}
