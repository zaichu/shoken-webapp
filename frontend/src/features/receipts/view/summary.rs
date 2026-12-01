use crate::features::receipts;
use crate::features::receipts::{ReceiptRow, ReceiptTabData, ReceiptsTab};
use crate::settings;
use crate::ui::card::StatTone;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::summary::{self, SummaryBand, SummaryBreakdownEntry, SummarySubItem, SummaryTone};
use leptos::prelude::*;
use rust_decimal::Decimal;

/// 帯の内訳に出す項目が税額かどうか。税額は出ていくお金として符号を反転する
fn is_band_tax(label: &str) -> bool {
    label == labels::TAX
}

/// 帯の内訳に出す項目が税引前・受取額・損益かどうか。詳細ダイアログ・PCの表と同じ決まりで符号と色を付ける
fn is_band_profit(label: &str) -> bool {
    label == labels::DIVIDEND_AMOUNT || label == labels::REALIZED_PROFIT_LOSS
}

/// 帯の内訳の表示値・正負・PC用の種別。税額は出ていくお金として符号を反転する。
/// 反転後の表示(納税「-」・還付「+」)に合わせて正負と色の種類も付ける
pub(crate) fn band_value(label: &'static str, value: Decimal) -> (String, bool, bool, SummaryTone) {
    let oriented = if is_band_tax(label) { -value } else { value };
    let (negative, positive) = summary::band_signs(oriented);
    let signed = settings::format_amount(oriented);
    let body = signed.strip_prefix('-').unwrap_or(&signed).to_string();
    if is_band_tax(label) && value < Decimal::ZERO {
        let text = if positive {
            format!("+{body} {}", labels::TAX_REFUND)
        } else {
            format!("{body} {}", labels::TAX_REFUND)
        };
        return (text, false, false, SummaryTone::Neutral);
    }
    if is_band_tax(label) || is_band_profit(label) {
        if negative {
            (format!("-{body}"), true, false, SummaryTone::Loss)
        } else if positive {
            (format!("+{body}"), false, true, SummaryTone::Gain)
        } else {
            (body, false, false, SummaryTone::Neutral)
        }
    } else {
        (body, false, false, SummaryTone::Neutral)
    }
}

pub(crate) fn value_signs(value: Decimal) -> (bool, bool) {
    summary::band_signs(value)
}

pub fn profit_tone(value: Decimal) -> StatTone {
    if value < Decimal::ZERO {
        StatTone::Loss
    } else {
        StatTone::Neutral
    }
}

pub fn header_summary(
    tab: ReceiptsTab,
    data: &ReceiptTabData,
    filtering: bool,
) -> Vec<(&'static str, Decimal, StatTone)> {
    let api = data
        .summary
        .as_ref()
        .and_then(|s| tab.api_summary_triple(s));
    let values = receipts::select_header_summary(
        api.as_ref(),
        filtering,
        tab.client_summary_triple(&data.rows),
    );
    tab.header_items()
        .into_iter()
        .enumerate()
        .map(|(index, (label, marks_profit))| {
            let tone = if label != labels::TAX && marks_profit {
                profit_tone(values[index])
            } else {
                StatTone::Neutral
            };
            (label, values[index], tone)
        })
        .collect()
}

/// 帯に出す小さな期間。「2026/01 〜 2026/12」。行の日付は YYYY-MM-DD のため年月だけ切り出す
pub fn period_note_short(rows: &[ReceiptRow]) -> Option<String> {
    let from = rows.iter().map(super::super::ReceiptItem::date).min()?;
    let to = rows.iter().map(super::super::ReceiptItem::date).max()?;
    Some(labels::receipt_period_short(
        &year_month(from)?,
        &year_month(to)?,
    ))
}

fn year_month(date: &str) -> Option<String> {
    format::date_parts(date).map(|(year, month, _)| format!("{year}/{month:02}"))
}

/// 内訳のラベルは税の基準を明記する。PCの列見出しは変えない。
pub(crate) fn breakdown_label(label: &'static str) -> &'static str {
    if label == labels::DIVIDEND_AMOUNT {
        labels::DIVIDEND_BEFORE_TAX
    } else if label == labels::REALIZED_PROFIT_LOSS {
        labels::REALIZED_BEFORE_TAX
    } else {
        label
    }
}

#[component]
pub fn SummaryStrip(
    tab: ReceiptsTab,
    items: Vec<(&'static str, Decimal, StatTone)>,
    #[prop(optional, into)] period: String,
) -> impl IntoView {
    // 主役は末尾(税引後)。補助はなし。内訳は先頭2つ(配当金・税額 / 実現損益・税額)。
    // 売却額・取得価額は API 集計になく、一覧の部分合計では欠けると嘘になるため出さない。
    let mut marks: Vec<bool> = tab
        .header_items()
        .into_iter()
        .map(|(_, profit)| profit)
        .collect();
    let mut secondary = items;
    let primary = secondary.pop();
    let primary_mark = marks.pop().unwrap_or(false);
    let format_signed = |value: Decimal, is_profit: bool| {
        let (negative, positive) = summary::band_signs(value);
        let signed = settings::format_amount(value);
        let body = signed.strip_prefix('-').unwrap_or(&signed);
        if negative {
            format!("-{body}")
        } else if is_profit && positive {
            format!("+{body}")
        } else {
            body.to_string()
        }
    };
    let to_breakdown = |(label, value, _): (&'static str, Decimal, StatTone)| {
        let (text, negative, positive, _) = band_value(label, value);
        SummaryBreakdownEntry {
            label: breakdown_label(label).to_string(),
            value: text,
            negative,
            positive,
            rate: String::new(),
            rate_negative: false,
            rate_positive: false,
        }
    };
    let to_sub = |(label, value, _): (&'static str, Decimal, StatTone)| {
        let (text, _, _, tone) = band_value(label, value);
        SummarySubItem {
            label: breakdown_label(label).to_string(),
            value: text,
            note: String::new(),
            tone,
            note_negative: false,
            note_positive: false,
            extra_class: String::new(),
        }
    };
    let pc_items: Vec<SummarySubItem> = secondary.clone().into_iter().map(to_sub).collect();
    let breakdown: Vec<SummaryBreakdownEntry> = secondary.into_iter().map(to_breakdown).collect();
    let (primary_label, primary_value, primary_negative, primary_positive) = primary
        .map_or_default(|(label, value, _)| {
            let display = tab.summary_primary_label();
            let _ = label;
            let (negative, positive) = value_signs(value);
            (
                display.to_string(),
                format_signed(value, primary_mark),
                negative,
                positive,
            )
        });
    view! {
        <section
            data-testid="receipt-summary-strip"
            role="region"
            aria-label=labels::SUMMARY
            class="summary-band"
        >
            <SummaryBand
                primary_label=primary_label
                primary_value=primary_value
                primary_negative=primary_negative
                primary_positive=primary_positive
                primary_sub=period
                pc_items=pc_items
                breakdown=breakdown
                testid_band="kpi-grid"
            />
        </section>
    }
}
