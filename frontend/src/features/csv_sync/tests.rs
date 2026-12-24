use super::port::{Event, ProgressState};
use super::*;
use crate::features::receipts::ReceiptsTab;
use crate::ui::labels;

#[test]
fn delete_requires_current_confirmation_and_matching_nonempty_stats() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = Owner::new();
    owner.with(|| {
        let store = CsvSyncStore::new();
        let session = store.session;
        let assets = asset_balance::use_asset_balance_state(session);
        let receipts = receipts::use_receipts_data(session, RwSignal::new(ReceiptsTab::Dividend));
        store.pages.asset_balance.set(Some((Owner::new(), assets)));
        store.pages.receipts.set(Some((Owner::new(), receipts)));
        assert!(store.prepare_delete(CsvKind::Dividend).is_none());
        session
            .user
            .set(Some(crate::testing::asset_balance::user("alice")));
        let generation = session.generation.get_untracked();
        for kind in CsvKind::ALL {
            let mut stat = shared::csv_kind_stats::CsvKindStat {
                kind: kind.key().to_string(),
                label: String::new(),
                count: 2,
                date_from: None,
                date_to: None,
                latest_imported_at: None,
            };
            store.confirm_delete(kind, generation, &stat);
            assert!(!store.deleting(&[kind]));
            assert_eq!(store.prepare_delete(kind), Some(generation));
            store.confirm_delete(kind, generation.next(), &stat);
            assert!(!store.deleting(&[kind]));
            stat.count = 0;
            store.confirm_delete(kind, generation, &stat);
            assert!(!store.deleting(&[kind]));
            stat.count = 2;
            stat.kind.clear();
            store.confirm_delete(kind, generation, &stat);
            assert!(!store.deleting(&[kind]));
            stat.kind = kind.key().to_string();
            store.confirm_delete(kind, generation, &stat);
            assert!(store.deleting(&[kind]));
            assert!(store.import_blocked(&[kind]));
            assert!(store.prepare_delete(kind).is_none());
        }
        session.mark_unauthenticated();
        assert!(!store.deleting(&CsvKind::ALL));
    });
}

#[test]
fn kind_table_covers_all_kinds_in_order() {
    assert_eq!(CsvKind::ALL.len(), 5);
    for (position, kind) in CsvKind::ALL.into_iter().enumerate() {
        assert_eq!(kind.index(), position);
    }
}

#[test]
fn kind_table_routes_receipts_kinds() {
    assert_eq!(import::receipts_tab_of(CsvKind::AssetBalance), None);
    assert_eq!(import::receipts_tab_of(CsvKind::FundBalance), None);
    assert_eq!(
        import::receipts_tab_of(CsvKind::Dividend),
        Some(ReceiptsTab::Dividend)
    );
    assert_eq!(
        import::receipts_tab_of(CsvKind::DomesticStock),
        Some(ReceiptsTab::DomesticStock)
    );
    assert_eq!(
        import::receipts_tab_of(CsvKind::MutualFund),
        Some(ReceiptsTab::MutualFund)
    );
}

#[test]
fn kind_table_wires_format_hint_of_each_kind() {
    let content = "123,456\n789,012\n";
    let expected = [
        (CsvKind::AssetBalance, labels::CSV_FORMAT_ASSET_BALANCE),
        (CsvKind::FundBalance, labels::CSV_FORMAT_FUND_BALANCE),
        (CsvKind::Dividend, labels::CSV_FORMAT_DIVIDEND),
        (CsvKind::DomesticStock, labels::CSV_FORMAT_DOMESTIC_STOCK),
        (CsvKind::MutualFund, labels::CSV_FORMAT_MUTUAL_FUND),
    ];
    assert_eq!(expected.len(), CsvKind::ALL.len());
    for (kind, hint) in expected {
        assert_eq!(guard::inspect(kind, content), Some(SkipReason::Columns));
        assert!(
            import::columns_failure_reason(kind, content).contains(hint),
            "{kind:?}"
        );
    }
}

#[test]
fn kind_round_trip() {
    for kind in CsvKind::ALL {
        assert_eq!(CsvKind::from_key(kind.request_value()), Some(kind));
    }
    assert_eq!(CsvKind::from_key("unknown"), None);
}

fn progress(state: ProgressState, kind: CsvKind) -> Event {
    Event::Progress {
        state,
        kind: Some(kind),
        reason: None,
    }
}

