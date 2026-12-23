use super::*;

#[test]
fn chunk_boundary_ignores_only_record_terminators() {
    for ending in ["", "\n", "\r\n"] {
        let row = "\"a\nb\",1";
        let csv = format!(
            "{}{row}\r\n{row}{ending}",
            "x\n".repeat(super::CSV_CHUNK_ROWS - 1)
        );
        let bytes = csv.as_bytes();
        let records = super::record_ranges(bytes);
        let groups = super::chunk_record_groups(bytes, &records, super::CSV_CHUNK_ROWS);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].len(), super::CSV_CHUNK_ROWS + 1);
        assert_eq!(groups[0].last().map(|record| record.1), Some(bytes.len()));
    }
    let bytes = b"\"a\nb\",1\r\n\"a\r\nb\",1\n";
    let records = super::record_ranges(bytes);
    assert_eq!(super::chunk_record_groups(bytes, &records, 1).len(), 2);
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
