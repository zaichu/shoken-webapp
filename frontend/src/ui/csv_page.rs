mod delete_flow;
mod kind_menu;
mod row_status;

use crate::features::csv_page::CsvPageKindExt;
use crate::features::csv_sync::{CsvKind, CsvSyncStore, KindStatus};
use crate::session;
use crate::support::clock;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::focus;
use crate::ui::labels;
use leptos::prelude::*;
use row_status::{CsvRowStatus, RowState};

pub(crate) use delete_flow::CsvDeleteConfirm;
pub(crate) use kind_menu::{CsvAction, CsvKindMenu};

/// 種類ごとの行データ。統計が未取得なら count は None
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CsvKindRowData {
    pub kind: CsvKind,
    pub count: Option<i64>,
    pub latest_imported_at: Option<String>,
    /// csv_syncの状態
    pub sync_status: Option<KindStatus>,
}

impl CsvKindRowData {
    fn saved_count(&self) -> Option<usize> {
        self.count
            .map(|count| usize::try_from(count.max(0)).unwrap_or(usize::MAX))
    }
}

/// CSV 管理画面の取得カード
#[component]
pub(crate) fn CsvManageFetchCard(csv_sync: CsvSyncStore) -> impl IntoView {
    let session = session::use_session();
    let running = Memo::new(move |_| csv_sync.running());
    view! {
        <section class="rounded-lg border border-border bg-surface-sunken p-4 max-md:pb-2">
            <div class="flex flex-col md:flex-row md:flex-wrap md:items-center md:justify-between gap-4">
                <h2 class="text-heading font-bold text-text">{labels::CSV_MANAGE_FETCH_TITLE}</h2>
                <Show when=move || session.user.get().is_some()>
                    <div class="csv-manage-fetch-actions">
                        {move || {
                            if running.get() {
                                view! {
                                    <Button
                                        variant=ButtonVariant::Secondary(ButtonSize::Md)
                                        testid="csv-fetch-button"
                                        on_click=move |_| csv_sync.cancel()
                                        class="w-full"
                                    >
                                        {labels::CANCEL}
                                    </Button>
                                }.into_any()
                            } else {
                                view! {
                                    <Button
                                        variant=ButtonVariant::Primary(ButtonSize::Md)
                                        testid="csv-fetch-button"
                                        disabled=move || csv_sync.import_blocked(&CsvKind::ALL)
                                        on_click=move |_| csv_sync.start()
                                        class="w-full"
                                    >
                                        {labels::CSV_MANAGE_FETCH_BUTTON}
                                    </Button>
                                }.into_any()
                            }
                        }}
                        <CsvKindMenu csv_sync action=CsvAction::Import />
                    </div>
                </Show>
            </div>
        </section>
    }
}

/// 表側の「開いている種類」を、1つの種類の開閉フラグとして読み書きする。
/// 件数・状態の更新で行が作り直されても、開閉の状態が残る
#[derive(Clone, Copy)]
pub(super) struct KindFlag {
    slot: RwSignal<Option<CsvKind>>,
    kind: CsvKind,
}

impl KindFlag {
    pub(super) fn get(self) -> bool {
        self.slot.try_get().flatten() == Some(self.kind)
    }

    pub(super) fn set(self, open: bool) {
        if open {
            self.slot.set(Some(self.kind));
        } else if self.slot.get_untracked() == Some(self.kind) {
            self.slot.set(None);
        }
    }

    pub(super) fn toggle(self) {
        self.set(self.slot.get_untracked() != Some(self.kind));
    }
}

#[component]
fn CsvKindRow(
    row_data: CsvKindRowData,
    today: clock::Date,
    csv_sync: CsvSyncStore,
    detail_kind: RwSignal<Option<CsvKind>>,
) -> impl IntoView {
    let kind = row_data.kind;
    let saved_count = row_data.saved_count();
    let status = CsvRowStatus::of(&row_data, today);
    let row_class = if status.state == RowState::Failed {
        "csv-kind-row csv-kind-row-failed border-t border-border-subtle"
    } else {
        "csv-kind-row border-t border-border-subtle"
    };
    view! {
        <tr class=row_class data-kind=kind.key()>
            <td class="px-4 py-3 @max-4xl:pr-0 @max-4xl:pb-0">
                <span class="text-text font-bold">{kind.page_label()}</span>
            </td>
            <td
                class="csv-kind-count text-right text-text-muted wrap-anywhere tabular-nums"
                data-testid="saved-count"
            >
                {saved_count.map_or_else(|| labels::MISSING.to_string(), labels::count)}
            </td>
            <td class="csv-kind-status @max-4xl:text-cell">
                <CsvStatusCell status detail_open=KindFlag { slot: detail_kind, kind } />
            </td>
            <td class="csv-kind-actions whitespace-nowrap text-right">
                <Button
                    variant=ButtonVariant::Secondary(ButtonSize::Xs)
                    aria_label=labels::csv_manage_refetch_label(kind.page_label())
                    attr:id=format!("csv-refetch-{}", kind.key())
                    disabled=move || csv_sync.running() || csv_sync.import_blocked(&[kind])
                    on_click=move |_| csv_sync.start_kind(kind)
                >
                    {labels::CSV_MANAGE_REFETCH}
                </Button>
                <kind_menu::CsvFileInput kind csv_sync />
            </td>
        </tr>
    }
}

