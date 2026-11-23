use leptos::ev;
use leptos::prelude::*;

/// features/ では <button> を直書きしない。種類は enum の props で受け、
/// 誤った組み合わせを型で防ぐ。見た目の変更は各 variant のクラスで行う。
/// 操作ボタンは主(Primary=紺塗り)・通常(Secondary=白地に線)・危険(DangerSolid=白地に赤の線と赤文字)の3種。
/// いずれも高さ 44px 以上(min-h-11)を保つ。無効は disabled prop で表す(薄い・押せない)。
///
/// variant は「見た目」(大きさ付きの色・枠) と「用途」(既存 CSS クラスを
/// そのまま使うもの) の2群に分かれる。`classes` は見た目群を `tone_classes`、
/// 用途群を `purpose_class` に振り分け、どちらも同じ文字列を返す。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    /// 紺塗りの主ボタン
    Primary(ButtonSize),
    /// 枠線の通常ボタン
    Secondary(ButtonSize),
    SecondaryNoWrap(ButtonSize),
    SecondaryDanger(ButtonSize),
    /// ヘッダー上の操作ボタン(PC・スマホの上部帯)
    Header(ButtonSize),
    /// 白地に赤の線と赤文字の危険ボタン(確認モーダル)
    DangerSolid(ButtonSize),
    /// 文字だけの静かな操作(絞り込みの解除など)
    Ghost,
    /// 読み込みエラーの再読み込み。失敗行の右に出す青い文字ボタン
    Retry,
    /// メニュー項目(role="menuitem" と一緒に使う)
    MenuItem,
    /// 銘柄名のコピー(文字そのものがボタン)
    CopyName,
    /// 資産管理テーブルの並び替え列見出し
    AssetSortColumn,
    /// 検索条件の適用中チップ(「口座: 特定 ✕」)
    ConditionChip,
    /// 「条件を足す」ボタン(＋口座 など)
    AddCondition,
    /// 条件小窓の選択肢(aria-pressed で選択中を示す)
    ConditionOption,
    /// 年・月の選択肢。aria-pressed で選択中を示す
    YearOption,
    /// 検索条件の一括解除(「条件をクリア」)
    SearchClear,
    /// 少数択一・期間切替の選択肢。aria-pressed で選択中を示す。
    /// 取引明細の期間切替もこの見た目を使う
    Segmented,
    /// 種別切り替えのタブ(資産管理・取引明細・構成比で同じ作り)。role="tab" と一緒に使う
    PageTab,
    /// メニュー内の危険な項目(削除)。role="menuitem" と一緒に使う
    MenuItemDanger,
    /// 取引明細・ホームの配当入金の行全体ボタン(2行の ListRow を包む)
    RowButton,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSize {
    /// 行内の小さな操作(検索条件の解除など)
    Xs,
    /// 小さめの操作
    Sm,
    /// 標準
    Md,
}

const BASE: &str = "inline-flex min-h-11 items-center justify-center rounded-md font-bold transition-[background-color,border-color,color,box-shadow,transform] focus:outline-none focus:ring-2 focus:ring-accent-bright/50 focus:ring-offset-2 disabled:cursor-not-allowed disabled:opacity-60";

fn sized(variant: &'static str, size: ButtonSize) -> String {
    format!("{BASE} {variant} {}", size.class())
}

impl ButtonVariant {
    fn classes(self) -> String {
        if let Some(class) = self.purpose_class() {
            return class.to_string();
        }
        self.tone_classes()
    }

    /// 見た目群(大きさ付きの色・枠)のクラス組み立て
    fn tone_classes(self) -> String {
        match self {
            Self::Primary(size) => sized(
                "border border-brand bg-brand text-text-inverse shadow-edge-lit hover:bg-brand-deep active:bg-brand-deep",
                size,
            ),
            Self::Header(size) => sized(
                "border border-design-header-border bg-design-header text-design-header-text hover:bg-surface-sunken",
                size,
            ),
            Self::Secondary(size) => sized(
                "border border-border-strong bg-surface text-text hover:border-border-bold hover:bg-surface-sunken",
                size,
            ),
            Self::SecondaryNoWrap(size) => {
                format!("{} whitespace-nowrap", Self::Secondary(size).classes())
            }
            Self::SecondaryDanger(size) => format!(
                "{} shrink-0 whitespace-nowrap text-negative border-negative-border hover:bg-negative/10",
                Self::Secondary(size).classes()
            ),
            Self::DangerSolid(size) => sized(
                // 危険は白地に赤の線と赤文字(見本の削除ボタン)。塗りは使わない
                "border border-negative bg-surface text-negative-vivid hover:bg-negative-soft",
                size,
            ),
            Self::Ghost
            | Self::Retry
            | Self::MenuItem
            | Self::CopyName
            | Self::AssetSortColumn
            | Self::ConditionChip
            | Self::AddCondition
            | Self::ConditionOption
            | Self::YearOption
            | Self::SearchClear
            | Self::Segmented
            | Self::PageTab
            | Self::MenuItemDanger
            | Self::RowButton => unreachable!("用途群は purpose_class で返す"),
        }
    }

