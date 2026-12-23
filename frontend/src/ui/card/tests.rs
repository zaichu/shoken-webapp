use super::*;

#[test]
fn card_variant_classes_are_distinguishable() {
    let variants = [CardVariant::Panel, CardVariant::Group];
    let classes: Vec<String> = variants.iter().map(|variant| variant.class()).collect();
    for (i, class) in classes.iter().enumerate() {
        assert!(!class.is_empty(), "{:?}", variants[i]);
        assert!(!classes[..i].contains(class), "{:?}", variants[i]);
    }
}
