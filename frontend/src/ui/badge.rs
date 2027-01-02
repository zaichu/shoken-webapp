use crate::csv_input;
use crate::ui::labels;
use leptos::prelude::*;

/// 小さな状態バッジ(span)。押せるバッジは choice::Chip を使う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeVariant {
    /// 保有銘柄の緑
    Positive,
    /// 情報の青
    Info,
    /// 注意の青紫
    Accent,
    /// 失敗・危険の赤
    Danger,
}

impl BadgeVariant {
    const fn class(self) -> &'static str {
        match self {
            Self::Positive => "badge badge-positive",
            Self::Info => "badge badge-info",
            Self::Accent => "badge badge-accent",
            Self::Danger => "badge badge-danger",
        }
    }
}

#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub fn Badge(
    variant: BadgeVariant,
    #[prop(into, optional)] class: Signal<String>,
    #[prop(into, optional)] testid: String,
    children: Children,
) -> impl IntoView {
    let testid_attr = testid.clone();
    view! {
        <span
            class=move || {
                let extra = class.get();
                let base = variant.class();
                if extra.is_empty() {
                    base.to_string()
                } else {
                    format!("{base} {extra}")
                }
            }
            data-testid=move || (!testid_attr.is_empty()).then(|| testid_attr.clone())
        >
            {children()}
        </span>
    }
}

/// 口座区分の表示名。証券会社 CSV 由来の長い名称を短い札向けの表記に直す。
/// 対応表にない文字列はそのまま返す
pub fn account_display_name(value: &str) -> &str {
    match value {
        csv_input::ACCOUNT_SPECIFIC | labels::ACCOUNT_SPECIFIC => labels::ACCOUNT_SPECIFIC,
        csv_input::ACCOUNT_GENERAL | labels::ACCOUNT_GENERAL => labels::ACCOUNT_GENERAL,
        csv_input::ACCOUNT_NISA | csv_input::ACCOUNT_NEW_NISA | csv_input::ACCOUNT_NISA_SHORT => {
            csv_input::ACCOUNT_NISA_SHORT
        }
        labels::ACCOUNT_OLD_NISA => labels::ACCOUNT_OLD_NISA,
        csv_input::ACCOUNT_NISA_GROWTH => labels::ACCOUNT_NISA_GROWTH,
        csv_input::ACCOUNT_NISA_TSUMITATE => labels::ACCOUNT_NISA_TSUMITATE,
        _ => value,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AccountKind {
    Specific,
    General,
    SpecificGeneral,
    NisaGrowth,
    NisaTsumitate,
    Nisa,
    OldNisa,
    Unknown,
    Unassigned,
}

impl AccountKind {
    pub(crate) fn of(label: &str) -> Self {
        match account_display_name(label.trim()) {
            labels::ACCOUNT_SPECIFIC => Self::Specific,
            labels::ACCOUNT_GENERAL => Self::General,
            labels::ACCOUNT_SPECIFIC_GENERAL => Self::SpecificGeneral,
            labels::ACCOUNT_NISA_GROWTH => Self::NisaGrowth,
            labels::ACCOUNT_NISA_TSUMITATE => Self::NisaTsumitate,
            csv_input::ACCOUNT_NISA_SHORT => Self::Nisa,
            labels::ACCOUNT_OLD_NISA => Self::OldNisa,
            labels::ACCOUNT_UNASSIGNED | labels::ACCOUNT_UNDECIDED | "" => Self::Unassigned,
            _ => Self::Unknown,
        }
    }

    const fn badge_class(self) -> &'static str {
        match self {
            Self::Specific => "bg-badge-specific text-badge-specific-text",
            Self::General => "bg-badge-general text-badge-general-text",
            Self::SpecificGeneral => "bg-badge-specific-general text-badge-specific-general-text",
            Self::NisaGrowth => "bg-badge-nisa-growth text-badge-nisa-growth-text",
            Self::NisaTsumitate => "bg-badge-nisa-tsumitate text-badge-nisa-tsumitate-text",
            Self::Nisa => "bg-badge-nisa text-badge-nisa-text",
            Self::OldNisa => "bg-badge-old-nisa text-badge-old-nisa-text",
            Self::Unknown => "bg-badge-unknown text-badge-unknown-text",
            Self::Unassigned => "account-unassigned text-text-muted",
        }
    }

    pub(crate) const fn mark_class(self) -> &'static str {
        match self {
            Self::Specific => "bg-chart-specific stroke-chart-specific",
            Self::General => "bg-chart-general stroke-chart-general",
            Self::SpecificGeneral => "bg-chart-specific-general stroke-chart-specific-general",
            Self::NisaGrowth => "bg-chart-nisa-growth stroke-chart-nisa-growth",
            Self::NisaTsumitate => "bg-chart-nisa-tsumitate stroke-chart-nisa-tsumitate",
            Self::Nisa => "bg-chart-nisa stroke-chart-nisa",
            Self::OldNisa => "bg-chart-old-nisa stroke-chart-old-nisa",
            Self::Unknown | Self::Unassigned => "bg-chart-unknown stroke-chart-unknown",
        }
    }
}

#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub fn AccountBadge(#[prop(into)] label: String) -> impl IntoView {
    let label = account_display_name(&label).to_string();
    let class = AccountKind::of(&label).badge_class();
    let title = labels::account_note(&label).to_string();
    view! { <span class=format!("badge badge-account {class}") title=title>{label}</span> }
}

#[cfg(test)]
mod tests;
