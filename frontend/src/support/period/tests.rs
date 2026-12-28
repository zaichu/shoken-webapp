use super::*;

#[test]
fn range_query_supports_empty_and_open_ranges() {
    assert_eq!(build_range_query("", ""), "");
    assert_eq!(build_range_query("2026-06-01", ""), "2026-06-01..");
    assert_eq!(build_range_query("", "2026-06-30"), "..2026-06-30");
    assert_eq!(
        build_range_query("2026-06-01", "2026-06-30"),
        "2026-06-01..2026-06-30"
    );
}

#[test]
fn year_survives_switching_between_year_and_month() {
    let mut period = Period::default();
    period.select_year("2025".into());
    period.change_date_segment(DateSegment::Month);
    assert_eq!(period.date_inputs.year_value, "2025");
    assert_eq!(period.query, "2025");

    period.date_inputs.month_value = "12".into();
    period.select_year("2024".into());
    assert_eq!(period.query, "2024-12");
    period.change_date_segment(DateSegment::Year);
    assert_eq!(period.date_inputs.year_value, "2024");
    assert_eq!(period.query, "2024");
    assert_eq!(period.date_inputs.month_value, "");
}