    /// 用途群(既存 CSS クラスをそのまま使うもの)のクラス名。
    /// 見た目群は None を返し、tone_classes が組み立てる
    const fn purpose_class(self) -> Option<&'static str> {
        match self {
            Self::Ghost => Some("text-body text-text-deep hover:underline"),
            Self::Retry => Some(
                "inline-flex min-h-11 shrink-0 items-center justify-center px-3 text-body font-bold text-accent-text hover:underline focus:outline-none focus-visible:ring-2 focus-visible:ring-accent-bright/50 focus-visible:ring-offset-2",
            ),
            Self::MenuItem => {
                Some("w-full px-3 py-2 text-left text-body font-bold hover:bg-surface-raised")
            }
            Self::CopyName => Some("copyable-name"),
            Self::AssetSortColumn => Some("asset-th-sort hit-area-44-y"),
            Self::ConditionChip => Some("active-condition-chip"),
            Self::AddCondition => Some("add-condition-button"),
            Self::ConditionOption => Some("condition-option"),
            Self::YearOption => Some("year-option"),
            Self::SearchClear => Some("receipts-search-clear hit-area-44-y"),
            Self::Segmented => Some("segment-option"),
            Self::PageTab => Some("page-tab"),
            Self::MenuItemDanger => Some(
                "w-full px-3 py-2 text-left text-body font-bold text-negative hover:bg-negative/10 disabled:opacity-50 disabled:hover:bg-transparent",
            ),
            Self::RowButton => {
                Some("list-row-action border-0 bg-transparent cursor-pointer text-left")
            }
            Self::Primary(_)
            | Self::Header(_)
            | Self::Secondary(_)
            | Self::SecondaryNoWrap(_)
            | Self::SecondaryDanger(_)
            | Self::DangerSolid(_) => None,
        }
    }
}

impl ButtonSize {
    const fn class(self) -> &'static str {
        match self {
            Self::Xs => "px-2 py-1 text-cell",
            Self::Sm => "px-3 py-1.5 text-body",
            Self::Md => "px-4 py-2 text-body",
        }
    }
}

fn button_classes(variant: ButtonVariant, extra: &str) -> String {
    let mut classes = variant.classes();
    if !extra.is_empty() {
        classes.push(' ');
        classes.push_str(extra);
    }
    classes
}

#[component]
pub fn Button(
    variant: ButtonVariant,
    #[prop(into, optional)] class: Signal<String>,
    #[prop(into, optional)] aria_label: Option<Signal<String>>,
    #[prop(into, optional)] disabled: Option<Signal<bool>>,
    #[prop(into, optional)] aria_disabled: Option<Signal<bool>>,
    #[prop(optional)] submit: bool,
    #[prop(optional)] testid: Option<&'static str>,
    #[prop(into, optional)] aria_hidden: Option<Signal<bool>>,
    #[prop(into, optional)] tabindex: Option<Signal<&'static str>>,
    #[prop(into, optional)] aria_expanded: Option<Signal<bool>>,
    #[prop(into, optional)] aria_pressed: Option<Signal<String>>,
    /// 開閉対象の要素 id(絞り込み欄の開閉ボタンなど)
    #[prop(optional)]
    aria_controls: Option<&'static str>,
    /// ポップアップの種別(行の詳細シートなど dialog を開くボタン)
    #[prop(optional)]
    aria_haspopup: Option<&'static str>,
    #[prop(optional)] node_ref: NodeRef<leptos::html::Button>,
    on_click: impl Fn(ev::MouseEvent) + 'static,
    children: Children,
) -> impl IntoView {
    let classes = move || button_classes(variant, &class.get());
    view! {
        <button
            type=if submit { "submit" } else { "button" }
            class=classes
            disabled=move || disabled.is_some_and(|disabled| disabled.get())
            aria-label=move || aria_label.map(|label| label.get())
            aria-hidden=aria_hidden.map(|hidden| move || hidden.get().to_string())
            aria-disabled=aria_disabled.map(|value| move || value.get().to_string())
            aria-expanded=aria_expanded.map(|expanded| move || expanded.get().to_string())
            aria-pressed=aria_pressed.map(|pressed| move || pressed.get())
            aria-controls=aria_controls
            aria-haspopup=aria_haspopup
            tabindex=tabindex.map(|index| move || index.get())
            data-testid=testid
            node_ref=node_ref
            on:click=on_click
        >
            {children()}
        </button>
    }
}

