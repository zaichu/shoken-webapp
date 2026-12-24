//! CSV管理ページ(テーブル形式)
//! 5種類のCSVを1画面の表で管理する。取得・取り込み・削除は既存の共通ロジックを使用。

use crate::api;
use crate::features::csv_sync;
use crate::features::csv_sync::{CsvKind, CsvSyncBody, CsvSyncStore};
use crate::session;
use crate::ui::csv_page::{
    CsvDeleteConfirm, CsvKindRowData, CsvKindTable, CsvManageFetchCard, CsvManageStack,
};
use crate::ui::labels;
use crate::ui::page_frame::PageFrame;
use leptos::prelude::*;
use shared::csv_kind_stats::CsvKindStat;

pub(crate) trait CsvPageKindExt {
    fn page_label(self) -> &'static str;
    fn is_fresh(&self, days_ago: i64) -> bool;
}

impl CsvPageKindExt for CsvKind {
    fn page_label(self) -> &'static str {
        match self {
            Self::AssetBalance => labels::CSV_PAGE_ASSET_STOCK,
            Self::FundBalance => labels::CSV_PAGE_ASSET_FUND,
            Self::Dividend => labels::CSV_PAGE_DIVIDEND,
            Self::DomesticStock => labels::CSV_PAGE_DOMESTIC_STOCK,
            Self::MutualFund => labels::CSV_PAGE_MUTUAL_FUND,
        }
    }

    fn is_fresh(&self, days_ago: i64) -> bool {
        match *self {
            Self::AssetBalance | Self::FundBalance => days_ago <= 0,
            Self::Dividend | Self::DomesticStock | Self::MutualFund => days_ago <= 7,
        }
    }
}

/// 戻り先の出し分け。取引明細から来たときだけ取引明細へ戻す
pub(crate) fn csv_back_target(path: &str) -> (&'static str, &'static str) {
    let href = crate::urls::csv_back_href(path);
    if href == "/receipts" {
        (href, labels::RECEIPTS_BACK)
    } else {
        (href, labels::ASSET_BALANCE_BACK)
    }
}

fn use_csv_stats(
    session: session::SessionStore,
    csv_sync: CsvSyncStore,
    delete_target: RwSignal<Option<(CsvKind, session::Generation)>>,
    delete_stat: RwSignal<Option<Result<CsvKindStat, String>>>,
) -> (Memo<Vec<CsvKindRowData>>, impl Fn() + Copy) {
    let rows = Memo::new(move |_| csv_sync.rows());
    let request_id = RwSignal::new(0_u64);
    let refresh_stats = move || {
        let id = request_id.get_untracked() + 1;
        request_id.set(id);
        let generation = session.generation.get_untracked();
        let revision = csv_sync.stats_revision();
        let target = delete_target.get_untracked();
        delete_stat.set(None);
        leptos::task::spawn_local(async move {
            let result = api::fetch_csv_kind_stats().await;
            if request_id.try_get_untracked() != Some(id)
                || !session.is_current(generation)
                || revision != csv_sync.stats_revision()
            {
                return;
            }
            if let Some((kind, confirmed)) = target
                && confirmed == generation
                && delete_target.get_untracked() == target
            {
                let stat = result
                    .as_ref()
                    .map_err(crate::api::ApiError::message)
                    .and_then(|response| {
                        csv_sync::kind_stat(response, kind)
                            .filter(|stat| usize::try_from(stat.count).is_ok())
                            .cloned()
                            .ok_or_else(|| crate::api::ApiError::Parse.message())
                    });
                delete_stat.set(Some(stat));
            }
            if let Ok(response) = result {
                csv_sync.apply_stats(&response);
            }
        });
    };

    Effect::new(move |previous: Option<(bool, usize)>| {
        let sync_state = csv_sync.state();
        let finished = sync_state.finished && !sync_state.running;
        let pending = csv_sync.pending_save_count();
        if previous
            .is_none_or(|(was_finished, waiting)| (finished && !was_finished) || pending < waiting)
        {
            refresh_stats();
        }
        (finished, pending)
    });

    (rows, refresh_stats)
}

