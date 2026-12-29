use super::CsvKindRowData;
use crate::features::csv_page::CsvPageKindExt;
use crate::features::csv_sync;
use crate::features::csv_sync::{CsvKind, CsvSyncStore};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::disclosure::ChevronIcon;
use crate::ui::popup_menu::PopupMenu;
use crate::ui::{focus, labels};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

const FILE_IMPORT_ICON: &str = r#"<path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M7 16a4 4 0 01-.88-7.903A5 5 0 1115.9 6L16 6a5 5 0 011 9.9M12 12v6m0-6l-2.5 2.5M12 12l2.5 2.5"/>"#;

#[derive(Clone, Copy)]
pub(crate) enum CsvAction {
    Import,
    Delete {
        rows: Memo<Vec<CsvKindRowData>>,
        on_delete: Callback<CsvKind>,
    },
}

#[component]
pub(crate) fn CsvKindMenu(csv_sync: CsvSyncStore, action: CsvAction) -> impl IntoView {
    let open = RwSignal::new(false);
    let menu = PopupMenu::new();
    menu.bind(open.into(), move || {
        open.set(false);
        // 外側の余白を押したときだけ戻し、Tab や別のボタンへの移動を妨げない。
        request_animation_frame(move || {
            if let Some(trigger) = menu.trigger.try_get_untracked().flatten()
                && focus::active_element()
                    .is_none_or(|el| matches!(el.tag_name().as_str(), "BODY" | "MAIN"))
            {
                focus::focus_without_scroll(&trigger);
            }
        });
    });
    let (label, id, class) = match action {
        CsvAction::Import => (
            labels::CSV_MANAGE_FILE_IMPORT,
            "csv-import",
            "popup-menu csv-file-menu",
        ),
        CsvAction::Delete { .. } => (
            labels::CSV_MANAGE_DELETE,
            "csv-delete",
            "popup-menu csv-delete-menu",
        ),
    };
    let select = move |kind| {
        open.set(false);
        menu.focus_trigger();
        match action {
            CsvAction::Import => {
                if let Some(input) = document()
                    .get_element_by_id(&self::input_id(kind))
                    .and_then(|element| element.dyn_into::<web_sys::HtmlInputElement>().ok())
                {
                    input.click();
                }
            }
            CsvAction::Delete { on_delete, .. } => on_delete.run(kind),
        }
    };
    view! {
        <div class=class node_ref=menu.container>
            <Button
                variant=ButtonVariant::Ghost
                class="csv-picker"
                aria_expanded=open
                aria_controls=id
                on_click=move |_| open.update(bool::toggle)
                node_ref=menu.trigger
            >
                {matches!(action, CsvAction::Import).then(|| view! {
                    <svg class="shrink-0 w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"
                        aria-hidden="true" inner_html=FILE_IMPORT_ICON />
                })}
                {label}
                <ChevronIcon expanded=open class="h-4 w-4 shrink-0" />
            </Button>
            <div
                id=id
                role="group"
                aria-label=label
                hidden=move || !open.get()
                class="csv-kind-menu popup-menu-panel z-40 mt-1 rounded-lg border border-border bg-surface p-1 shadow-lg"
            >
                {CsvKind::ALL.into_iter().map(|kind| {
                    let count = move || match action {
                        CsvAction::Import => None,
                        CsvAction::Delete { rows, .. } => rows.with(|rows| rows[kind.index()].saved_count()),
                    };
                    let disabled = move || match action {
                        CsvAction::Import => csv_sync.file_import_blocked(kind),
                        CsvAction::Delete { .. } => count() == Some(0)
                            || csv_sync.deleting(&[kind]) || csv_sync.importing(kind),
                    };
                    let variant = match action {
                        CsvAction::Import => ButtonVariant::MenuItem,
                        CsvAction::Delete { .. } => ButtonVariant::MenuItemDanger,
                    };
                    view! {
                        <Button
                            variant
                            class="min-h-11 flex items-center gap-2 rounded disabled:opacity-50 disabled:hover:bg-transparent"
                            disabled=disabled
                            on_click=move |_| select(kind)
                        >
                            {kind.page_label()}
                            {matches!(action, CsvAction::Delete { .. }).then(|| view! {
                                <span class="ml-auto tabular-nums">
                                    {move || count().map_or_else(|| labels::MISSING.to_string(), labels::count)}
                                </span>
                            })}
                        </Button>
                    }
                }).collect_view()}
            </div>
        </div>
    }
}

fn input_id(kind: CsvKind) -> String {
    format!("csv-file-input-{}", kind.key())
}

#[component]
pub(super) fn CsvFileInput(kind: CsvKind, csv_sync: CsvSyncStore) -> impl IntoView {
    view! {
        <input
            type="file"
            accept=".csv"
            hidden
            id=self::input_id(kind)
            data-testid="csv-file-input"
            disabled=move || csv_sync.file_import_blocked(kind)
            aria-label=labels::CSV_FILE_SELECT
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
