use crate::features::asset_balance::AssetBalanceCsvStore;
use crate::features::csv_page::CsvPageKindExt;
use crate::features::csv_sync::{CsvKind, CsvKindExt};
use crate::features::receipts::{ReceiptItem, ReceiptsStore, TabState};
use crate::support::csv_flow::CsvTabState;
use crate::ui::confirm_modal::ConfirmDeleteModal;
use crate::ui::format;
use crate::ui::labels;
use leptos::prelude::*;

#[derive(Clone, Copy)]
pub(super) struct CsvDeleteTarget {
    pub kind: CsvKind,
    pub asset_csv: AssetBalanceCsvStore,
    pub receipts_store: ReceiptsStore,
}

impl CsvDeleteTarget {
    fn tab(self) -> Option<crate::features::receipts::ReceiptsTab> {
        self.kind.receipts_tab()
    }

    pub fn meta(self) -> CsvTabState {
        match self.kind {
            CsvKind::AssetBalance => self.asset_csv.csv_meta(),
            CsvKind::FundBalance => self.asset_csv.fund_csv_meta(),
            _ => self
                .tab()
                .map_or_default(|tab| self.receipts_store.csv_meta(tab)),
        }
    }

    pub fn deleting(self) -> bool {
        self.meta().deleting
    }

    pub fn count(self) -> usize {
        match self.kind {
            CsvKind::AssetBalance => self.asset_csv.db_count(),
            CsvKind::FundBalance => self.asset_csv.fund_db_count(),
            _ => self.tab().map_or(0, |tab| self.receipts_store.count(tab)),
        }
    }

    pub fn count_ready(self) -> bool {
        match self.kind {
            CsvKind::AssetBalance => self.asset_csv.saved_count_ready(),
            CsvKind::FundBalance => self.asset_csv.fund_saved_count_ready(),
            _ => self.tab().is_some_and(|tab| {
                matches!(self.receipts_store.tab_state(tab), TabState::Ready(_))
                    && self.receipts_store.refresh_error(tab).is_none()
            }),
        }
    }

    pub fn count_error(self) -> Option<String> {
        match self.kind {
            CsvKind::AssetBalance => self.asset_csv.saved_count_error(),
            CsvKind::FundBalance => self.asset_csv.fund_saved_count_error(),
            _ => self
                .tab()
                .and_then(|tab| match self.receipts_store.tab_state(tab) {
                    TabState::Failed(message) => Some(message),
                    TabState::Loading => None,
                    TabState::Ready(_) => self.receipts_store.refresh_error(tab),
                }),
        }
    }

    pub fn date_range(self) -> Option<(String, String)> {
        match self.kind {
            CsvKind::AssetBalance => self.asset_csv.date_range(),
            CsvKind::FundBalance => self.asset_csv.fund_date_range(),
            _ => self.tab().and_then(|tab| {
                if let TabState::Ready(data) = self.receipts_store.tab_state(tab) {
                    let dates: Vec<&str> = data.rows.iter().map(ReceiptItem::date).collect();
                    if dates.is_empty() {
                        return None;
                    }
                    let min = dates.iter().min()?;
                    let max = dates.iter().max()?;
                    Some((format::format_iso_date(min), format::format_iso_date(max)))
                } else {
                    None
                }
            }),
        }
    }

    pub fn busy(self) -> bool {
        if self.deleting() {
            return true;
        }
        match self.kind {
            CsvKind::AssetBalance => self.asset_csv.list_loading(),
            CsvKind::FundBalance => self.asset_csv.fund_list_loading(),
            _ => self.receipts_store.any_tab_fetching(),
        }
    }

    pub fn prepare(self) {
        match self.kind {
            CsvKind::AssetBalance => self.asset_csv.refresh_for_delete(),
            CsvKind::FundBalance => self.asset_csv.refresh_fund_for_delete(),
            _ => {
                if let Some(tab) = self.tab() {
                    self.receipts_store.refresh_for_delete(tab);
                }
            }
        }
        self.open_confirm();
    }

    fn open_confirm(self) {
        match self.kind {
            CsvKind::AssetBalance => self.asset_csv.open_delete_confirm(),
            CsvKind::FundBalance => self.asset_csv.fund_open_delete_confirm(),
            _ => {
                if let Some(tab) = self.tab() {
                    self.receipts_store.open_delete_confirm(tab);
                }
            }
        }
    }

    pub fn confirm(self) {
        self.open_confirm();
        match self.kind {
            CsvKind::AssetBalance => self.asset_csv.confirm_delete_all(),
            CsvKind::FundBalance => self.asset_csv.fund_confirm_delete_all(),
            _ => {
                if let Some(tab) = self.tab() {
                    self.receipts_store.confirm_delete_all(tab);
                }
            }
        }
    }
}

#[component]
#[expect(
    clippy::large_types_passed_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub(super) fn CsvDeleteConfirm(
    target: CsvDeleteTarget,
    show: super::KindFlag,
    delete_error: RwSignal<Option<String>>,
    on_stats_changed: Callback<()>,
) -> impl IntoView {
    let was_deleting = RwSignal::new(false);

    let deleting = Memo::new(move |_| target.deleting());
    let delete_count = Memo::new(move |_| target.count());
    let delete_count_ready = Memo::new(move |_| target.count_ready());
    let delete_count_error = Memo::new(move |_| target.count_error());
    let date_range = Memo::new(move |_| target.date_range());

    let confirm_delete = move || {
        delete_error.set(None);
        target.confirm();
    };

    let cancel_delete = move || {
        if !deleting.get_untracked() {
            show.set(false);
            delete_error.set(None);
        }
    };

    Effect::new(move |_| {
        let deleting_now = target.meta().deleting;
        if deleting_now {
            was_deleting.set(true);
            return;
        }
        if !was_deleting.get_untracked() || !show.get() {
            return;
        }
        was_deleting.set(false);
        on_stats_changed.run(());
        if let Some(message) = target.meta().error {
            delete_error.set(Some(message));
        } else {
            show.set(false);
            delete_error.set(None);
        }
    });

    let kind = target.kind;
    view! {
        {move || {
            show.get().then(|| {
                let count = delete_count.get();
                let range = date_range
                    .get()
                    .map(|(min, max)| labels::receipt_period_short(&min, &max));
                view! {
                    <ConfirmDeleteModal
                        title=labels::csv_manage_delete_confirm_title(kind.page_label())
                        description=labels::csv_manage_delete_confirm_description(
                            kind.page_label(),
                            range.as_deref(),
                            count,
                        )
                        item_count=count
                        confirm_label=labels::csv_manage_delete_confirm_button(count)
                        loading=deleting
                        confirm_ready=delete_count_ready
                        error=Memo::new(move |_| {
                            delete_error.get().or_else(|| delete_count_error.get())
                        })
                        on_confirm=confirm_delete
                        on_cancel=cancel_delete
                    />
                }
            })
        }}
    }
}
