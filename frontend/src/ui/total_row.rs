//! 一覧の先頭に置く合計の行。PC は表の1行目、スマホは一覧の先頭の枠で出す

use crate::ui::amount::{Amount, AmountKind};
use crate::ui::labels;
use crate::ui::summary::{MetricRow, SummaryTone};
use leptos::prelude::*;

/// 見出しのセルがまたぐ列の数。隠れる列が幅で変わる表では、幅ごとのクラスと組にして並べる
pub type LabelSpans = Vec<(&'static str, usize)>;

/// 表の1行目。左端のセルに「8件の合計」を出し、続くセルは列に合わせて渡す
#[component]
pub fn TableTotalRow(
    count: usize,
    spans: LabelSpans,
    #[prop(optional)] note: &'static str,
    /// 桁が多いとき、狭い画面では行と同じ大きさの字にして表を枠に収める
    #[prop(optional)]
    long_amounts: bool,
    children: Children,
) -> impl IntoView {
    view! {
        <tr
            class="table-total-row"
            class:table-total-long=long_amounts
            data-testid="list-total"
        >
            {spans
                .into_iter()
                .map(|(class, span)| view! {
                    <td colspan=span class=format!("col-text table-total-label{class}")>
                        {labels::total_of(count)}
                        {(!note.is_empty())
                            .then(|| view! { <span class="total-note">{note}</span> })}
                    </td>
                })
                .collect_view()}
            {children()}
        </tr>
    }
}

/// スマホの一覧の先頭に置く合計
#[component]
pub fn ListTotal(
    count: usize,
    #[prop(into)] value: String,
    #[prop(optional)] tone: SummaryTone,
    #[prop(optional)] note: &'static str,
    items: Vec<MetricRow>,
) -> impl IntoView {
    view! {
        <section class="list-total" data-testid="list-total" aria-label=labels::total_of(count)>
            <div class="list-total-main">
                <span class="list-total-label">
                    {labels::total_of(count)}
                    {(!note.is_empty()).then(|| view! { <span class="total-note">{note}</span> })}
                </span>
                <span class="list-total-value">
                    <Amount kind=self::amount_kind(tone) text=value tone=tone />
                </span>
            </div>
            <dl class="list-total-items">
                {items
                    .into_iter()
                    .map(|item| view! {
                        <div>
                            <dt>{item.label}</dt>
                            <dd>
                                <Amount
                                    kind=self::amount_kind(item.tone)
                                    text=item.value
                                    tone=item.tone
                                />
                            </dd>
                        </div>
                    })
                    .collect_view()}
            </dl>
        </section>
    }
}

/// 合計のすぐ下に出す補足。1つの銘柄に絞ったときの保有情報など
#[component]
pub fn TotalDetails(items: Vec<MetricRow>) -> impl IntoView {
    view! {
        <dl class="total-details" data-testid="list-total-details">
            {items
                .into_iter()
                .map(|item| view! {
                    <div>
                        <dt>{item.label}</dt>
                        <dd>
                            <Amount
                                kind=self::amount_kind(item.tone)
                                text=item.value
                                tone=item.tone
                            />
                        </dd>
                    </div>
                })
                .collect_view()}
        </dl>
    }
}

const fn amount_kind(tone: SummaryTone) -> AmountKind {
    match tone {
        SummaryTone::Neutral => AmountKind::Plain,
        SummaryTone::Gain | SummaryTone::Loss => AmountKind::Delta,
    }
}