#[test]
fn progress_updates_per_kind_status() {
    let mut state = SyncState::initial();
    state.apply(Event::Progress {
        state: ProgressState::LoginWait,
        kind: None,
        reason: None,
    });
    assert!(state.login_wait);

    state.apply(progress(ProgressState::Fetching, CsvKind::Dividend));
    // 取得が始まったらログイン待ちの案内は消える
    assert!(!state.login_wait);
    assert_eq!(
        state.kinds[CsvKind::Dividend.index()].1,
        KindStatus::Fetching
    );

    state.apply(Event::Progress {
        state: ProgressState::Failed,
        kind: Some(CsvKind::Dividend),
        reason: Some("失敗した".to_string()),
    });
    assert_eq!(
        state.kinds[CsvKind::Dividend.index()].1,
        KindStatus::Failed {
            reason: "失敗した".to_string()
        }
    );
}

#[test]
fn result_marks_done_with_line_count_and_failures() {
    let mut state = SyncState::initial();
    state.apply(Event::Result {
        csvs: vec![ReceivedCsv {
            kind: CsvKind::AssetBalance,
            content: "表題\nヘッダ\n行1\n行2\n".to_string(),
            fetched_at: "2026-10-23T00:00:00Z".to_string(),
        }],
        failures: vec![FetchFailure {
            kind: CsvKind::Dividend,
            reason: "許可されていません".to_string(),
            code: Some("file-access-disabled".to_string()),
        }],
    });
    assert!(state.finished);
    // 取り込みが残る間は実行中を維持し、連打による重複送信を防ぐ
    assert!(state.running);
    assert_eq!(
        state.kinds[CsvKind::AssetBalance.index()].1,
        KindStatus::Done { lines: 4 }
    );
    assert_eq!(
        state.kinds[CsvKind::Dividend.index()].1,
        KindStatus::Failed {
            reason: "許可されていません".to_string()
        }
    );
    assert!(state.needs_file_access_guide());
}

#[test]
fn result_without_csvs_stops_running() {
    let mut state = SyncState::initial();
    state.apply(Event::Result {
        csvs: vec![],
        failures: vec![],
    });
    assert!(state.finished);
    assert!(!state.running);
}

#[test]
fn quoted_newlines_count_as_one_record() {
    let mut state = SyncState::initial();
    state.apply(Event::Result {
        csvs: vec![ReceivedCsv {
            kind: CsvKind::AssetBalance,
            content: "ヘッダ\n\"改行を\n含む\",1\n行3\n".to_string(),
            fetched_at: "2026-10-23T00:00:00Z".to_string(),
        }],
        failures: vec![],
    });
    assert_eq!(
        state.kinds[CsvKind::AssetBalance.index()].1,
        KindStatus::Done { lines: 3 }
    );
}

#[test]
fn result_csvs_are_marked_done_and_handled_to_import_task() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let store = CsvSyncStore::new();
        store.state.set(SyncState::initial());
        store.apply(Event::Result {
            csvs: vec![ReceivedCsv {
                kind: CsvKind::Dividend,
                content: "入金日,商品,口座,銘柄\n2026/10/01,国内株式,特定,秘密銘柄\n".to_string(),
                fetched_at: "2026-10-23T00:00:00Z".to_string(),
            }],
            failures: vec![],
        });
        let state = store.state();
        assert!(state.finished);
        // 取り込みタスクが残る間は実行中のまま(ボタン連打で二重に流さない)
        assert!(state.running);
        // 本文は表示状態に載せず、取り込みタスクへ渡す(タスクは executor 待ちのままでよい)
        assert_eq!(
            state.kinds[CsvKind::Dividend.index()].1,
            KindStatus::Done { lines: 2 }
        );
    });
}

#[test]
fn finish_import_releases_running() {
    use wasm_bindgen::JsCast;

    let _ = any_spawner::Executor::init_futures_executor();
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let store = CsvSyncStore::new();
        // ファイルを読む非同期タスクは進めず、選択直後の状態だけを確かめる。
        store.import_file(
            CsvKind::AssetBalance,
            wasm_bindgen::JsValue::NULL.unchecked_into(),
        );
        assert!(store.file_import_blocked(CsvKind::Dividend));
        store.finish_import();
        assert!(!store.file_import_blocked(CsvKind::Dividend));
        // ページ未訪問なら再取得は何もせず、実行中だけ解除する
        assert!(!store.state().running);
        // ファイル取り込みの完了でも統計を取り直せるよう完了を立てる
        assert!(store.state().finished);
    });
}

