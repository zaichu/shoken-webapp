use super::KindFlag;
use crate::features::csv_page::CsvPageKindExt;
use crate::features::csv_sync;
use crate::features::csv_sync::{CsvKind, CsvSyncStore};
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::labels;
use crate::ui::popup_menu::PopupMenu;
use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

const REFETCH_ICON: &str = r#"<path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15"/>"#;
const FILE_IMPORT_ICON: &str = r#"<path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M7 16a4 4 0 01-.88-7.903A5 5 0 1115.9 6L16 6a5 5 0 011 9.9M12 12v6m0-6l-2.5 2.5M12 12l2.5 2.5"/>"#;
const DELETE_ICON: &str = r#"<path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/>"#;

/// 1つの種類の再取得・ファイルからの取り込み・削除
#[component]
pub(super) fn CsvRowMenu(
    kind: CsvKind,
    saved_count: Option<usize>,
    csv_sync: CsvSyncStore,
    menu_open: KindFlag,
    on_delete: Callback<CsvKind>,
) -> impl IntoView {
    let refetch_disabled = Memo::new(move |_| csv_sync.import_blocked(&[kind]));
    let file_import_disabled = Memo::new(move |_| csv_sync.file_import_blocked(kind));
    let delete_disabled = Memo::new(move |_| {
        saved_count == Some(0) || csv_sync.deleting(&[kind]) || csv_sync.importing(kind)
    });

    let menu = PopupMenu::new();
    let is_open = Signal::derive(move || menu_open.get());
    menu.close_on_outside_or_escape(is_open, move || menu_open.set(false));
    menu.focus_first_item_on_open(is_open);
    let close = move || {
        menu_open.set(false);
        menu.focus_trigger();
    };

    let file_input = NodeRef::<html::Input>::new();
    let choose_file = move || {
        close();
        if let Some(input) = file_input.get_untracked() {
            input.click();
        }
    };

    view! {
        <div class="popup-menu inline-block" node_ref=menu.container>
            <Button
                variant=ButtonVariant::Secondary(ButtonSize::Xs)
                class="inline-flex h-8 hit-area-44-x items-center justify-center rounded-md hover:bg-surface-sunken px-2 text-text-muted"
                aria_label=labels::csv_manage_menu_button_label(kind.page_label())
                aria_expanded=move || menu_open.get()
                on_click=move |_| menu_open.toggle()
                node_ref=menu.trigger
                attr:id=format!("csv-menu-{}", kind.key())
            >
                <span class="text-cell font-bold">{labels::CSV_MANAGE_COL_MENU}</span>
            </Button>
            <Show when=move || menu_open.get()>
                <div tabindex="-1" class="csv-kind-menu popup-menu-panel z-40 mt-1 w-56 overflow-hidden rounded-lg border border-border bg-surface p-1 shadow-lg">
                    <Button
                        variant=ButtonVariant::MenuItem
                        class="min-h-11 flex items-center gap-2 rounded text-text-deep"
                        disabled=refetch_disabled
                        on_click=move |_| {
                            close();
                            csv_sync.start_kind(kind);
                        }
                    >
                        {self::menu_icon(REFETCH_ICON)}
                        {labels::CSV_MANAGE_MENU_REFETCH}
                    </Button>
                    <Button
                        variant=ButtonVariant::MenuItem
                        class="min-h-11 flex items-center gap-2 rounded text-text-deep"
                        disabled=file_import_disabled
                        on_click=move |_| choose_file()
                    >
                        {self::menu_icon(FILE_IMPORT_ICON)}
                        {labels::CSV_MANAGE_MENU_FILE_IMPORT}
                    </Button>
                    <hr class="border-border my-1" />
                    <Button
                        variant=ButtonVariant::MenuItemDanger
                        class="min-h-11 flex items-center gap-2 rounded"
                        disabled=delete_disabled
                        on_click=move |_| {
                            close();
                            on_delete.run(kind);
                        }
                    >
                        {self::menu_icon(DELETE_ICON)}
                        {labels::CSV_MANAGE_MENU_DELETE}
                    </Button>
                </div>
            </Show>
        </div>
        <input
            type="file"
            accept=".csv"
            hidden
            id=format!("csv-file-input-{}", kind.key())
            data-testid="csv-file-input"
            disabled=file_import_disabled
            aria-label=labels::CSV_FILE_SELECT
            node_ref=file_input
            on:change=move |event| {
                if let Some(file) = self::take_file(&event) {
                    csv_sync.import_file(kind, csv_sync::with_csv_extension(&file));
                }
            }
        />
    }
}

/// 同じファイルをもう一度選べるよう、受け取ったら欄を空に戻す
fn take_file(event: &web_sys::Event) -> Option<web_sys::File> {
    let input = event
        .target()?
        .dyn_into::<web_sys::HtmlInputElement>()
        .ok()?;
    let file = input.files()?.get(0);
    input.set_value("");
    file
}

fn menu_icon(path: &'static str) -> impl IntoView {
    view! {
        <svg
            class="shrink-0 w-4 h-4"
            fill="none"
            stroke="currentColor"
            viewBox="0 0 24 24"
            inner_html=path
        />
    }
}
