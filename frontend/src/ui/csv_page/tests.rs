use super::*;
use crate::features::csv_sync::CsvKind;
use crate::features::csv_sync::KindStatus;

#[test]
fn menu_closes_when_the_table_is_disposed() {
    let owner = Owner::new();
    let menu = owner.with(|| KindFlag {
        slot: RwSignal::new(Some(CsvKind::Dividend)),
        kind: CsvKind::Dividend,
    });
    assert!(menu.get());
    owner.cleanup();
    assert!(!menu.get());
}

fn row(sync_status: Option<KindStatus>, count: Option<i64>) -> CsvKindRowData {
    CsvKindRowData {
        kind: CsvKind::Dividend,
        count,
        latest_imported_at: None,
        sync_status,
    }
}

#[test]
fn stale_status_uses_same_text_as_fresh_and_differs_only_by_state() {
    for days in 1..=7 {
        let stale = CsvRowStatus::dated(CsvKind::AssetBalance, days, "2026/10/20", "12:00");
        let fresh = CsvRowStatus::dated(CsvKind::Dividend, days, "2026/10/20", "12:00");
        assert_eq!(stale.text, fresh.text);
        assert_ne!(stale.state, fresh.state);
    }
}

#[test]
fn dated_status_marks_fresh_and_stale_by_kind() {
    for (kind, days, state) in [
        (CsvKind::AssetBalance, 0, RowState::Fresh),
        (CsvKind::FundBalance, 1, RowState::Stale),
        (CsvKind::Dividend, 7, RowState::Fresh),
        (CsvKind::DomesticStock, 8, RowState::Stale),
        (CsvKind::MutualFund, 40, RowState::Stale),
    ] {
        let status = CsvRowStatus::dated(kind, days, "2026/10/20", "12:00");
        assert_eq!(status.state, state);
        assert!(!status.text.contains("要更新"));
        assert!(
            status.text.contains(labels::CSV_MANAGE_IMPORTED_PREFIX),
            "状態は最終取り込みだけを出す"
        );
    }
    // 色の区別は値の一致でなく新旧の違いで確かめる(見た目の固定化を避ける)
    assert_ne!(RowState::Fresh.text_class(), RowState::Stale.text_class());
}

#[test]
fn status_distinguishes_failure_unknown_and_never() {
    let failure = KindStatus::Failed {
        reason: "理由".to_string(),
    };
    let today = (2027, 1, 1);
    let failed = CsvRowStatus::of(&row(Some(failure), Some(1)), today);
    assert_eq!(failed.state, RowState::Failed);
    assert_eq!(failed.error_detail.as_deref(), Some("理由"));

    let unknown = CsvRowStatus::of(&row(None, None), today);
    assert_eq!(unknown.state, RowState::Unknown);
    assert_eq!(unknown.error_detail, None);

    let never = CsvRowStatus::of(&row(Some(KindStatus::Waiting), Some(0)), today);
    assert_eq!(never.state, RowState::Never);
    assert_eq!(never.error_detail, None);
}

#[test]
fn status_dot_appears_only_for_dated_or_active_status() {
    for state in [
        RowState::Fresh,
        RowState::Stale,
        RowState::Failed,
        RowState::Fetching,
        RowState::Importing,
        RowState::Confirming,
    ] {
        assert!(state.dot_class().is_some(), "{state:?} は点を出す");
    }
    for state in [RowState::Never, RowState::Unknown, RowState::Skipped] {
        assert!(state.dot_class().is_none(), "{state:?} は点を出さない");
    }
}

#[test]
fn saved_count_preserves_missing_and_clamps_negative_to_zero() {
    let row = |count| row(None, count);
    assert_eq!(row(None).saved_count(), None);
    assert_eq!(row(Some(0)).saved_count(), Some(0));
    assert_eq!(row(Some(-5)).saved_count(), Some(0));
    assert_eq!(row(Some(12)).saved_count(), Some(12));
    assert_eq!(
        row(Some(i64::MAX)).saved_count(),
        Some(usize::try_from(i64::MAX).unwrap_or(usize::MAX))
    );
}
