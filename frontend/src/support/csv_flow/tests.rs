use super::*;

fn preview(rows: Vec<serde_json::Value>) -> CsvPreviewResponse {
    CsvPreviewResponse {
        total_rows: rows.len(),
        valid_rows: rows.len(),
        errors: Vec::new(),
        rows,
    }
}

#[test]
fn equivalent_trades_stay_together_at_chunk_boundary() {
    let mut rows = vec![serde_json::json!({"shares": 200}); super::CSV_CHUNK_ROWS - 1];
    rows.extend(vec![serde_json::json!({"shares": 100}); 2]);
    let groups = super::chunk_record_groups(&preview(rows), super::CSV_CHUNK_ROWS).unwrap();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].len(), super::CSV_CHUNK_ROWS - 1);
    assert_eq!(groups[1], [499, 500]);
}

#[test]
fn distant_repeats_do_not_pull_intervening_rows_into_one_chunk() {
    let mut result = preview(
        ["a", "b", "d", "e", "a"]
            .map(serde_json::Value::from)
            .into(),
    );
    result.errors.push(shared::csv_import::CsvRowError {
        row: 3,
        message: String::new(),
    });
    result.total_rows += 1;
    let groups = super::chunk_record_groups(&result, 3).unwrap();
    assert_eq!(groups, [vec![0, 1, 5], vec![2, 3, 4]]);
}

#[test]
fn oversized_identical_group_cannot_be_split_safely() {
    let result = preview(vec![
        serde_json::json!({"shares": 100});
        super::CSV_CHUNK_ROWS + 1
    ]);
    assert!(super::chunk_record_groups(&result, super::CSV_CHUNK_ROWS).is_err());
}

#[test]
fn chunk_boundary_ignores_only_record_terminators() {
    for ending in ["", "\n", "\r\n"] {
        let row = "\"a\nb\",1";
        let csv = format!("{row}\r\n,,\n\"a\r\nb\",1\n{row}{ending}");
        let bytes = csv.as_bytes();
        let records = super::record_ranges(bytes);
        let data = super::nonempty_records(bytes, &records);
        let rows = ["a\nb", "a\r\nb", "a\nb"].map(serde_json::Value::from);
        let groups = super::chunk_record_groups(&preview(rows.into()), 2).unwrap();
        assert_eq!(groups, [vec![0, 2], vec![1]]);
        assert_eq!(
            super::chunk_bytes(bytes, 0, &data, &groups[0]),
            format!("{row}\r\n{row}{ending}").as_bytes()
        );
    }
}

#[test]
fn ensure_csv_filename_appends_csv_only_when_missing() {
    assert_eq!(ensure_csv_filename("positions"), "positions.csv");
    assert_eq!(ensure_csv_filename("positions.txt"), "positions.txt.csv");
    assert_eq!(ensure_csv_filename("positions.csv"), "positions.csv");
    assert_eq!(ensure_csv_filename("POSITIONS.CSV"), "POSITIONS.CSV");
}

#[test]
fn begin_delete_requires_confirm_and_is_busy_gated() {
    let mut state = CsvTabState::default();
    assert!(!state.begin_delete());
    state.open_delete_confirm();
    assert!(state.begin_delete());
    assert!(!state.begin_delete());
    state.finish_delete(Ok(()));
    assert!(!state.deleting);
}

#[test]
fn finish_delete_keeps_error_on_failure() {
    let mut state = CsvTabState::default();
    state.open_delete_confirm();
    assert!(state.begin_delete());
    state.finish_delete(Err("x".to_string()));
    assert!(!state.deleting);
    assert_eq!(state.error.as_deref(), Some("x"));
}