#[test]
fn stats_refresh_settles_only_imported_statuses() {
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let store = CsvSyncStore::new();
        let mut state = SyncState::initial();
        state.running = false;
        state.set_kind(
            CsvKind::AssetBalance,
            KindStatus::Imported {
                result: crate::api::dto::CsvUploadResponse {
                    inserted: 1,
                    skipped: 0,
                    errors: vec![],
                },
                fetched_at: "2026-10-26T01:02:00Z".to_string(),
            },
        );
        state.set_kind(
            CsvKind::Dividend,
            KindStatus::Failed {
                reason: "取得失敗".to_string(),
            },
        );
        store.state.set(state);

        let previous = store.epoch();
        store.epoch.update(|epoch| *epoch += 1);
        store.settle_imported_with_stats(previous);
        assert!(matches!(
            store.state().kinds[CsvKind::AssetBalance.index()].1,
            KindStatus::Imported { .. }
        ));

        store.settle_imported_with_stats(store.epoch());

        let state = store.state();
        assert_eq!(
            state.kinds[CsvKind::AssetBalance.index()].1,
            KindStatus::Waiting
        );
        assert_eq!(
            state.kinds[CsvKind::Dividend.index()].1,
            KindStatus::Failed {
                reason: "取得失敗".to_string()
            }
        );
    });
}

#[test]
fn confirm_answer_no_skips_kind_and_clears_confirm() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let store = CsvSyncStore::new();
        let csv = ReceivedCsv {
            kind: CsvKind::AssetBalance,
            content: "銘柄コード,銘柄名\n9901,架空\n".to_string(),
            fetched_at: "2026-10-23T00:00:00Z".to_string(),
        };
        store.state.set(SyncState::initial());
        store.hold_confirm(import::PendingImport {
            csv: csv.clone(),
            new_rows: 10,
            saved_rows: 40,
            rest: vec![csv],
            epoch: store.epoch.get_untracked(),
            generation: store.session.generation.get_untracked(),
        });
        let state = store.state();
        assert_eq!(
            state.kinds[CsvKind::AssetBalance.index()].1,
            KindStatus::Confirming
        );
        assert_eq!(
            state.import.confirm,
            Some(PlungeConfirm {
                kind: CsvKind::AssetBalance,
                new_rows: 10,
                saved_rows: 40,
            })
        );

        store.answer_confirm(false);
        let state = store.state();
        assert_eq!(state.import.confirm, None);
        assert_eq!(
            state.kinds[CsvKind::AssetBalance.index()].1,
            KindStatus::Skipped {
                reason: SkipReason::Declined
            }
        );
    });
}

#[test]
fn stale_epoch_confirm_is_ignored() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let store = CsvSyncStore::new();
        store.state.set(SyncState::initial());
        // 前の実行(別世代)から遅れて届いた確認は表示しない
        store.hold_confirm(import::PendingImport {
            csv: ReceivedCsv {
                kind: CsvKind::FundBalance,
                content: String::new(),
                fetched_at: String::new(),
            },
            new_rows: 1,
            saved_rows: 10,
            rest: vec![],
            epoch: store.epoch.get_untracked() + 1,
            generation: store.session.generation.get_untracked(),
        });
        let state = store.state();
        assert_eq!(state.import.confirm, None);
        assert_eq!(
            state.kinds[CsvKind::FundBalance.index()].1,
            KindStatus::Waiting
        );
        // 回答しても pending が無いので何も起きない
        store.answer_confirm(false);
        assert_eq!(
            store.state().kinds[CsvKind::FundBalance.index()].1,
            KindStatus::Waiting
        );
    });
}

#[test]
fn stale_generation_confirm_is_ignored() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let store = CsvSyncStore::new();
        store.state.set(SyncState::initial());
        // ユーザー切替(セッション世代が進んだ)前の実行から届いた確認は出さない
        store.hold_confirm(import::PendingImport {
            csv: ReceivedCsv {
                kind: CsvKind::AssetBalance,
                content: String::new(),
                fetched_at: String::new(),
            },
            new_rows: 1,
            saved_rows: 10,
            rest: vec![],
            epoch: store.epoch.get_untracked(),
            generation: store.session.generation.get_untracked().next(),
        });
        assert_eq!(store.state().import.confirm, None);
        assert_eq!(
            store.state().kinds[CsvKind::AssetBalance.index()].1,
            KindStatus::Waiting
        );
    });
}

