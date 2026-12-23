use super::*;

#[test]
fn disclosure_style_has_class() {
    assert_ne!(DisclosureStyle::GroupCard.class(), "");
}