#[component]
fn CsvStatusCell(status: CsvRowStatus, detail_open: KindFlag) -> impl IntoView {
    let state = status.state;
    let has_detail = status.error_detail.is_some();
    view! {
        <div class="csv-status-line">
            <span class="inline-flex items-center gap-1.5">
                {state.dot_class().map(|dot| view! { <span class=dot aria-hidden="true"></span> })}
                <span class=state.text_class() data-status=state.key()>
                    {status.text.split_inclusive('。').map(|part| view! {
                        {part.to_string()}<wbr />
                    }).collect_view()}
                    {(state == RowState::Stale)
                        .then(|| view! {
                            <span class="sr-only">{labels::CSV_MANAGE_STATUS_STALE_SR}</span>
                        })}
                </span>
            </span>
            {has_detail
                .then(|| view! {
                    <button
                        type="button"
                        class="more-link"
                        data-testid="status-detail"
                        on:click=move |_| detail_open.toggle()
                    >
                        {labels::CSV_MANAGE_FAILED_DETAIL_LABEL}
                        <span aria-hidden="true">" ›"</span>
                    </button>
                })}
        </div>
        {move || {
            status
                .error_detail
                .clone()
                .filter(|_| detail_open.get())
                .map(|detail| view! {
                    <div
                        class="csv-detail-reason max-h-32 overflow-y-auto"
                        data-testid="status-detail-content"
                        tabindex="0"
                    >
                        {detail}
                    </div>
                })
        }}
    }
}

/// CSV 管理の本文の縦並び(取得・進行・種類の表)
#[component]
pub(crate) fn CsvManageStack(children: Children) -> impl IntoView {
    view! { <div class="flex flex-col gap-4">{children()}</div> }
}

/// 種類ごとのテーブル
#[component]
pub(crate) fn CsvKindTable(
    rows: Memo<Vec<CsvKindRowData>>,
    csv_sync: CsvSyncStore,
) -> impl IntoView {
    let detail_kind = RwSignal::new(None::<CsvKind>);
    let clock = clock::use_clock();
    view! {
        <div class="@container">
            <table class="csv-kind-table w-full" role="table">
                <colgroup class="@max-4xl:hidden">
                    <col class="csv-kind-col-kind" />
                    <col class="csv-kind-col-count" />
                    <col />
                    <col class="csv-kind-col-refetch" />
                </colgroup>
                <thead class="border-b border-border @max-4xl:hidden">
                    <tr>
                        <th class="px-4 py-3 text-left text-cell font-bold text-text-muted uppercase tracking-wider whitespace-nowrap">
                            {labels::CSV_MANAGE_COL_KIND}
                        </th>
                        <th class="px-4 py-3 text-right text-cell font-bold text-text-muted uppercase tracking-wider whitespace-nowrap">
                            {labels::CSV_MANAGE_COL_COUNT}
                        </th>
                        <th class="px-4 py-3 text-left text-cell font-bold text-text-muted uppercase tracking-wider whitespace-nowrap">
                            {labels::CSV_MANAGE_COL_STATUS}
                        </th>
                        <th class="px-4 py-3 text-right text-cell font-bold text-text-muted uppercase tracking-wider whitespace-nowrap">
                            {labels::CSV_MANAGE_COL_RAKUTEN}
                        </th>
                    </tr>
                </thead>
                <tbody class="divide-y divide-border-subtle">
                    {move || {
                        focus::keep_across_rerender();
                        let today = clock.today.get();
                        rows
                            .get()
                            .into_iter()
                            .map(|row| {
                                view! {
                                    <CsvKindRow
                                        row_data=row
                                        today
                                        csv_sync
                                        detail_kind
                                    />
                                }
                            })
                            .collect_view()
                    }}
                </tbody>
            </table>
        </div>
    }
}

#[cfg(test)]
mod tests;
