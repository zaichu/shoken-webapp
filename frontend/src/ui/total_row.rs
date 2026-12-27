//! 一覧の先頭に置く合計の行。PC は表の1行目、スマホは一覧の先頭の枠で出す

use crate::ui::amount::{Amount, AmountKind};
use crate::ui::labels;
use crate::ui::summary::{MetricRow, SummaryTone};
use leptos::prelude::*;

/// 見出しのセルがまたぐ列の数。隠れる列が幅で変わる表では、幅ごとのクラスと組にして並べる
pub type LabelSpans = Vec<(&'static str, usize)>;

/// 表の1行目。左端のセルに「8件の合計」を出し、続くセルは列に合わせて渡す
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub fn TableTotalRow(
    count: usize,
    spans: LabelSpans,
    #[prop(optional, into)] note: String,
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
                            .then(|| view! { <span class="total-note">{note.clone()}</span> })}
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
    name: &'static str,
    #[prop(into)] value: String,
    #[prop(optional)] tone: SummaryTone,
    #[prop(optional, into)] note: String,
    items: Vec<MetricRow>,
) -> impl IntoView {
    let title = labels::named_total_of(count, name);
    let label = title.clone();
    view! {
        <section class="list-total" data-testid="list-total" aria-label=label>
            <div class="list-total-main">
                <span class="list-total-label">
                    {title}
                    {(!note.is_empty()).then(|| view! { <span class="total-note">{note}</span> })}
                </span>
                <span class="list-total-value">
                    <Amount kind=self::amount_kind(tone) text=value tone=tone />
                </span>
            </div>
            {self::metric_list("list-total-items", items)}
        </section>
    }
}

/// 合計のすぐ下に出す補足。1つの銘柄に絞ったときの保有情報など
#[component]
pub fn TotalDetails(items: Vec<MetricRow>) -> impl IntoView {
    view! {
        <div data-testid="list-total-details">{self::metric_list("total-details", items)}</div>
    }
}

/// ラベルと金額の組を並べる。並べ方は `class` が決める
pub fn metric_list(class: &'static str, items: Vec<MetricRow>) -> impl IntoView {
    view! {
        <dl class=class>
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
