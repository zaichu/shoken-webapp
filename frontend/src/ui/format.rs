//! 画面に出す金額・率・日付の書式。書式は1か所に集める。
//! 金額(円マーク・桁区切り・符号)、小数桁、率、日付の関数をここに置き、
//! 画面ごとの独自の書式関数はここへ寄せる( docs/ui-design.md の「用語と書式」)
//!
//! 率の小数桁の決まり(全画面共通):
//! - 利回り(取得額利回り・配当利回り)は小数2桁(`format_percentage_value`)
//! - 損益率(評価損益の率)は小数1桁+符号(`format_fixed_percent(_, 1)` に符号付き整形)
//! - 達成率(ホーム配当進捗)は整数%・符号なし(`format_integer_percent`)
//!
//! 欠測とゼロの使い分け: 対象外・取得不能・未取得は `labels::MISSING`(—)、
//! 金額ゼロ・率ゼロは `¥0` / `0.00%` などを出す(ゼロを — にしない)。
//! 1株・1口あたりの金額は列ごとに `price_decimals` で桁をそろえ、
//! `format_price` で出す(整数のみの列は0桁、最大2桁)。

use crate::ui::labels;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use shared::format::{
    format_currency as format_currency_decimal, format_currency_with_options,
    format_percentage_value as format_percentage_value_decimal, group_integer_digits,
};

/// 1株・1口あたりの金額(取得単価・現在値・基準価額・1株配当)の小数桁の上限
const UNIT_PRICE_DECIMALS_MAX: u32 = 2;

/// `Intl.NumberFormat`(maximumFractionDigits) 相当の丸め。
/// f64 の最短10進表記を10進の値として半分は遠ざけて丸める
/// (`1.005` → `1.01`、`2.675` → `2.68`)。
/// 非有限値はそのまま返し、巨大値は丸めずに返し、微小値は符号付きゼロにする。
pub fn intl_fixed(value: f64, decimals: u32) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let negative = value.is_sign_negative();
    let fallback = || {
        if value.abs() < 1.0 {
            if negative { -0.0 } else { 0.0 }
        } else {
            value
        }
    };
    let Ok(decimal) = Decimal::from_str_exact(&value.abs().to_string()) else {
        return fallback();
    };
    let Some(result) = decimal
        .round_dp_with_strategy(decimals, RoundingStrategy::MidpointAwayFromZero)
        .to_f64()
    else {
        return fallback();
    };
    if negative { -result } else { result }
}

fn group_thousands(digits: &str) -> String {
    group_integer_digits(digits)
}

// 符号は呼び出し側が丸め前の値で `value < 0` と判定する（`-0.0` は負としない）。
// この関数は絶対値の桁区切りだけを返す。
pub fn format_abs_number(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    let text = value.abs().to_string();
    let (integer, fraction) = match text.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (text.as_str(), None),
    };
    let grouped = group_thousands(integer);
    Some(match fraction {
        Some(fraction) => format!("{grouped}.{fraction}"),
        None => grouped,
    })
}

/// 数量などの数値(小数2桁・桁区切り)
pub fn format_number_value(value: f64) -> String {
    match format_abs_number(intl_fixed(value, 2)) {
        None => labels::MISSING.to_string(),
        Some(body) if value < 0.0 => format!("-{body}"),
        Some(body) => body,
    }
}

/// 金額などの f64 を Decimal に載せる。掛け算や合計で付いた誤差は小数第6位で丸めて落とす。載らない値は None
pub fn f64_to_decimal(value: f64) -> Option<Decimal> {
    self::exact_decimal(value).map(|value| value.round_dp(6).normalize())
}

fn exact_decimal(value: f64) -> Option<Decimal> {
    Decimal::from_str_exact(&value.to_string()).ok()
}

// Decimal に収まらない合計でも、f64 のまま同じ書式で出す
fn format_currency_beyond_decimal(value: f64) -> String {
    match format_abs_number(intl_fixed(value, 0)) {
        Some(body) if value < 0.0 => format!("-¥{body}"),
        Some(body) => format!("¥{body}"),
        None => labels::MISSING.to_string(),
    }
}

