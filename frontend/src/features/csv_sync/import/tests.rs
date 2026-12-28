use super::*;

#[test]
fn invalid_content_is_skipped_before_preview() {
    assert_eq!(
        guard::inspect(
            CsvKind::Dividend,
            "入金日,商品,口座,銘柄\n2026/10/01,国内株式,特定,架空�\n"
        ),
        Some(SkipReason::Mojibake)
    );
    assert_eq!(
        guard::inspect(CsvKind::Dividend, "<html><body>login</body></html>"),
        Some(SkipReason::Html)
    );
    assert_eq!(
        guard::inspect(CsvKind::Dividend, ""),
        Some(SkipReason::Empty)
    );
}
