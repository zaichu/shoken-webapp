use super::*;

#[test]
fn month_selection_fills_only_a_missing_year_and_clearing_keeps_the_year() {
    let years = crate::support::list_search::create_year_options(&["2024", "2026"], |y| y);
    let mut period = Period::default();
    period.change_date_segment(DateSegment::Month);
    period.select_month(String::new(), &years);
    assert_eq!(period.query, "");
    period.select_month("11".into(), &years);
    assert_eq!(period.date_inputs.year_value, "2026");
    assert_eq!(period.query, "2026-11");
    period.select_year("2024".into());
    period.select_month("12".into(), &years);
    assert_eq!(period.query, "2024-12");
    period.select_month(String::new(), &years);
    assert_eq!(period.query, "2024");
}

#[test]
fn applying_a_range_preserves_open_and_same_day_ranges() {
    for query in ["2026-11-01..", "..2026-11-30", "2026-11-01..2026-11-01"] {
        let mut period = Period::default();
        period.set_date_query(query.into());
        assert_eq!(period.query, query);
    }
}

#[test]
fn reversed_range_query_matches_the_ordered_range_and_its_fields() {
    let mut period = Period::default();
    period.set_date_query("2026-11-30..2026-11-01".into());
    assert_eq!(period.query, "2026-11-01..2026-11-30");
    assert_eq!(period.date_segment, DateSegment::Range);
    assert_eq!(period.date_inputs.range_start, "2026-11-01");
    assert_eq!(period.date_inputs.range_end, "2026-11-30");
}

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