/// 種別切り替えのタブ。`role="tab"` の意味付けと矢印キー移動を持ち、見た目は `PageTab` を使う
#[component]
pub fn TabButton(
    #[prop(into)] id: String,
    #[prop(into, optional)] controls: Option<String>,
    selected: impl Fn() -> bool + Copy + Send + Sync + 'static,
    #[prop(into, optional)] testid: Option<String>,
    on_click: impl Fn(ev::MouseEvent) + 'static,
    on_keydown: impl Fn(ev::KeyboardEvent) + 'static,
    children: Children,
) -> impl IntoView {
    let selected_tabindex = move || {
        if selected() { "0" } else { "-1" }
    };
    view! {
        <button
            type="button"
            role="tab"
            id=id
            aria-controls=controls
            aria-selected=move || selected().to_string()
            tabindex=selected_tabindex
            class=ButtonVariant::PageTab.classes()
            data-testid=testid
            on:click=on_click
            on:keydown=on_keydown
        >
            {children()}
        </button>
    }
}

/// 遷移だがボタンの見た目が必要なリンク(404 の「ホームに戻る」など)
#[component]
pub fn LinkButton(
    variant: ButtonVariant,
    #[prop(into, optional)] class: Signal<String>,
    #[prop(into)] href: String,
    /// 遷移前に実行する処理(下書きの適用など)。SPA 遷移の横取りより先に走る
    #[prop(optional)]
    on_click: Option<Callback<()>>,
    #[prop(into, optional)] aria_label: Option<Signal<String>>,
    #[prop(optional)] testid: Option<&'static str>,
    children: Children,
) -> impl IntoView {
    let classes = move || button_classes(variant, &class.get());
    view! {
        <a
            href=href
            class=classes
            aria-label=move || aria_label.as_ref().map(|label| label.get())
            data-testid=testid
            on:click=move |_| {
                if let Some(on_click) = on_click {
                    on_click.run(());
                }
            }
        >
            {children()}
        </a>
    }
}

/// ON/OFF の切替スイッチ。`role="switch"` と `aria-checked` で状態を伝える
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub fn Switch(
    #[prop(into)] checked: Signal<bool>,
    #[prop(into)] label: String,
    #[prop(optional)] testid: Option<&'static str>,
    #[prop(into, optional)] disabled: Signal<bool>,
    on_toggle: impl Fn(bool) + 'static,
) -> impl IntoView {
    view! {
        <button
            type="button"
            role="switch"
            aria-checked=move || checked.get().to_string()
            aria-label=label.clone()
            data-testid=testid
            disabled=move || disabled.get()
            class=move || {
                let on = checked.get();
                format!(
                    "relative inline-flex min-h-11 min-w-16 items-center rounded-full border px-1 transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent disabled:cursor-not-allowed disabled:opacity-60 {}",
                    if on {
                        "border-brand bg-brand"
                    } else {
                        "border-border-strong bg-surface-sunken"
                    },
                )
            }
            on:click=move |_| {
                if !disabled.get_untracked() {
                    on_toggle(!checked.get_untracked());
                }
            }
        >
            <span
                aria-hidden="true"
                class=move || {
                    format!(
                        "inline-block h-6 w-6 rounded-full shadow {}",
                        if checked.get() {
                            "translate-x-6 bg-text-inverse"
                        } else {
                            "translate-x-0 border border-border-strong bg-surface"
                        },
                    )
                }
            ></span>
        </button>
    }
}

#[cfg(test)]
mod tests;
