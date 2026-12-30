use crate::ui::labels;
use crate::ui::summary::SummaryTone;
use leptos::prelude::*;
use rust_decimal::Decimal;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AmountKind {
    #[default]
    Plain,
    Delta,
    Refund,
}

impl AmountKind {
    pub(crate) fn delta(label: &str, text: &str) -> Self {
        if label == labels::TAX && displayed_value(text).is_some_and(|value| value > 0.0) {
            Self::Refund
        } else {
            Self::Delta
        }
    }

    pub(crate) fn display_len(self, text: &str) -> usize {
        // 金額の単位に使う全角文字は、幅の見積もりで数字2桁分とする。
        text.chars()
            .map(|c| if c.is_alphabetic() { 2 } else { 1 })
            .sum::<usize>()
            + if self == Self::Refund {
                1 + labels::TAX_REFUND.chars().count()
            } else {
                0
            }
    }

    fn with_note(self, amount: AnyView) -> AnyView {
        if self != Self::Refund {
            return amount;
        }
        view! {
            <span class="whitespace-nowrap">{amount}<span>" "{labels::TAX_REFUND}</span></span>
        }
        .into_any()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AmountColor {
    Neutral,
    Positive,
    Negative,
}

/// 正負は書式化した後の表示値で判定し、コピー用の値と切り離す。
/// 画面に出る `-` は符号の位置のものだけ `−`(U+2212)にする。データ側の文字は変えない。
/// block=true のときこの部品が p を出すので、呼び出し側で p で包まない。
/// block=false(既定)はインラインの span を出し、周囲の要素(dd/td 等)はそのまま残す。
#[component]
pub fn Amount(
    #[prop(into)] text: Signal<String>,
    #[prop(into, optional)] tone: Signal<SummaryTone>,
    #[prop(optional)] kind: AmountKind,
    /// 値を段落(p)で出す。既定はインラインの span
    #[prop(optional)]
    block: bool,
    #[prop(into, optional)] class: Signal<String>,
) -> impl IntoView {
    let sign_text = text;
    let color = move || amount_color(kind, tone.get(), &sign_text.get());
    let classes = move || amount_classes(color(), &class.get());
    let negative_attr = move || amount_negative_attr(color());
    let text = move || display_text(&text.get());
    let value = if block {
        view! {
            <p class=classes data-negative=negative_attr>
                {text}
            </p>
        }
        .into_any()
    } else {
        view! {
            <span class=classes data-negative=negative_attr>
                {text}
            </span>
        }
        .into_any()
    };
    kind.with_note(value)
}

#[component]
pub(crate) fn CopyAmount(
    label: impl AsRef<str>,
    #[prop(into)] yen: Option<Decimal>,
    text: String,
    #[prop(optional)] tone: SummaryTone,
    #[prop(optional)] kind: AmountKind,
    #[prop(optional, into)] class: String,
    #[prop(optional)] row: bool,
) -> impl IntoView {
    let Some(yen) = yen.filter(|_| text.bytes().any(|byte| byte.is_ascii_digit())) else {
        return view! { <Amount text tone kind class /> }.into_any();
    };
    let color = amount_color(kind, tone, &text);
    let class = amount_classes(color, &class);
    let aria_label = labels::copy_amount_label(label.as_ref(), yen);
    let button = view! {
        <button type="button" class=format!("copy-amount {class}")
            data-negative=amount_negative_attr(color)
            aria-label=aria_label tabindex=row.then_some("-1")
            on:click=move |event| crate::ui::security_link::copy_with_feedback(&event, yen.normalize().to_string())>
            {display_text(&text)}
        </button>
    };
    kind.with_note(button.into_any())
}

#[component]
pub fn FittedAmount(
    text: String,
    #[prop(optional_no_strip)] copy: Option<(String, Decimal)>,
    #[prop(optional)] tone: SummaryTone,
    #[prop(optional)] kind: AmountKind,
) -> impl IntoView {
    let chars = kind.display_len(&text);
    let (label, yen) = copy.unzip();
    view! {
        <span class="fitted-amount" style:--chars=chars.to_string()>
            <CopyAmount label=label.unwrap_or_default() yen text tone kind />
        </span>
    }
}

fn displayed_value(text: &str) -> Option<f64> {
    let text = text
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')')
        .trim();
    let mut numeric = text.replace(['¥', ','], "").replace('−', "-");
    for suffix in [
        labels::THOUSAND_YEN,
        labels::TEN_THOUSAND_YEN,
        labels::YEN,
        "%",
    ] {
        if let Some(value) = numeric.strip_suffix(suffix) {
            numeric = value.to_string();
            break;
        }
    }
    numeric.parse().ok()
}

pub(crate) fn is_display_zero(text: &str) -> bool {
    displayed_value(text) == Some(0.0)
}

fn amount_color(kind: AmountKind, tone: SummaryTone, text: &str) -> AmountColor {
    let Some(value) = displayed_value(text) else {
        return AmountColor::Neutral;
    };
    if value < 0.0 {
        AmountColor::Negative
    } else if value > 0.0 && (kind != AmountKind::Plain || tone != SummaryTone::Neutral) {
        AmountColor::Positive
    } else {
        AmountColor::Neutral
    }
}

fn amount_classes(color: AmountColor, extra: &str) -> String {
    let mut base = String::from("numerals tabular-nums whitespace-nowrap");
    if !extra.is_empty() {
        base.push(' ');
        base.push_str(extra);
    }
    match color {
        AmountColor::Neutral | AmountColor::Negative => base,
        AmountColor::Positive => {
            base.push_str(" text-positive");
            base
        }
    }
}

const fn amount_negative_attr(color: AmountColor) -> Option<&'static str> {
    match color {
        AmountColor::Negative => Some("true"),
        AmountColor::Neutral | AmountColor::Positive => None,
    }
}

