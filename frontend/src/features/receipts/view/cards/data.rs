use crate::features::receipts::kind::{CardFields, CardRole};
use crate::features::receipts::{ReceiptCell, ReceiptsTab};
use crate::ui::amount::AmountKind;
use crate::ui::detail_dialog::DetailCell;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::list_row::GroupSummary;
use crate::ui::summary::SummaryTone;
use rust_decimal::Decimal;

use super::super::amounts::{
    amount_display, amount_for_label, is_profit_label, round_for_summary_display,
};

#[derive(Clone)]
pub(crate) enum CardDetailValue {
    Text {
        text: String,
        tone: SummaryTone,
        is_profit: bool,
    },
    CopyName {
        display: String,
        copy: String,
    },
}

#[derive(Clone)]
pub(crate) struct CardDetail {
    pub(crate) label: String,
    pub(crate) value: CardDetailValue,
}

#[derive(Clone)]
pub(crate) struct CardRowData {
    pub(crate) name: CardDetailValue,
    pub(crate) code: Option<String>,
    pub(crate) date: String,
    pub(crate) account: String,
    pub(crate) details: Vec<CardDetail>,
}

pub(crate) fn card_detail_value(
    tab: ReceiptsTab,
    label: &str,
    index: usize,
    cells: &[ReceiptCell],
    amount: Option<Decimal>,
) -> CardDetailValue {
    if let Some(ReceiptCell::InstrumentName { name, code }) = cells.get(index) {
        let trimmed = name.trim();
        let display = if trimmed.is_empty() {
            labels::MISSING.to_string()
        } else {
            trimmed.to_string()
        };
        let copy = code
            .as_deref()
            .map(crate::features::receipts::model::normalize_security_code)
            .filter(|code| !code.is_empty())
            .map_or_else(|| display.clone(), |code| format!("{display}({code})"));
        CardDetailValue::CopyName { display, copy }
    } else {
        let raw = cells
            .get(index)
            .map_or_default(|cell| cell.text().to_string());
        let (text, tone, _) = amount_display(tab, label, &raw, amount);
        CardDetailValue::Text {
            tone,
            is_profit: is_profit_label(tab, label),
            text,
        }
    }
}

// 見出し(銘柄コード・銘柄名・日付・口座)を除き、
// 役割のない列を表の列順で全部出す
pub(crate) fn card_row_data(
    tab: ReceiptsTab,
    cells: &[ReceiptCell],
    order: &[usize],
    fields: CardFields,
    amounts: (Decimal, Decimal, Decimal),
) -> CardRowData {
    let columns = tab.columns();
    let text = |index: usize| {
        cells
            .get(index)
            .map_or_default(|cell| cell.text().to_string())
    };
    CardRowData {
        name: card_detail_value(tab, columns[fields.name].header, fields.name, cells, None),
        // コード列を持つタブでは空コードも欠損値として見出しに出す
        code: fields
            .code
            .map(|index| crate::features::receipts::model::normalize_security_code(&text(index))),
        date: text(fields.date),
        account: text(fields.account),
        details: order
            .iter()
            .filter(|&&i| columns[i].card_role == CardRole::None)
            .map(|&i| CardDetail {
                label: columns[i].header.to_string(),
                value: card_detail_value(
                    tab,
                    columns[i].header,
                    i,
                    cells,
                    amount_for_label(columns[i].header, amounts),
                ),
            })
            .collect(),
    }
}

pub(crate) fn compact_value(details: &[CardDetail], label: &str) -> (String, SummaryTone) {
    details
        .iter()
        .find(|detail| detail.label == label)
        .map_or_default(|detail| match &detail.value {
            CardDetailValue::Text { text, tone, .. } => (text.clone(), *tone),
            CardDetailValue::CopyName { display, .. } => (display.clone(), SummaryTone::Neutral),
        })
}

fn detail_text(details: &[CardDetail], label: &str) -> (String, SummaryTone) {
    details
        .iter()
        .find(|detail| detail.label == label)
        .map_or_default(|detail| match &detail.value {
            CardDetailValue::Text { text, tone, .. } => (text.clone(), *tone),
            CardDetailValue::CopyName { display, .. } => (display.clone(), SummaryTone::Neutral),
        })
}

