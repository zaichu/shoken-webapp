//! 一覧の先頭に置く合計。PC の表とスマホの一覧で同じものを出す

use crate::ui::amount::{Amount, AmountKind, CopyAmount};
use crate::ui::summary::{MetricRow, SummaryTone};
use leptos::prelude::*;

/// 主役の金額と内訳を同じ大きさで横に並べる
#[component]
pub fn ListTotal(
    name: &'static str,
    #[prop(into)] value: String,
    yen: Option<rust_decimal::Decimal>,
    #[prop(optional)] tone: SummaryTone,
    #[prop(optional, into)] note: String,
    items: Vec<MetricRow>,
    #[prop(optional_no_strip)] extra: Option<MetricRow>,
) -> impl IntoView {
    let chars = items
        .iter()
        .map(|item| &item.value)
        .chain([&value])
        .map(|text| text.chars().count())
        .sum::<usize>();
    view! {
        <section class="list-total" data-testid="list-total" aria-label=name style:--chars=chars.to_string()>
            <div class="list-total-row">
                <div class="list-total-main">
                    <span class="list-total-label">
                        {name}
                        {(!note.is_empty()).then(|| view! { <span class="total-note">{note}</span> })}
                    </span>
                    <span class="list-total-value">
                        <CopyAmount label=name yen kind=self::amount_kind(tone) text=value tone=tone />
                    </span>
                </div>
                {self::metric_list("list-total-items", items)}
            </div>
            {extra.map(|item| view! {
                <div class="list-total-extra">
                    <span class="list-total-label">{item.label}</span>
                    <span class="list-total-value"><CopyAmount label=item.label yen=item.yen text=item.value /></span>
                </div>
            })}
        </section>
    }
}

#[component]
pub fn OrderedTotal(items: [MetricRow; 3]) -> impl IntoView {
    let chars = items
        .iter()
        .map(|item| item.value.chars().count())
        .sum::<usize>();
    view! {
        <div class="list-total" data-testid="list-total" style:--chars=chars.to_string()>
            <div class="list-total-row">
                <dl class="list-total-items">
                    {items.into_iter().enumerate().map(|(index, MetricRow {label,value, tone, yen, ..})| view! {
                        <div>
                            <dt>{label}</dt>
                            <dd class:list-total-value=index == 2><CopyAmount label yen kind=self::amount_kind(tone) text=value tone /></dd>
                        </div>
                    }).collect_view()}
                </dl>
            </div>
        </div>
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
                            <CopyAmount label=item.label yen=item.yen
                                kind=self::amount_kind(item.tone)
                                text=item.value
                                tone=item.tone
                            />
                            {(!item.note.is_empty()).then(|| view! {
                                " "
                                <span class="metric-note">
                                    <Amount kind=self::amount_kind(item.note_tone) text=item.note tone=item.note_tone />
                                </span>
                            })}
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
