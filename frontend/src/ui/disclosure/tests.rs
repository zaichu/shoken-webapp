use super::*;

#[test]
fn disclosure_style_has_class() {
    assert!(!DisclosureStyle::GroupCard.class().is_empty());
}
