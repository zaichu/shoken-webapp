use super::*;

#[test]
fn button_classes_preserves_variant_and_extra_input() {
    for variant in [
        ButtonVariant::Primary(ButtonSize::Md),
        ButtonVariant::Secondary(ButtonSize::Xs),
        ButtonVariant::SecondaryNoWrap(ButtonSize::Sm),
        ButtonVariant::SecondaryDanger(ButtonSize::Sm),
        ButtonVariant::Header(ButtonSize::Sm),
        ButtonVariant::DangerSolid(ButtonSize::Sm),
        ButtonVariant::Ghost,
        ButtonVariant::Retry,
        ButtonVariant::CopyName,
        ButtonVariant::AssetSortColumn,
        ButtonVariant::ConditionChip,
        ButtonVariant::AddCondition,
        ButtonVariant::ConditionOption,
        ButtonVariant::SearchClear,
        ButtonVariant::PageTab,
        ButtonVariant::Segmented,
        ButtonVariant::YearOption,
        ButtonVariant::MenuItem,
        ButtonVariant::MenuItemDanger,
        ButtonVariant::RowButton,
    ] {
        let base = button_classes(variant, "");
        assert_eq!(base, variant.classes());
        assert_eq!(
            button_classes(variant, "custom-a custom-b"),
            format!("{base} custom-a custom-b")
        );
    }
}
