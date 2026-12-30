//! 一覧の先頭に置く合計。PC の表とスマホの一覧で同じものを出す

use crate::ui::amount::{Amount, AmountKind, CopyAmount};
use crate::ui::summary::{MetricRow, SummaryTone};
use leptos::prelude::*;

#[component]
pub fn ListTotal(
    items: Vec<MetricRow>,
    #[prop(optional_no_strip)] extra: Option<MetricRow>,
) -> impl IntoView {
    let chars = items
        .iter()
        .map(|item| amount_kind(item.label, &item.value, item.tone).display_len(&item.value))
        .sum::<usize>();
    view! {
        <div class="list-total" data-testid="list-total" style:--chars=chars.to_string()>
            {self::metric_list("list-total-items", items)}
            {extra.map(|item| view! {
                <dl class="list-total-extra">
                    <dt>{item.label}</dt>
                    <dd><CopyAmount label=item.label yen=item.yen text=item.value /></dd>
                </dl>
            })}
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
                        <dt>
                            {item.label}
                            {(!item.label_note.is_empty()).then(|| view! {
                                <span class="total-note">{item.label_note}</span>
                            })}
                        </dt>
                        <dd class:amount-note=matches!(item.label,
                            crate::ui::labels::GROSS_ACQUISITION_YIELD | crate::ui::labels::NET_ACQUISITION_YIELD
                        )>
                            <CopyAmount label=item.label yen=item.yen
                                kind=self::amount_kind(item.label, &item.value, item.tone)
                                text=item.value
                                tone=item.tone
                            />
                            {(!item.note.is_empty()).then(|| view! {
                                " "
                                <span class="metric-note">
                                    <Amount kind=self::amount_kind(item.label, &item.note, item.note_tone) text=item.note tone=item.note_tone />
                                </span>
                            })}
                        </dd>
                    </div>
                })
                .collect_view()}
        </dl>
    }
}

fn amount_kind(label: &str, text: &str, tone: SummaryTone) -> AmountKind {
    match tone {
        SummaryTone::Neutral => AmountKind::Plain,
        SummaryTone::Gain | SummaryTone::Loss => AmountKind::delta(label, text),
    }
}