/// 評価損益の金額と率の組。金額と率を別の枠で右そろえにし、
/// 率の枠は `rate_sizer`(一覧で一番長い率)を全行で共有して幅をそろえる。
/// 表では率を小さく・金額を太字にし、一覧の補助行ではそのままの大きさで出す。
#[component]
pub fn PnlPair(
    #[prop(into)] amount: String,
    #[prop(optional_no_strip)] yen: Option<Decimal>,
    #[prop(optional)] row: bool,
    #[prop(optional)] amount_tone: SummaryTone,
    #[prop(optional, into)] rate: String,
    #[prop(optional)] rate_tone: SummaryTone,
    /// 表の評価損益列のように金額を太字にする
    #[prop(optional)]
    bold: bool,
    /// 表・タイルのように率を小さく出す。一覧の補助行は付けない
    #[prop(optional)]
    small_rate: bool,
    /// 一覧で一番長い率の表示文字列。率の枠の幅決めに全行で共有する
    #[prop(optional, into)]
    rate_sizer: String,
) -> impl IntoView {
    let amount_class = if bold { "font-bold" } else { "" };
    let slot_class = if small_rate {
        "pnl-rate pnl-rate-shared text-cell"
    } else {
        "pnl-rate pnl-rate-shared"
    };
    view! {
        <span class="pnl-pair">
            <CopyAmount label=labels::VALUATION_PROFIT_LOSS yen row
                kind=AmountKind::Delta
                text=amount
                tone=amount_tone
                class=amount_class.to_string()
            />
            <span class=slot_class>
                <span class="pnl-sizer" aria-hidden="true">
                    <Amount kind=AmountKind::Delta text=rate_sizer />
                </span>
                <Amount
                    kind=AmountKind::Delta
                    text=rate
                    tone=rate_tone
                    class="pnl-rate-value"
                />
            </span>
        </span>
    }
}

/// 符号の `-`(U+002D)を表示用の `−`(U+2212)にする。文頭・`(` の直後・
/// 空白の直後のものだけを符号とみなし、日付などの中の `-` は残す。
fn display_text(text: &str) -> String {
    if text.contains(['+', '-', '−']) && is_display_zero(text) {
        return text.replace(['+', '-', '−'], "");
    }
    let mut out = String::with_capacity(text.len());
    let mut signable = true;
    for ch in text.chars() {
        if ch == '-' && signable {
            out.push('−');
        } else {
            out.push(ch);
        }
        signable = matches!(ch, '(' | ' ' | '　' | '\t');
    }
    out
}

#[cfg(test)]
mod tests;
