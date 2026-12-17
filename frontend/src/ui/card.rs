use leptos::prelude::*;

/// カード状の面。variant が見た目(枠・角丸・影・背景)を決め、
/// 余白や並びなどのレイアウトは class で追加する。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardVariant {
    /// フォーム・一覧の外枠
    Panel,
    /// 明細カード(スマホの行カード)
    Item,
    /// グループの外枠(月ごとの明細)
    Group,
    /// グループのラベル行(開閉なし)
    GroupLabel,
    /// Googleログイン案内
    Login,
}

impl CardVariant {
    fn class(self) -> String {
        let class = match self {
            Self::Panel => "panel-card",
            Self::Item => "rounded-lg border border-border-strong bg-surface",
            Self::Group => "overflow-hidden rounded-lg border border-border-subtle",
            Self::GroupLabel => "flex min-h-11 items-center rounded-lg bg-surface-raised px-3 py-2",
            Self::Login => "login-card",
        };
        class.to_string()
    }
}

/// KPI の値の色分け(マイナスだけ赤文字)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatTone {
    /// 中立
    Neutral,
    /// マイナス
    Loss,
}

#[component]
pub fn Card(
    variant: CardVariant,
    #[prop(into, optional)] class: Signal<String>,
    #[prop(optional)] href: Option<String>,
    #[prop(optional)] testid: Option<&'static str>,
    children: Children,
) -> impl IntoView {
    let classes = move || {
        let extra = class.get();
        if extra.is_empty() {
            variant.class()
        } else {
            format!("{} {extra}", variant.class())
        }
    };
    if let Some(href) = href {
        return view! {
            <a href=href class=classes data-testid=testid>
                {children()}
            </a>
        }
        .into_any();
    }
    view! {
        <div class=classes data-testid=testid>
            {children()}
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests;