#[component]
pub(crate) fn CsvPage() -> impl IntoView {
    let session = session::use_session();

    let csv_sync = csv_sync::use_csv_sync();

    let delete_target = RwSignal::new(None::<(CsvKind, session::Generation)>);
    let delete_stat = RwSignal::new(None::<Result<CsvKindStat, String>>);
    let (rows, refresh_stats) = self::use_csv_stats(session, csv_sync, delete_target, delete_stat);
    let open_delete = Callback::new(move |kind| {
        if let Some(generation) = csv_sync.prepare_delete(kind) {
            delete_target.set(Some((kind, generation)));
            refresh_stats();
        }
    });
    let deleting = Memo::new(move |_| {
        delete_target
            .get()
            .is_some_and(|(kind, _)| csv_sync.deleting(&[kind]))
    });
    Effect::new(move |previous: Option<bool>| {
        let active = deleting.get();
        if previous == Some(true) && !active {
            if let Some((kind, _)) = delete_target.get_untracked()
                && csv_sync.csv_meta(kind).error.is_none()
            {
                delete_target.set(None);
            }
            refresh_stats();
        }
        active
    });

    let running = RwSignal::new(false);
    Effect::new(move |_| running.set(csv_sync.running()));
    let fetch_disabled = Memo::new(move |_| csv_sync.import_blocked(&CsvKind::ALL));

    // 取り込みは行の「⋯」→「ファイルから取り込み」で OS の選択を開く
    let (back_href, back_label) = self::csv_back_target(&crate::app::current_location());

    view! {
        <PageFrame title=labels::CSV_MANAGE_TITLE back_href=back_href back_label=back_label>
            <CsvManageStack>

                {/* 取得カード */}
                <CsvManageFetchCard
                    running=running.read_only()
                    fetch_disabled=fetch_disabled
                    on_fetch=Callback::new(move |_| csv_sync.start())
                    on_cancel=Callback::new(move |_| csv_sync.cancel())
                />
                <CsvSyncBody />

                {/* 種類ごとのテーブル */}
                <section class="rounded-lg border border-border bg-surface-sunken">
                    <CsvKindTable
                        rows=rows
                        csv_sync=csv_sync
                        on_delete=open_delete
                    />
                </section>
                {move || delete_target.get().map(|(kind, generation)| {
                    let confirm = move |()| {
                        if delete_target.get_untracked() == Some((kind, generation))
                            && let Some(Ok(stat)) = delete_stat.get_untracked()
                        {
                            csv_sync.confirm_delete(kind, generation, &stat);
                        }
                    };
                    view! {
                        <CsvDeleteConfirm
                            kind=kind
                            stat=delete_stat.read_only()
                            csv_sync=csv_sync
                            deleting=deleting
                            on_confirm=Callback::new(confirm)
                            on_cancel=Callback::new(move |()| delete_target.set(None))
                        />
                    }
                })}
            </CsvManageStack>
        </PageFrame>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_kind_all_order() {
        let kinds = CsvKind::ALL;
        assert_eq!(kinds[0].page_label(), "資産管理(国内株式)");
        assert_eq!(kinds[1].page_label(), "資産管理(投資信託)");
        assert_eq!(kinds[2].page_label(), "取引明細(配当金)");
        assert_eq!(kinds[3].page_label(), "取引明細(国内株式)");
        assert_eq!(kinds[4].page_label(), "取引明細(投資信託)");
    }

    #[test]
    fn csv_kind_params_match_api() {
        let params = [
            "assetbalance",
            "fundbalance",
            "dividend",
            "domesticstock",
            "mutualfund",
        ];
        for (kind, expected) in CsvKind::ALL.into_iter().zip(params) {
            assert_eq!(kind.key(), expected);
        }
    }

    #[test]
    fn freshness_boundary_differs_between_balance_and_receipts() {
        for kind in [CsvKind::AssetBalance, CsvKind::FundBalance] {
            assert!(kind.is_fresh(0));
            assert!(!kind.is_fresh(1));
        }
        for kind in [
            CsvKind::Dividend,
            CsvKind::DomesticStock,
            CsvKind::MutualFund,
        ] {
            assert!(kind.is_fresh(0));
            assert!(kind.is_fresh(7));
            assert!(!kind.is_fresh(8));
            assert!(!kind.is_fresh(40));
        }
    }

    #[test]
    fn csv_back_returns_receipts_only_from_receipts() {
        assert_eq!(
            csv_back_target("/csv?from=receipts"),
            ("/receipts", labels::RECEIPTS_BACK)
        );
        assert_eq!(
            csv_back_target("/receipts/csv"),
            ("/receipts", labels::RECEIPTS_BACK)
        );
        assert_eq!(
            csv_back_target("/csv"),
            ("/assetbalance", labels::ASSET_BALANCE_BACK)
        );
        assert_eq!(
            csv_back_target("/assetbalance/csv"),
            ("/assetbalance", labels::ASSET_BALANCE_BACK)
        );
        assert_eq!(csv_back_target("/settings").0, "/assetbalance");
    }
}
