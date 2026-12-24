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
    assert!(menu.get_untracked());
    owner.cleanup();
    assert!(!menu.get_untracked());
}

#[test]
fn stale_status_uses_same_text_as_fresh_and_differs_only_by_key() {
    for days in 1..=7 {
        let stale = dated_status(CsvKind::AssetBalance, days, "2026/10/20", "12:00");
        let fresh = dated_status(CsvKind::Dividend, days, "2026/10/20", "12:00");
        assert_eq!(stale.text, fresh.text);
        assert_ne!(stale.key, fresh.key);
    }
}

#[test]
fn dated_status_key_marks_fresh_and_stale_by_kind() {
    for (kind, days, key, stale) in [
        (CsvKind::AssetBalance, 0, "fresh", false),
        (CsvKind::FundBalance, 1, "stale", true),
        (CsvKind::Dividend, 7, "fresh", false),
        (CsvKind::DomesticStock, 8, "stale", true),
        (CsvKind::MutualFund, 40, "stale", true),
    ] {
        let status = dated_status(kind, days, "2026/10/20", "12:00");
        assert_eq!(status.key, key);
        assert!(!status.text.contains("要更新"));
        assert!(
            status.text.contains(labels::CSV_MANAGE_IMPORTED_PREFIX),
            "状態は最終取り込みだけを出す"
        );
        // 色の区別は値の一致でなく新旧の違いで確かめる(見た目の固定化を避ける)
        let fresh_class = dated_status(CsvKind::Dividend, 0, "2026/10/20", "12:00").class;
        assert_eq!(status.class == fresh_class, !stale);
    }
}

#[test]
fn compute_status_key_distinguishes_failure_unknown_and_never() {
    let failed = compute_status(
        CsvKind::Dividend,
        Some(&KindStatus::Failed {
            reason: "理由".to_string(),
        }),
        None,
        true,
    );
    assert_eq!(failed.key, "failed");
    assert!(failed.has_error_detail);

    let unknown = compute_status(CsvKind::Dividend, None, None, false);
    assert_eq!(unknown.key, "unknown");
    assert!(!unknown.has_error_detail);

    let never = compute_status(CsvKind::Dividend, None, None, true);
    assert_eq!(never.key, "never");
    assert!(!never.has_error_detail);
}

#[test]
fn status_dot_appears_only_for_dated_or_active_status() {
    for key in [
        "fresh",
        "stale",
        "failed",
        "fetching",
        "importing",
        "confirming",
    ] {
        assert!(status_dot_class(key).is_some(), "{key} は点を出す");
    }
    for key in ["never", "unknown", "skipped"] {
        assert!(status_dot_class(key).is_none(), "{key} は点を出さない");
    }
}

#[test]
fn saved_count_preserves_missing_and_clamps_negative_to_zero() {
    let row = |count| CsvKindRowData {
        kind: CsvKind::Dividend,
        count,
        latest_imported_at: None,
        sync_status: None,
    };
    assert_eq!(row(None).saved_count(), None);
    assert_eq!(row(Some(0)).saved_count(), Some(0));
    assert_eq!(row(Some(-5)).saved_count(), Some(0));
    assert_eq!(row(Some(12)).saved_count(), Some(12));
    assert_eq!(
        row(Some(i64::MAX)).saved_count(),
        Some(usize::try_from(i64::MAX).unwrap_or(usize::MAX))
    );
}
