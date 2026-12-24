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
    let current = Memo::new(move |_| stat.get().and_then(Result::ok));
    let count = Memo::new(move |_| {
        current.with(|stat| {
            stat.as_ref()
                .and_then(|stat| usize::try_from(stat.count).ok())
                .unwrap_or_default()
        })
    });
    let ready = Memo::new(move |_| !csv_sync.importing(kind) && count.get() > 0);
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
            let count = count.get();
            let range = current.get().and_then(|stat| {
                let date = if kind.receipts_tab().is_some() {
                    format::format_iso_date
                } else {
                    format::format_price_date
                };
                Some(labels::receipt_period_short(&date(stat.date_from.as_deref()?), &date(stat.date_to.as_deref()?)))
            });
            view! {
                <ConfirmDeleteModal
                    title=labels::csv_manage_delete_confirm_title(kind.page_label())
                    description=labels::csv_manage_delete_confirm_description(kind.page_label(), range.as_deref(), count)
                    item_count=count
                    confirm_label=labels::csv_manage_delete_confirm_button(count)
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
