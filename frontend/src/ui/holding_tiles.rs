use leptos::prelude::*;

/// ラベルを上・値を下にしたタイル。銘柄画面の保有情報と投資信託の詳細で共有し、
/// 並べ方を画面ごとに作り分けない。`<dl>` の中で使う。
#[component]
pub fn HoldingTiles(children: Children) -> impl IntoView {
    view! {
        <dl class="holding-tiles">{children()}</dl>
    }
}

#[component]
pub fn HoldingTile(
    #[prop(into)] label: String,
    /// 主役の項目(評価額・評価損益)は2列分の幅で大きく出す
    #[prop(optional)]
    wide: bool,
    children: Children,
) -> impl IntoView {
    view! {
        <div class=if wide { "holding-tile holding-tile-wide" } else { "holding-tile" }>
            <dt class="holding-tile-label">{label}</dt>
            <dd class="holding-tile-value">{children()}</dd>
        </div>
    }
}

#[component]
pub fn HoldingDetails(children: Children) -> impl IntoView {
    view! {
        <dl class="holding-details">{children()}</dl>
    }
}

#[component]
pub fn HoldingDetailItem(
    #[prop(into)] label: String,
    /// 2列(スマホ)で末尾が1つ残るとき全幅で出す
    #[prop(optional)]
    wide: bool,
    /// 4列(PC)でも全幅で出す(2列と別に要るときだけ wide と合わせて付ける)
    #[prop(optional)]
    wide_lg: bool,
    /// 算出条件などの補足(ホバー・読み上げの説明用。空なら出さない)
    #[prop(into, optional)]
    title: Option<String>,
    /// ラベルの2行目。資産管理の列見出しと同じく、語の途中で割らないよう
    /// 改行位置を決めるときに使う(例: 年間予想配当 + (税引前))
    #[prop(into, optional)]
    label_sub: Option<String>,
    children: Children,
) -> impl IntoView {
    let class = if wide_lg {
        "holding-detail-item holding-detail-item-wide"
    } else if wide {
        "holding-detail-item holding-detail-item-wide-sm"
    } else {
        "holding-detail-item"
    };
    view! {
        <div class=class title=title>
            <dt class="holding-detail-label">
                {label}
                {label_sub.map(|sub| view! {
                    <br />
                    {sub}
                })}
            </dt>
            <dd class="holding-detail-value">{children()}</dd>
        </div>
    }
}
