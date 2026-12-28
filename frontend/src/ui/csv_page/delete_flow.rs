use crate::features::csv_page::CsvPageKindExt;
use crate::features::csv_sync::{CsvKind, CsvKindExt, CsvSyncStore};
use crate::ui::confirm_modal::ConfirmDeleteModal;
use crate::ui::{format, labels};
use leptos::prelude::*;
use shared::csv_kind_stats::CsvKindStat;

#[component]
pub(crate) fn CsvDeleteConfirm(
    kind: CsvKind,
    stat: ReadSignal<Option<Result<CsvKindStat, String>>>,
    csv_sync: CsvSyncStore,
    deleting: Memo<bool>,
    on_confirm: Callback<()>,
    on_cancel: Callback<()>,
) -> impl IntoView {
    let ready = Memo::new(move |_| {
        !csv_sync.importing(kind)
            && stat.with(|result| matches!(result, Some(Ok(row)) if row.count > 0))
    });
    let error = Memo::new(move |_| {
        csv_sync
            .csv_meta(kind)
            .error
            .or_else(|| stat.get().and_then(Result::err))
    });
    let confirm = move || {
        if ready.get_untracked() && !deleting.get_untracked() {
            on_confirm.run(());
        }
    };
    let cancel = move || {
        if !deleting.get_untracked() {
            on_cancel.run(());
        }
    };
    view! {
        {move || {
            let (description, count) = match stat.get() {
                None => (labels::CSV_DELETE_CHECKING.to_string(), None),
                Some(Err(_)) => (labels::CSV_DELETE_COUNT_FAILED.to_string(), None),
                Some(Ok(row)) => {
                    let range = self::date_range(kind, &row);
                    (
                        labels::csv_manage_delete_confirm_description(kind.page_label(), range.as_deref()),
                        usize::try_from(row.count).ok(),
                    )
                }
            };
            view! {
                <ConfirmDeleteModal
                    title=labels::csv_manage_delete_confirm_title(kind.page_label())
                    description=description
                    warning=|| view! { <strong>{labels::CSV_DELETE_WARNING}</strong> }
                    item_count=count
                    confirm_label=labels::DELETE_CONFIRM.to_string()
                    loading=deleting
                    confirm_ready=ready
                    error=error
                    on_confirm=confirm
                    on_cancel=cancel
                />
            }
        }}
    }
}

fn date_range(kind: CsvKind, stat: &CsvKindStat) -> Option<String> {
    let date = if kind.receipts_tab().is_some() {
        format::format_iso_date
    } else {
        format::format_price_date
    };
    Some(labels::receipt_period_short(
        &date(stat.date_from.as_deref()?),
        &date(stat.date_to.as_deref()?),
    ))
}