pub(crate) fn receipt_detail_cells(
    tab: ReceiptsTab,
    card: &CardRowData,
) -> (Vec<DetailCell>, Vec<DetailCell>) {
    let date_text = format::format_iso_date(&card.date.replace('/', "-"));
    let date_label = tab.date_label();
    if tab == ReceiptsTab::Dividend {
        let (qty, _) = detail_text(&card.details, labels::QUANTITY);
        let (per_share, _) = detail_text(&card.details, labels::PER_SHARE_DIVIDEND);
        let (gross, gross_tone) = detail_text(&card.details, labels::DIVIDEND_AMOUNT);
        let (tax, tax_tone) = detail_text(&card.details, labels::TAX);
        let (net, net_tone) = detail_text(&card.details, labels::AFTER_TAX);
        let left = vec![
            DetailCell::plain(date_label.to_string(), date_text),
            DetailCell::plain(labels::QUANTITY.to_string(), qty),
            DetailCell::plain(labels::PER_SHARE_DIVIDEND.to_string(), per_share),
        ];
        let right = vec![
            DetailCell {
                label: labels::BEFORE_TAX.to_string(),
                value: gross,
                sub: None,
                sub_rate: None,
                sub_rate_tone: SummaryTone::Neutral,
                tone: gross_tone,
                bold: false,
                kind: AmountKind::Delta,
            },
            DetailCell {
                label: labels::TAX.to_string(),
                value: tax,
                sub: None,
                sub_rate: None,
                sub_rate_tone: SummaryTone::Neutral,
                tone: tax_tone,
                bold: false,
                kind: if tax_tone == SummaryTone::Neutral {
                    AmountKind::Plain
                } else {
                    AmountKind::Delta
                },
            },
            DetailCell::strong(
                labels::AFTER_TAX.to_string(),
                net,
                net_tone,
                AmountKind::Delta,
            ),
        ];
        (left, right)
    } else {
        let amount_label = tab.amount_label().unwrap_or(labels::REDEMPTION_AMOUNT);
        let cost_label = if tab == ReceiptsTab::MutualFund {
            labels::AVERAGE_PRICE_PER_10K
        } else {
            labels::ACQUISITION_PRICE
        };
        let (qty, _) = detail_text(&card.details, labels::QUANTITY);
        let (amount, _) = detail_text(&card.details, amount_label);
        let (cost, _) = detail_text(&card.details, cost_label);
        let (pnl, pnl_tone) = detail_text(&card.details, labels::REALIZED_PROFIT_LOSS);
        let (tax, tax_tone) = detail_text(&card.details, labels::TAX);
        let (net, net_tone) = detail_text(&card.details, labels::AFTER_TAX);
        let left = vec![
            DetailCell::plain(date_label.to_string(), date_text),
            DetailCell::plain(labels::QUANTITY.to_string(), qty),
            DetailCell::plain(amount_label.to_string(), amount),
            DetailCell::plain(cost_label.to_string(), cost),
        ];
        let right = vec![
            DetailCell {
                label: labels::BEFORE_TAX.to_string(),
                value: pnl,
                sub: None,
                sub_rate: None,
                sub_rate_tone: SummaryTone::Neutral,
                tone: pnl_tone,
                bold: false,
                kind: AmountKind::Delta,
            },
            DetailCell {
                label: labels::TAX.to_string(),
                value: tax,
                sub: None,
                sub_rate: None,
                sub_rate_tone: SummaryTone::Neutral,
                tone: tax_tone,
                bold: false,
                kind: if tax_tone == SummaryTone::Neutral {
                    AmountKind::Plain
                } else {
                    AmountKind::Delta
                },
            },
            DetailCell::strong(
                labels::AFTER_TAX.to_string(),
                net,
                net_tone,
                AmountKind::Delta,
            ),
        ];
        (left, right)
    }
}

/// 月・日見出しの右に出す合計。行の主役・帯と同じ税引後の合計を使う
pub(crate) fn group_headline_value<'a>(summary: &'a [(&'static str, String)]) -> &'a str {
    summary
        .iter()
        .find(|(label, _)| *label == labels::AFTER_TAX)
        .map(|(_, value)| value.as_str())
        .or_else(|| summary.last().map(|(_, value)| value.as_str()))
        .unwrap_or("")
}

/// 月見出しの合計。集計が無い単発の日はその行の税引後を使う
pub(crate) fn single_row_headline(cards: &[CardRowData]) -> Vec<(&'static str, String)> {
    let [card] = cards else {
        return Vec::new();
    };
    let (text, _) = compact_value(&card.details, labels::AFTER_TAX);
    if text.is_empty() {
        Vec::new()
    } else {
        vec![(labels::AFTER_TAX, text)]
    }
}

/// 月見出しの右に出す小計の表示。金額は符号付きにし、配当金・実現損益は
/// Delta の種別で出す(行の主役・帯と同じ税引後の合計を使う)
pub(crate) fn group_headline_summary(
    tab: ReceiptsTab,
    summary: &[(&'static str, String)],
    values: &[Decimal],
) -> Option<GroupSummary> {
    let raw = group_headline_value(summary);
    if raw.is_empty() {
        return None;
    }
    let amount = summary
        .iter()
        .position(|(label, _)| *label == labels::AFTER_TAX)
        .and_then(|index| values.get(index).copied())
        .or_else(|| values.last().copied())
        .map(round_for_summary_display);
    let (text, tone, kind) = amount_display(tab, labels::AFTER_TAX, raw, amount);
    let label = tab.headline_label();
    Some(GroupSummary {
        label: label.to_string(),
        value: text,
        kind,
        tone,
    })
}
