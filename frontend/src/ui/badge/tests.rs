use super::*;

#[test]
fn badge_variant_classes_are_distinguishable() {
    let variants = [
        BadgeVariant::Positive,
        BadgeVariant::Info,
        BadgeVariant::Accent,
        BadgeVariant::Danger,
    ];
    let classes: Vec<&str> = variants.iter().map(|variant| variant.class()).collect();
    for (i, class) in classes.iter().enumerate() {
        assert!(!class.is_empty(), "{:?}", variants[i]);
        assert!(!classes[..i].contains(class), "{:?}", variants[i]);
    }
}

#[test]
fn account_display_name_shortens_known_labels() {
    for (input, expected) in [
        ("特定口座", "特定"),
        ("特定", "特定"),
        ("一般口座", "一般"),
        ("NISA口座", "NISA"),
        ("新NISA", "NISA"),
        ("NISA成長投資枠", "NISA成長"),
        ("NISAつみたて投資枠", "NISAつみたて"),
        ("旧NISA", "旧NISA"),
    ] {
        assert_eq!(account_display_name(input), expected);
    }
}

#[test]
fn account_display_name_keeps_unknown_labels() {
    for input in [
        "特定・一般",
        "SBI証券",
        "SBI証券 東京本店第一営業部 特定口座(新NISA成長投資枠・つみたて投資枠・iDeCo・ジュニアNISA兼用) 管理番号1234567890",
        "",
    ] {
        assert_eq!(account_display_name(input), input);
    }
}

#[test]
fn account_kind_uses_the_same_categories_for_csv_and_display_names() {
    for (label, kind) in [
        ("特定", AccountKind::Specific),
        ("特定口座", AccountKind::Specific),
        ("一般", AccountKind::General),
        ("一般口座", AccountKind::General),
        ("特定・一般", AccountKind::SpecificGeneral),
        ("NISA成長", AccountKind::NisaGrowth),
        ("NISA成長投資枠", AccountKind::NisaGrowth),
        ("NISAつみたて", AccountKind::NisaTsumitate),
        ("NISAつみたて投資枠", AccountKind::NisaTsumitate),
        ("NISA", AccountKind::Nisa),
        ("新NISA", AccountKind::Nisa),
        ("NISA口座", AccountKind::Nisa),
        ("旧NISA", AccountKind::OldNisa),
        ("未設定", AccountKind::Unassigned),
        ("口座未確定", AccountKind::Unassigned),
        ("", AccountKind::Unassigned),
        ("架空証券", AccountKind::Unknown),
        ("不明なNISA口座", AccountKind::Unknown),
        ("nisa", AccountKind::Unknown),
    ] {
        assert_eq!(AccountKind::of(label), kind, "{label}");
    }
}
