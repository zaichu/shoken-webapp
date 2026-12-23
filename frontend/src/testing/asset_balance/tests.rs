use super::fund_row;
use rust_decimal_macros::dec;

#[test]
fn fund_row_preserves_amounts_and_day_change() {
    let row = fund_row("100.25", "-5.5", Some(-12));

    assert_eq!(row.market_value, dec!(100.25));
    assert_eq!(row.profit_loss, dec!(-5.5));
    assert_eq!(row.base_price_day_change, Some(dec!(-12)));
}