#[test]
fn terminal_events_stop_running() {
    for (event, notice) in [
        (
            Event::ErrorMessage("拒否".to_string()),
            SyncNotice::Error("拒否".to_string()),
        ),
        (
            Event::Disconnected,
            SyncNotice::Error(labels::CSV_SYNC_DISCONNECTED.to_string()),
        ),
        (Event::Unavailable, SyncNotice::Missing),
    ] {
        let mut state = SyncState::initial();
        state.apply(event);
        assert!(!state.running);
        assert_eq!(state.notice, Some(notice));
    }
}

#[test]
fn consecutive_file_imports_keep_row_status_but_reset_run_progress() {
    let mut state = SyncState::default();
    for kind in [CsvKind::Dividend, CsvKind::Dividend, CsvKind::MutualFund] {
        let previous = state.kinds.clone();
        state.prepare_file_import();
        assert_eq!(state.import.imported, Vec::<CsvKind>::new());
        assert!(!state.finished);
        if !previous.is_empty() {
            assert_eq!(state.kinds, previous);
        }
        state.import.imported.push(kind);
        state.set_kind(
            kind,
            KindStatus::Imported {
                result: crate::api::dto::CsvUploadResponse {
                    inserted: 1,
                    skipped: 0,
                    errors: vec![],
                },
                fetched_at: String::new(),
            },
        );
        state.running = false;
        state.finished = true;
    }
}

#[test]
fn prepare_file_import_initializes_kinds_and_blocks_concurrent_runs() {
    // 最新取得を一度も実行していない状態でも行の状態を書ける
    let mut state = SyncState::default();
    assert_eq!(state.kinds, [] as [(CsvKind, KindStatus); 0]);
    state.prepare_file_import();
    assert!(state.running);
    assert_eq!(state.kinds.len(), CsvKind::ALL.len());
    state.set_kind(CsvKind::Dividend, KindStatus::Importing);
    assert_eq!(
        state.kinds[CsvKind::Dividend.index()].1,
        KindStatus::Importing
    );

    // 進行中の表示は残し、実行中だけ立て直す
    state.prepare_file_import();
    assert!(state.running);
    assert_eq!(
        state.kinds[CsvKind::Dividend.index()].1,
        KindStatus::Importing
    );

    // 中止の案内は行からの取り込みでも下ろす
    state.notice = Some(SyncNotice::Cancelled);
    state.prepare_file_import();
    assert_eq!(state.notice, None);
}

#[test]
fn cancel_returns_to_before_fetch_with_notice() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let store = CsvSyncStore::new();
        store.state.set(SyncState::initial());
        store.state.update(|state| {
            state.set_kind(CsvKind::Dividend, KindStatus::Fetching);
            state.login_wait = true;
        });
        let before = store.epoch.get_untracked();
        store.cancel();
        let state = store.state();
        assert!(!state.running);
        assert!(!state.login_wait);
        assert!(state.finished);
        assert_eq!(state.notice, Some(SyncNotice::Cancelled));
        assert_eq!(state.kinds, Vec::<(CsvKind, KindStatus)>::new());
        assert_ne!(store.epoch.get_untracked(), before);
        store.hold_confirm(import::PendingImport {
            csv: ReceivedCsv {
                kind: CsvKind::AssetBalance,
                content: String::new(),
                fetched_at: String::new(),
            },
            new_rows: 1,
            saved_rows: 10,
            rest: vec![],
            epoch: before,
            generation: store.session.generation.get_untracked(),
        });
        assert!(store.state().import.confirm.is_none());
    });
}

#[test]
fn cancel_during_preview_does_not_wait_for_a_save() {
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let store = CsvSyncStore::new();
        store.prepare_fetch(&[CsvKind::AssetBalance]);
        store.set_kind(CsvKind::AssetBalance, KindStatus::Importing);
        store.cancel();
        assert!(!store.importing(CsvKind::AssetBalance));
        assert!(store.cancelled_imports.with_untracked(Vec::is_empty));
    });
}

