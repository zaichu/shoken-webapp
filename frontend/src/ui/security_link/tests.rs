use super::*;

#[test]
fn copy_text_formats_display_and_code() {
    assert_eq!(
        instrument_copy_text("架空自動車", Some("9904")),
        "架空自動車(9904)"
    );
    assert_eq!(instrument_copy_text("架空自動車", None), "架空自動車");
    assert_eq!(instrument_copy_text("  ", Some("9904")), "—(9904)");
    assert_eq!(
        instrument_copy_text("名", Some("9904: 架空自動車")),
        "名(9904)"
    );
    assert_eq!(instrument_copy_text("名", Some("brk.b")), "名(BRK.B)");
    assert_eq!(instrument_copy_text("名", Some("  ")), "名");
}

#[test]
fn link_classes_add_bold_only_without_weight() {
    assert_eq!(
        security_link_classes("security-code-link", None, false),
        "security-code-link font-bold"
    );
    assert_eq!(
        security_link_classes("security-code-link", None, true),
        "security-code-link"
    );
    assert_eq!(
        security_link_classes(
            "security-code-link",
            Some("table-code font-normal".to_string()),
            true,
        ),
        "security-code-link table-code font-normal"
    );
}
