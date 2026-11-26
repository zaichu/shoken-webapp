use crate::ui::labels;
use leptos::prelude::*;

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
/// Delta のとき緑・0 と欠損は色なし。残高・価格などの Plain は正でも通常色のままにする。
/// 画面に出る `-` は符号の位置のものだけ `−`(U+2212)にする。データ側の文字は変えない。
/// block=true のときこの部品が p を出すので、呼び出し側で p で包まない。
/// block=false(既定)はインラインの span を出し、周囲の要素(dd/td 等)はそのまま残す。
#[component]
pub fn Amount(
    #[prop(into)] text: Signal<String>,
    #[prop(into, optional)] negative: Signal<bool>,
    #[prop(into, optional)] positive: Signal<bool>,
    #[prop(optional)] kind: AmountKind,
    /// 値を段落(p)で出す。既定はインラインの span
    #[prop(optional)]
    block: bool,
    #[prop(into, optional)] class: Signal<String>,
) -> impl IntoView {
    let sign_text = text;
    let color = move || amount_color(kind, negative.get(), positive.get(), &sign_text.get());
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

fn amount_color(kind: AmountKind, negative: bool, positive: bool, text: &str) -> AmountColor {
    let text = text
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')')
        .trim();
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
    // マイナス表示は種類・明示の符号を問わず赤にする。プラス表示は
    // 損益・出入りの Delta(または明示の正)のときだけ緑にし、残高・価格などの
    // Plain は通常色のままにする。0・欠損は常に色なし
    if value < 0.0 {
        AmountColor::Negative
    } else if value > 0.0 && (kind == AmountKind::Delta || negative || positive) {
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
        AmountColor::Neutral => base,
        AmountColor::Positive => {
            base.push_str(" text-positive");
            base
        }
        AmountColor::Negative => base,
    }
}

const fn amount_negative_attr(color: AmountColor) -> Option<&'static str> {
    match color {
        AmountColor::Negative => Some("true"),
        AmountColor::Neutral | AmountColor::Positive => None,
    }
}

/// 評価損益の金額と率の組。金額と率を別の枠で右そろえにし、
/// 率の枠は `rate_width` (一覧で一番長い率の幅)を切り上げた共通幅にする。
/// 表では率を小さく・金額を太字にし、一覧の補助行ではそのままの大きさで出す。
#[component]
pub fn PnlPair(
    #[prop(into)] amount: String,
    #[prop(optional)] amount_negative: bool,
    #[prop(optional)] amount_positive: bool,
    #[prop(optional, into)] rate: String,
    #[prop(optional)] rate_negative: bool,
    #[prop(optional)] rate_positive: bool,
    /// 表の評価損益列のように金額を太字にする
    #[prop(optional)]
    bold: bool,
    /// 表・タイルのように率を小さく出す。一覧の補助行は付けない
    #[prop(optional)]
    small_rate: bool,
    /// 一覧で一番長い率の表示幅(ch)。枠を全行で共通化するために使う
    #[prop(optional)]
    rate_width: f64,
) -> impl IntoView {
    let amount_class = if bold { "font-bold" } else { "" };
    let slot = rate_slot_class(rate_width);
    let rate_class = if small_rate {
        format!("{slot} text-cell")
    } else {
        slot.to_string()
    };
    view! {
        <span class="pnl-pair">
            <Amount
                kind=AmountKind::Delta
                text=amount
                negative=amount_negative
                positive=amount_positive
                class=amount_class.to_string()
            />
            <Amount
                kind=AmountKind::Delta
                text=rate
                negative=rate_negative
                positive=rate_positive
                class=rate_class.to_string()
            />
        </span>
    }
}

/// 率の枠の幅の段(ch)。一覧の最長幅を切り上げ、全行で共有する。16ch で止める。
const fn rate_slot_bucket(width_ch: f64) -> u8 {
    if width_ch <= 7.0 {
        7
    } else if width_ch <= 8.0 {
        8
    } else if width_ch <= 9.0 {
        9
    } else if width_ch <= 10.0 {
        10
    } else if width_ch <= 11.0 {
        11
    } else if width_ch <= 12.0 {
        12
    } else if width_ch <= 13.0 {
        13
    } else if width_ch <= 14.0 {
        14
    } else if width_ch <= 15.0 {
        15
    } else {
        16
    }
}

/// 率の枠の幅クラス。一覧で一番長い率の幅を切り上げて全行で共有する。
/// 16ch を超える率は枠が伸びる(欠けは出ない)。単体では 7ch のまま。
const fn rate_slot_class(width_ch: f64) -> &'static str {
    match rate_slot_bucket(width_ch) {
        8 => "pnl-rate-8ch",
        9 => "pnl-rate-9ch",
        10 => "pnl-rate-10ch",
        11 => "pnl-rate-11ch",
        12 => "pnl-rate-12ch",
        13 => "pnl-rate-13ch",
        14 => "pnl-rate-14ch",
        15 => "pnl-rate-15ch",
        16 => "pnl-rate-16ch",
        _ => "pnl-rate",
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
