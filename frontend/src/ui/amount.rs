use crate::ui::labels;
use crate::ui::summary::SummaryTone;
use leptos::prelude::*;
use rust_decimal::Decimal;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AmountKind {
    #[default]
    Plain,
    Delta,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AmountColor {
    Neutral,
    Positive,
    Negative,
}

/// 金額・率の表示。書式は呼び出し側の format 関数で作った文字列を
/// 受け取り、この部品が書体(数字と記号だけ Inter)・tabular-nums・nowrap と
/// 正負の色をまとめる。表示文字列の符号で色を決める。負は種類を問わず赤・正は
/// Delta か tone が Neutral 以外のとき緑・0 と欠損は色なし。残高・価格などの Plain は正でも通常色のままにする。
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
    if block {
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
    }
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
    view! {
        <button type="button" class=format!("copy-amount {class}")
            data-negative=amount_negative_attr(color)
            aria-label=aria_label tabindex=row.then_some("-1")
            on:click=move |event| crate::ui::security_link::copy_with_feedback(&event, yen.normalize().to_string())>
            {display_text(&text)}
        </button>
    }.into_any()
}

#[component]
pub fn FittedAmount(
    text: String,
    #[prop(optional_no_strip)] copy: Option<(String, Decimal)>,
    #[prop(optional)] tone: SummaryTone,
    #[prop(optional)] kind: AmountKind,
) -> impl IntoView {
    let chars = text.chars().count();
    let (label, yen) = copy.unzip();
    view! {
        <span class="fitted-amount" style:--chars=chars.to_string()>
            <CopyAmount label=label.unwrap_or_default() yen text tone kind />
        </span>
    }
}

fn amount_color(kind: AmountKind, tone: SummaryTone, text: &str) -> AmountColor {
    let text = text
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')')
        .trim();
    let text = text
        .strip_suffix(labels::TAX_REFUND)
        .unwrap_or(text)
        .trim_end();
    let mut numeric = text.replace(['¥', ','], "");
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
    let Ok(value) = numeric.parse::<f64>() else {
        return AmountColor::Neutral;
    };
    // マイナス表示は種類・tone を問わず赤にする。プラス表示は
    // 損益・出入りの Delta(または tone が Neutral 以外)のときだけ緑にし、残高・価格などの
    // Plain は通常色のままにする。0・欠損は常に色なし
    if value < 0.0 {
        AmountColor::Negative
    } else if value > 0.0 && (kind == AmountKind::Delta || tone != SummaryTone::Neutral) {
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
