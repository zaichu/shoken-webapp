use super::{ConditionValue, labels};

#[test]
fn short_choices_preserve_the_complete_selection() {
    let single = ConditionValue::choices(&[labels::ACCOUNT_SPECIFIC_GENERAL]);
    let pair = ConditionValue::choices(&["特定", "一般"]);
    assert_ne!(single.short, pair.short);
    assert!(pair.short.contains("一般"));

    let three = ConditionValue::choices(&["特定", "一般", "NISA"]);
    assert_eq!(three.short, three.full);
    assert!(three.full.contains("一般"));
    assert!(three.full.contains("NISA"));
}

#[test]
fn period_keeps_both_years_for_screen_readers() {
    let range = ConditionValue::period("2026-01-01..2026-12-15");
    assert_eq!(range.short.matches("2026").count(), 1);
    assert_eq!(range.full.matches("2026").count(), 2);

    let cross_year = ConditionValue::period("2025-12-31..2026-12-31");
    assert!(cross_year.full.contains("2025"));
    assert!(cross_year.full.contains("2026"));
    assert_eq!(cross_year.short.matches("12/31").count(), 2);
}