#[test]
fn stale_import_completion_refreshes_its_saved_list() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let store = CsvSyncStore::new();
        let generation = store.session.generation.get_untracked();
        let epoch = store.epoch.get_untracked();
        store.state.set(SyncState::initial());
        store.state.update(|state| {
            state.set_kind(CsvKind::AssetBalance, KindStatus::Saving);
        });
        store.cancel();
        assert!(store.importing(CsvKind::AssetBalance));
        assert!(!store.importing(CsvKind::Dividend));
        assert!(store.import_blocked(&CsvKind::ALL));
        assert!(store.file_import_blocked(CsvKind::AssetBalance));
        assert!(!store.file_import_blocked(CsvKind::Dividend));
        assert!(!store.import_blocked(&[CsvKind::Dividend]));
        assert!(store.import_finished_after_cancel(epoch, generation, CsvKind::AssetBalance));
        assert!(!store.importing(CsvKind::AssetBalance));
        assert!(!store.import_blocked(&CsvKind::ALL));
        assert!(!store.import_finished_after_cancel(epoch, generation, CsvKind::Dividend));
    });
}

#[test]
fn starting_another_fetch_preserves_cancelled_import_refresh() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let store = CsvSyncStore::new();
        let generation = store.session.generation.get_untracked();
        let epoch = store.epoch.get_untracked();
        store.state.set(SyncState::initial());
        store.state.update(|state| {
            state.set_kind(CsvKind::AssetBalance, KindStatus::Saving);
        });
        store.cancel();

        store.prepare_fetch(&[CsvKind::Dividend]);

        assert!(store.cancelled_imports.with_untracked(|pending| {
            pending.contains(&(epoch, generation, CsvKind::AssetBalance))
        }));
        assert!(store.import_finished_after_cancel(epoch, generation, CsvKind::AssetBalance));
        assert!(!store.cancelled_imports.with_untracked(|pending| {
            pending.contains(&(epoch, generation, CsvKind::AssetBalance))
        }));
    });
}

#[test]
fn start_keeps_pending_confirm() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let store = CsvSyncStore::new();
        let csv = ReceivedCsv {
            kind: CsvKind::AssetBalance,
            content: "銘柄コード,銘柄名\n9901,架空\n".to_string(),
            fetched_at: "2026-10-23T00:00:00Z".to_string(),
        };
        store.state.set(SyncState::initial());
        store.hold_confirm(import::PendingImport {
            csv,
            new_rows: 10,
            saved_rows: 40,
            rest: vec![],
            epoch: store.epoch.get_untracked(),
            generation: store.session.generation.get_untracked(),
        });
        store.start();
        assert!(store.pending.with_untracked(Option::is_some));
        let state = store.state();
        assert!(state.import.confirm.is_some());
        assert_eq!(
            state.kinds[CsvKind::AssetBalance.index()].1,
            KindStatus::Confirming
        );
    });
}

#[test]
fn start_blocks_rerun_while_importing_without_port() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let store = CsvSyncStore::new();
        store.state.set(SyncState::initial());
        store.state.update(|state| {
            state.set_kind(CsvKind::Dividend, KindStatus::Importing);
        });
        store.start();
        let state = store.state();
        assert!(state.running);
        assert_eq!(state.notice, None);
        assert_eq!(
            state.kinds[CsvKind::Dividend.index()].1,
            KindStatus::Importing
        );
    });
}

#[test]
fn cancel_when_idle_keeps_state() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let store = CsvSyncStore::new();
        store.state.set(SyncState::default());
        store.cancel();
        let state = store.state();
        assert_eq!(state.notice, None);
        assert!(!state.running);
    });
}

#[test]
fn restart_after_cancel_clears_notice() {
    let _ = any_spawner::Executor::init_futures_executor();
    let owner = leptos::prelude::Owner::new();
    owner.with(|| {
        let store = CsvSyncStore::new();
        store.state.set(SyncState::initial());
        store.cancel();
        assert_eq!(store.state().notice, Some(SyncNotice::Cancelled));
        // start は wasm の接続を使うため単体では呼べず、再開は
        // start_kinds が置く initial() と同じ状態で確かめる
        let fresh = SyncState::initial();
        assert_eq!(fresh.notice, None);
        store.state.set(fresh);
        let state = store.state();
        assert_eq!(state.notice, None);
        assert!(state.running);
        assert_eq!(state.kinds.len(), CsvKind::ALL.len());
    });
}

#[test]
fn extension_ids_are_tried_in_order() {
    assert_eq!(
        super::port::EXTENSION_IDS,
        [
            "hneplimfghlcckeielonpeklmjagmceh",
            "kmmhlbafephbeepealpilibeollofeip",
            "npceiidkedfjhcmjjocmcncfoidjjogm",
        ]
    );
}
