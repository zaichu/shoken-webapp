use super::ReceiptRow;
use crate::api::dto::DomesticStock;
use crate::features::receipts::ReceiptsTab;
use crate::features::receipts::fills;
use crate::features::receipts::filter::{ReceiptSearch, ReceiptSortOrder};
use crate::testing::receipts;
use crate::ui::labels;
use rust_decimal_macros::dec;
use shared::value::SecurityCode;

fn stock() -> DomesticStock {
    let ReceiptRow::DomesticStock(stock) = receipts::domestic().remove(0) else {
        unreachable!()
    };
    stock
}

#[test]
fn eight_fills_keep_the_decimal_totals_and_individual_prices() {
    let mut fill = stock();
    fill.shares = dec!(1.25);
    fill.proceeds = dec!(3000.125);
    fill.realized_profit_and_loss = dec!(100.125);
    fill.taxes = dec!(20);
    fill.realized_profit_and_loss_after_tax = dec!(80.125);
    fill.purchase_price = dec!(2320);
    let mut loss = fill.clone();
    loss.purchase_price = dec!(3200.1);
    loss.realized_profit_and_loss = dec!(-1000);
    loss.taxes = dec!(-200);
    loss.realized_profit_and_loss_after_tax = dec!(-800);
    let mut rows = vec![ReceiptRow::from(fill.clone()); 7];
    rows.push(loss.clone().into());
    let sales = fills::merge(&rows);
    assert_eq!(sales.len(), 1);
    let sale = &sales[0];
    assert_eq!(sale.total.shares, dec!(10));
    assert_eq!(sale.total.proceeds, dec!(24001));
    assert_eq!(sale.total.realized_profit_and_loss, dec!(-299.125));
    assert_eq!(sale.total.taxes, dec!(-60));
    assert_eq!(
        sale.total.realized_profit_and_loss_after_tax,
        dec!(-239.125)
    );
    assert_eq!(sale.fills.len(), 8);
    assert_eq!(sale.fills[0], fill);
    assert_eq!(sale.fills[7], loss);
    let tab = ReceiptsTab::DomesticStock;
    let groups = tab.table_groups(&rows, &rows, "", ReceiptSortOrder::Newest);
    assert_eq!(groups[0].summary_values, tab.client_summary_triple(&rows));
    let row = &groups[0].rows[0];
    let cost = tab
        .columns()
        .iter()
        .position(|col| col.header == labels::ACQUISITION_PRICE)
        .unwrap();
    assert_eq!(row.cells[cost].yen(), None);
    assert_eq!(row.cells[cost].text(), labels::MULTIPLE_PRICES);
    assert_eq!(row.fills, sale.fills);
    let common = tab.table_groups(&rows[..2], &rows, "", ReceiptSortOrder::Newest);
    assert_eq!(
        common[0].rows[0].cells[cost].yen(),
        Some(fill.purchase_price)
    );
}

#[test]
fn code_takes_precedence_and_missing_codes_only_merge_by_name() {
    let first = stock();
    let mut renamed = first.clone();
    renamed.security_name = "架空電機".into();
    let mut missing = first.clone();
    missing.security_code = SecurityCode::from_raw(String::new());
    let mut other = missing.clone();
    other.security_name = first.security_code.to_string();
    let rows = [
        first.into(),
        missing.clone().into(),
        renamed.into(),
        other.into(),
        missing.into(),
    ];
    assert_eq!(fills::count(&rows), 3);
    let sales = fills::merge(&rows);
    assert_eq!(
        sales.iter().map(|s| s.fills.len()).collect::<Vec<_>>(),
        [2, 2, 0]
    );
    assert_eq!(fills::merge(&receipts::dividends()), [] as [fills::Sale; 0]);
    assert_eq!(fills::merge(&receipts::funds()), [] as [fills::Sale; 0]);
}

#[test]
fn filters_match_individual_fills_before_grouping() {
    let tab = ReceiptsTab::DomesticStock;
    let first = stock();
    let mut second = first.clone();
    second.proceeds = dec!(987654);
    let rows = [first.into(), second.clone().into()];
    let mut search = ReceiptSearch::default();
    search.set_securities_query("987654".into());
    let filtered = search.filter_rows(tab, &rows);
    let groups = tab.table_groups(&filtered, &rows, "", ReceiptSortOrder::Newest);
    assert_eq!(groups[0].rows.len(), 1);
    assert_eq!(groups[0].rows[0].fills, [] as [DomesticStock; 0]);
    assert_eq!(groups[0].rows[0].cells, ReceiptRow::from(second).cells());
}
