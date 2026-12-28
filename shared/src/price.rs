use rust_decimal::Decimal;

const PRICE_FLOOR: Decimal = Decimal::ZERO;

pub fn available(value: Decimal) -> Option<Decimal> {
    (value > PRICE_FLOOR).then_some(value)
}

#[cfg(feature = "typed")]
pub fn available_sql(column: &'static str) -> String {
    format!("{column} > {PRICE_FLOOR}")
}
