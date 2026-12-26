use crate::features::receipts;
use crate::features::receipts::{ReceiptRow, ReceiptSummary, ReceiptsTab};
use rust_decimal::Decimal;

pub fn header_summary(
    tab: ReceiptsTab,
    rows: &[ReceiptRow],
    summary: Option<&ReceiptSummary>,
    filtering: bool,
) -> [Decimal; 3] {
    let api = summary.and_then(|s| tab.api_summary_triple(s));
    receipts::select_header_summary(api, filtering, || tab.client_summary_triple(rows))
}
