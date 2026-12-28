use rust_decimal::{Decimal, RoundingStrategy};

pub fn yen(value: Decimal) -> Decimal {
    value.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
}

pub fn stock_profit(market_yen: Decimal, purchase: Decimal) -> Decimal {
    yen(market_yen - purchase)
}

#[cfg(feature = "typed")]
pub const STOCK_MARKET_YEN_SQL: &str = "ROUND(shares * current_price)";

const PRICE_FLOOR: Decimal = Decimal::ZERO;

pub fn available(value: Decimal) -> Option<Decimal> {
    (value > PRICE_FLOOR).then_some(value)
}

#[cfg(any(feature = "typed", test))]
pub fn available_sql(column: &'static str) -> String {
    format!("{column} > {PRICE_FLOOR}")
}

#[cfg(test)]
mod tests {
    use rust_decimal_macros::dec;

    #[test]
    fn only_positive_prices_are_available() {
        assert_eq!(super::available(dec!(-1)), None);
        assert_eq!(super::available(dec!(0.00)), None);
        assert_eq!(super::available(dec!(0.01)), Some(dec!(0.01)));
        assert_eq!(super::available_sql("base_price"), "base_price > 0");
    }
}
