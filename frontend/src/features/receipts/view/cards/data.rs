use crate::features::receipts::kind::{CardFields, CardRole, ReceiptRowData};
use crate::features::receipts::{ReceiptCell, ReceiptsTab};
use crate::ui::detail_dialog::{self, DetailCell};
use crate::ui::format;
use crate::ui::labels;
use crate::ui::summary::SummaryTone;
use rust_decimal::Decimal;

use super::super::amounts;

#[derive(Clone, PartialEq)]
pub(crate) struct CardDetail {
    pub(crate) label: String,
    pub(crate) text: String,
    pub(crate) tone: SummaryTone,
    pub(crate) yen: Option<Decimal>,
}

#[derive(Clone, PartialEq)]
pub(crate) struct CardRowData {
    pub(crate) name: String,
    pub(crate) code: Option<String>,
    pub(crate) date: String,
    pub(crate) account: String,
    pub(crate) details: Vec<CardDetail>,
}

pub(crate) fn card_for(tab: ReceiptsTab, row: &impl ReceiptRowData) -> CardRowData {
    self::card_row_data(tab, &row.cells(), tab.card_fields(), row.summary_amounts())
}

// 見出し(銘柄コード・銘柄名・日付・口座)を除き、
// 役割のない列を表の列順で全部出す
pub(crate) fn card_row_data(
    tab: ReceiptsTab,
    cells: &[ReceiptCell],
    fields: CardFields,
    amounts: (Decimal, Decimal, Decimal),
) -> CardRowData {
    let text = |index: usize| {
        cells
            .get(index)
            .map_or_default(|cell| cell.text().to_string())
    };
    let name = text(fields.name);
    let name = name.trim();
    CardRowData {
        name: if name.is_empty() {
            labels::MISSING
        } else {
            name
        }
        .to_string(),
        // コード列を持つタブでは空コードも欠損値として見出しに出す
        code: fields
            .code
            .map(|index| crate::features::receipts::model::normalize_security_code(&text(index))),
        date: text(fields.date),
        account: text(fields.account),
        details: tab
            .columns()
            .iter()
            .enumerate()
            .filter(|(_, column)| column.card_role == CardRole::None)
            .map(|(i, column)| {
                let label = column.header;
                let (text, tone, _) = amounts::row_amount_display(label, &text(i), amounts);
                CardDetail {
                    label: label.to_string(),
                    text,
                    tone,
                    yen: cells.get(i).and_then(ReceiptCell::yen),
                }
            })
            .collect(),
    }
}

pub(crate) fn compact_value(details: &[CardDetail], label: &str) -> (String, SummaryTone) {
    details
        .iter()
        .find(|detail| detail.label == label)
        .map_or_default(|detail| (detail.text.clone(), detail.tone))
}

pub(crate) fn receipt_detail_cells(
    tab: ReceiptsTab,
    card: &CardRowData,
) -> (Vec<DetailCell>, Vec<DetailCell>) {
    let value = |label| self::compact_value(&card.details, label);
    let yen = |label: &str| {
        card.details
            .iter()
            .find(|item| item.label == label)
            .and_then(|item| item.yen)
    };
    let plain = |label| DetailCell::plain(label, value(label).0).with_yen(yen(label));
    let date = DetailCell::plain(
        tab.date_label(),
        format::format_iso_date(&card.date.replace('/', "-")),
    );
    let (left, gross_label) = match tab {
        ReceiptsTab::Dividend => {
            let unit_label = labels::dividend_unit(&value(labels::PRODUCT).0);
            (
                vec![
                    date,
                    plain(labels::QUANTITY),
                    DetailCell::plain(unit_label, value(labels::UNIT_PRICE).0)
                        .with_yen(yen(labels::UNIT_PRICE)),
                ],
                labels::DIVIDEND_AMOUNT,
            )
        }
        ReceiptsTab::DomesticStock | ReceiptsTab::MutualFund => {
            let cost_label = if tab == ReceiptsTab::MutualFund {
                labels::AVERAGE_PRICE_PER_10K
            } else {
                labels::ACQUISITION_PRICE
            };
            (
                vec![
                    date,
                    plain(labels::QUANTITY),
                    plain(tab.amount_label().unwrap_or(labels::REDEMPTION_AMOUNT)),
                    plain(cost_label),
                ],
                labels::REALIZED_PROFIT_LOSS,
            )
        }
    };
    let right = detail_dialog::tax_breakdown_cells(
        value(gross_label),
        value(labels::TAX),
        value(labels::AFTER_TAX),
        [gross_label, labels::TAX, labels::AFTER_TAX].map(yen),
    );
    (left, right)
}