/// 金額(円マーク・桁区切り・符号)
/// f64 用の入口。丸め・桁区切りの核は `shared::format` に一本化し、
/// ここでは f64→Decimal 変換と範囲外フォールバックだけを受け持つ
pub fn format_currency(value: f64) -> String {
    f64_to_decimal(value).map_or_else(
        || format_currency_beyond_decimal(value),
        format_currency_decimal,
    )
}

/// 列の中の値の小数桁(最大2桁)。同じ列の中の桁をそろえるための値で、
/// 整数円の値しかない列は0桁になる(不要な .00 を付けない)
pub fn price_decimals(values: impl Iterator<Item = Decimal>) -> u32 {
    values
        .filter_map(|value| decimal_places(&format_currency_decimal(value)))
        .max()
        .unwrap_or(0)
        .min(UNIT_PRICE_DECIMALS_MAX)
}

pub fn format_optional_price(value: Option<Decimal>, decimals: u32) -> String {
    value.map_or_else(
        || labels::MISSING.to_string(),
        |price| format_price(price, decimals),
    )
}

pub fn format_current_price(value: Decimal) -> String {
    shared::price::available(value).map_or_else(
        || labels::MISSING.to_string(),
        shared::format::format_currency,
    )
}

/// f64 で届く1株配当の列の小数桁
pub fn unit_price_decimals(values: impl Iterator<Item = f64>) -> u32 {
    price_decimals(values.filter_map(f64_to_decimal))
}

fn decimal_places(text: &str) -> Option<u32> {
    let (_, fraction) = text.split_once('.')?;
    u32::try_from(fraction.len()).ok()
}

/// 1株・1口あたりの金額(取得単価・現在値・基準価額)。
/// 小数点以下は列ごとに決めた桁数(decimals)で固定する
pub fn format_price(value: Decimal, decimals: u32) -> String {
    format_currency_with_options(value, "¥", decimals, decimals)
}

/// f64 で届く1株配当。書式は `format_price` と同じ
pub fn format_unit_price(value: f64, decimals: u32) -> String {
    f64_to_decimal(value).map_or_else(
        || format_unit_price_beyond_decimal(value, decimals),
        |value| format_price(value, decimals),
    )
}

// Decimal に収まらない値でも小数桁をそろえて出す
fn format_unit_price_beyond_decimal(value: f64, decimals: u32) -> String {
    let rounded = intl_fixed(value, decimals);
    let Some(body) = format_abs_number(rounded) else {
        return labels::MISSING.to_string();
    };
    let (integer, fraction) = body
        .split_once('.')
        .map_or((body.as_str(), ""), |(i, f)| (i, f));
    let fraction = format!("{fraction:0<width$}", width = decimals as usize);
    if value < 0.0 {
        format!("-¥{integer}.{fraction}")
    } else {
        format!("¥{integer}.{fraction}")
    }
}

/// 率(%)
pub fn format_fixed_percent(value: f64, decimals: u32) -> String {
    if !value.is_finite() {
        return labels::MISSING.to_string();
    }
    // 表示の桁へは1度だけ丸める。先に6桁へ丸めると端数が繰り上がる
    self::exact_decimal(value).map_or_else(
        || {
            format!(
                "{:.prec$}%",
                intl_fixed(value, decimals),
                prec = decimals as usize
            )
        },
        |value| format_percentage_value_decimal(value, decimals),
    )
}

/// 率(小数2桁)
pub fn format_percentage_value(value: f64) -> String {
    format_fixed_percent(value, 2)
}

/// 基準日("YYYY-MM-DD")を "M/D" にする。想定外の形式はそのまま返す
pub fn format_price_date(as_of: &str) -> String {
    shared::format::format_price_date(as_of)
}

/// 日付("YYYY-MM-DD")を "YYYY/MM/DD" にする。日付として読めない値は「—」
pub fn format_iso_date(value: &str) -> String {
    shared::format::format_iso_date(value)
}

/// 率(整数%)
pub fn format_integer_percent(value: f64) -> String {
    let rounded = value.round();
    let integer = if rounded.is_nan() {
        0
    } else {
        rounded.to_i64().unwrap_or_else(|| {
            if rounded.is_sign_negative() {
                i64::MIN
            } else {
                i64::MAX
            }
        })
    };
    format!("{integer}%")
}

