use super::{ConditionValue, labels};

#[test]
fn short_choices_preserve_the_complete_selection() {
    let single = ConditionValue::choices(&[labels::ACCOUNT_SPECIFIC_GENERAL]);
    let pair = ConditionValue::choices(&["特定", "一般"]);
    assert_ne!(single.short, pair.short);
    assert!(pair.short.contains("一般"));

    let three = ConditionValue::choices(&["特定", "一般", "NISA"]);
    assert!(three.short.contains(&labels::composition_others(2)));
    assert!(three.full.contains("一般"));
    assert!(three.full.contains("NISA"));
}

#[test]
fn only_long_pairs_and_larger_selections_need_a_count() {
    let short = ConditionValue::choices(&["特定", "NISA"]);
    assert!(short.short.contains("NISA"));
    let long = ConditionValue::choices(&["特定", "NISA成長"]);
    assert!(long.short.contains(&labels::composition_others(1)));
    assert!(long.full.contains("NISA成長"));
    let one = ConditionValue::choices(&["NISAつみたて"]);
    assert_eq!(one.full, one.short);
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
