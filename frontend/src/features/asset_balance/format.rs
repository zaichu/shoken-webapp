use crate::ui::format;
use crate::ui::labels;
use crate::ui::summary;
use crate::ui::summary::SummaryTone;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};

#[cfg(test)]
mod tests;

pub(crate) fn dec_to_f64(value: &Decimal) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

/// 評価額・損益の正負。円に丸めた表示値で決める(集計帯と同じ決め)
pub(crate) fn valuation_tone(amount: Option<Decimal>) -> SummaryTone {
    amount.map_or(SummaryTone::Neutral, summary::band_tone)
}

/// 率の正負。率は小数(0.3 や -0.4)が普通なので、円単位に丸める
/// valuation_tone では 0 になる。丸めずに直接比べ、欠測・非数値は中立にする。
pub(crate) fn rate_tone(rate: Option<f64>) -> SummaryTone {
    rate.map_or(SummaryTone::Neutral, SummaryTone::of_value)
}

/// 日付群の代表(最も多い日付。同数なら新しい方)。日付の無いものは比較に含めない。
/// 見出しはこの日付を出し、表の行は違うときだけ日付を足すので、両者で同じ値を使う
pub(crate) fn price_date_representative<'a>(
    dates: impl Iterator<Item = &'a str>,
) -> Option<&'a str> {
    let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for date in dates.filter(|date| !date.is_empty()) {
        *counts.entry(date).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by(|(date_a, count_a), (date_b, count_b)| {
            count_a.cmp(count_b).then_with(|| date_a.cmp(date_b))
        })
        .map(|(date, _)| date)
}

/// 行の基準日が代表と違うか。日付の無い行は false
pub(crate) fn price_date_is_outlier(date: Option<&str>, representative: Option<&str>) -> bool {
    date.filter(|date| !date.is_empty())
        .is_some_and(|date| Some(date) != representative)
}

/// 各行の基準日が代表と違うかをまとめて返す。`representative` は
/// `price_date_representative` を未絞り込みの行に掛けた値を渡す
/// (見出しは絞り込み前の代表を出すので、行側もそれと同じ基準で比較する)
pub(crate) fn price_date_outliers(
    dates: &[Option<String>],
    representative: Option<&str>,
) -> Vec<bool> {
    dates
        .iter()
        .map(|date| price_date_is_outlier(date.as_deref(), representative))
        .collect()
}

fn format_valuation_with(amount: Option<Decimal>, format_yen: fn(Decimal) -> String) -> String {
    amount.map_or_else(
        || labels::MISSING.to_string(),
        |value| {
            format_yen(
                value
                    .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
                    .normalize(),
            )
        },
    )
}

pub(crate) fn format_valuation_amount(amount: Option<Decimal>) -> String {
    format_valuation_with(amount, crate::settings::format_amount)
}

/// 明細の行用。表示単位を適用せず1円単位で出す
pub(crate) fn format_row_valuation_amount(amount: Option<Decimal>) -> String {
    format_valuation_with(amount, shared::format::format_currency)
}

pub(crate) fn format_valuation_rate(rate: Option<f64>, decimals: u32) -> String {
    match rate {
        Some(value) if value.is_nan() => labels::MISSING.to_string(),
        Some(value) => format::format_fixed_percent(value, decimals),
        None => labels::MISSING.to_string(),
    }
}

fn format_signed_with(amount: Option<Decimal>, format: fn(Option<Decimal>) -> String) -> String {
    let text = format(amount);
    if valuation_tone(amount) == SummaryTone::Gain {
        format!("+{text}")
    } else {
        text
    }
}

/// 損益用の金額。プラスにも「+」を付け、色だけに頼らず符号で正負を示す。
pub(crate) fn format_signed_valuation_amount(amount: Option<Decimal>) -> String {
    format_signed_with(amount, format_valuation_amount)
}

/// 損益用の金額(明細の行用)。プラスにも「+」を付け、色だけに頼らず符号で正負を示す。
pub(crate) fn format_signed_row_valuation_amount(amount: Option<Decimal>) -> String {
    format_signed_with(amount, format_row_valuation_amount)
}

/// 損益用の率。プラスにも「+」を付け、色だけに頼らず符号で正負を示す。
pub(crate) fn format_signed_valuation_rate(rate: Option<f64>, decimals: u32) -> String {
    match rate {
        Some(value) if value > 0.0 => format!("+{}", format_valuation_rate(rate, decimals)),
        _ => format_valuation_rate(rate, decimals),
    }
}

/// 一覧の率の中で一番幅の広い表示文字列。一覧の率の枠をそろえるために全行で共有する。
pub(crate) fn longest_valuation_rate_text(rates: impl Iterator<Item = Option<f64>>) -> String {
    rates
        .map(|rate| format_signed_valuation_rate(rate, 1))
        .max_by(|a, b| rate_text_width_ch(a).total_cmp(&rate_text_width_ch(b)))
        .unwrap_or_default()
}

/// 率の文字列の表示幅(ch単位の目安)。数字・符号は等幅、"." は狭く "%" は広い。
fn rate_text_width_ch(text: &str) -> f64 {
    text.chars()
        .map(|ch| match ch {
            '.' | ',' => 0.42,
            '%' => 1.52,
            _ => 1.0,
        })
        .sum()
}

/// 率の表示幅(ch単位の目安)。数字・符号は等幅、"." は狭く "%" は広い。
#[cfg(test)]
pub(crate) fn valuation_rate_width_ch(rate: Option<f64>) -> f64 {
    rate_text_width_ch(&format_signed_valuation_rate(rate, 1))
}