/// 日付の年月日を取り出す。日付として読めない値は None
pub fn date_parts(date: &str) -> Option<(i32, u32, u32)> {
    shared::format::date_parts(date)
}

/// updated_at(UTC) を JST の取込日として出す。+9h で日付が繰り上がる場合だけ桁を進める
pub fn jst_date(iso: &str) -> Option<(i32, u32, u32)> {
    shared::format::jst_date(iso)
}

/// 日付("YYYY-MM-DD")を "YYYY/MM/DD"(ゼロ埋め)で書く。
/// 取引明細の表の日付と同じ書き方。「M/D」は分数に見えるため使わない。
/// 純粋な関数。日付として読めない値は None
pub fn compact_iso_date(iso: &str) -> Option<String> {
    shared::format::compact_iso_date(iso)
}

/// 日付("YYYY-MM-DD")を "M/D" にする(取込日など、桁を詰めて出す画面用)
pub fn format_short_date(date: &str) -> String {
    shared::format::format_short_date(date)
}

/// updated_at(UTC) を JST の日付 "YYYY/MM/DD"(ゼロ埋め)で書く。
/// CSV管理の状態列用。+9h で日付が繰り上がる場合もずらす
pub fn format_full_jst_date(iso: &str) -> String {
    shared::format::format_full_jst_date(iso)
}

/// updated_at(UTC) を JST の時刻 "HH:MM" で出す。日付は jst_date が返す
pub fn format_jst_time(iso: &str) -> String {
    shared::format::format_jst_time(iso)
}

/// 暦日(年・月・日)を「1970-01-01 からの日数」に直す。暦日の差を数えるためだけに使う
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = i64::from(year);
    let month = i64::from(month);
    let day = i64::from(day);
    // 3月を1月とする年(月をまたいでずらす)の実装
    let shifted_year = if month <= 2 { year - 1 } else { year };
    let era = if shifted_year >= 0 {
        shifted_year
    } else {
        shifted_year - 399
    } / 400;
    let year_of_era = shifted_year - era * 400;
    let shifted_month = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// 「1970-01-01 からの日数」を暦日(年・月・日)に戻す
#[cfg(any(target_arch = "wasm32", test))]
const fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

/// 2つの暦日の差(to − from)。後なら正、前でなければ負
pub fn calendar_days_between(from: (i32, u32, u32), to: (i32, u32, u32)) -> i64 {
    days_from_civil(to.0, to.1, to.2) - days_from_civil(from.0, from.1, from.2)
}

/// 今日(JST)の年月日
#[cfg(target_arch = "wasm32")]
#[expect(
    clippy::unnecessary_wraps,
    reason = "shares the signature of the native version, which has no clock"
)]
pub(crate) fn today_jst() -> Option<(i32, u32, u32)> {
    Some(today_jst_from_timestamp(js_sys::Date::now() / 1000.0))
}

#[cfg(any(target_arch = "wasm32", test))]
fn today_jst_from_timestamp(timestamp: f64) -> (i32, u32, u32) {
    let jst_seconds = timestamp
        .to_i64()
        .unwrap_or_else(|| {
            if timestamp.is_sign_negative() {
                i64::MIN
            } else {
                i64::MAX
            }
        })
        .saturating_add(9 * 3600);
    let (year, month, day) = civil_from_days(jst_seconds.div_euclid(86_400));
    (
        i32::try_from(year).unwrap_or(if year < 0 { i32::MIN } else { i32::MAX }),
        u32::try_from(month).unwrap_or(u32::MAX),
        u32::try_from(day).unwrap_or(u32::MAX),
    )
}

/// 今日(JST)の年月日。ネイティブでは None
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const fn today_jst() -> Option<(i32, u32, u32)> {
    None
}

/// 取込日から今日までの暦日の差。日付か今日が読めないときは None
pub fn days_since_jst_date(timestamp: &str) -> Option<i64> {
    let imported = jst_date(timestamp)?;
    let today = today_jst()?;
    Some(calendar_days_between(imported, today))
}

#[cfg(test)]
mod tests;
