use crate::value::Account;
use crate::{format, tax};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum SecurityKind {
    DomesticStock,
    MutualFund,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct Holding {
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    #[serde(deserialize_with = "crate::value::unchecked::account")]
    pub account: Account,
    #[cfg_attr(feature = "utoipa", schema(value_type = f64))]
    pub shares: Decimal,
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<f64>))]
    pub market_value: Option<Decimal>,
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<f64>))]
    pub unrealized_pnl: Option<Decimal>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SecurityPerformance {
    pub kind: SecurityKind,
    pub security_code: Option<String>,
    pub security_name: String,
    #[cfg_attr(feature = "utoipa", schema(value_type = f64))]
    pub net_dividends: Decimal,
    #[cfg_attr(feature = "utoipa", schema(value_type = f64))]
    pub realized_pnl_after_tax: Decimal,
    pub holdings: Vec<Holding>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SecurityPerformanceResponse {
    pub securities: Vec<SecurityPerformance>,
    #[cfg_attr(feature = "utoipa", schema(value_type = f64))]
    pub current_year_taxable_realized_pnl: Decimal,
    #[cfg_attr(feature = "utoipa", schema(value_type = f64))]
    pub current_year_taxable_dividends: Decimal,
    #[cfg_attr(feature = "utoipa", schema(format = Date))]
    pub first_dividend_date: Option<String>,
    #[cfg_attr(feature = "utoipa", schema(format = Date))]
    pub first_trade_date: Option<String>,
}

impl SecurityPerformance {
    pub fn sale_pnl_after_tax(&self) -> Option<Decimal> {
        self.holdings
            .iter()
            .map(|holding| {
                let pnl = holding.unrealized_pnl?;
                Some(tax::compute_taxes(&holding.account, pnl).realized_profit_and_loss_after_tax)
            })
            .sum()
    }

    pub fn total_pnl_after_tax(&self) -> Option<Decimal> {
        Some(self.net_dividends + self.realized_pnl_after_tax + self.sale_pnl_after_tax()?)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SettlementTax {
    pub year: i32,
    pub realized_pnl: Decimal,
    pub dividends: Decimal,
}

impl SecurityPerformanceResponse {
    pub fn current_year_tax(&self) -> Decimal {
        tax::tax_amount(
            self.current_year_taxable_realized_pnl + self.current_year_taxable_dividends,
        )
    }

    pub fn settlement_tax(&self, sale_date: &str) -> Option<SettlementTax> {
        let year = settlement_year(sale_date)?;
        let same_year = year == format::date_parts(sale_date)?.0;
        Some(SettlementTax {
            year,
            realized_pnl: if same_year {
                self.current_year_taxable_realized_pnl
            } else {
                Decimal::ZERO
            },
            dividends: if same_year {
                self.current_year_taxable_dividends
            } else {
                Decimal::ZERO
            },
        })
    }

    pub fn current_year_tax_change<'a>(
        &self,
        sale_date: &str,
        selected: impl IntoIterator<Item = &'a Holding>,
    ) -> Option<Decimal> {
        let base = self.settlement_tax(sale_date)?;
        let additional_pnl = selected
            .into_iter()
            .filter(|holding| holding.account.is_specific())
            .map(|holding| holding.unrealized_pnl)
            .sum::<Option<Decimal>>()?;
        let taxable = base.realized_pnl + base.dividends;
        Some(tax::tax_amount(taxable + additional_pnl) - tax::tax_amount(taxable))
    }
}

pub fn settlement_year(sale_date: &str) -> Option<i32> {
    if !format::is_valid_iso_date(sale_date) {
        return None;
    }
    let (year, month, day) = format::date_parts(sale_date)?;
    if month != 12 {
        return Some(year);
    }
    // 12/31〜1/3 は休業なので、年内の残り営業日を 12/30 まで数えれば受渡年が決まる。
    // 1年1月1日を月曜とし、平年の余り1日と閏日を足すと、7で割った余りが日曜始まりの曜日になる。
    let dec31_weekday = (year + year / 4 - year / 100 + year / 400).rem_euclid(7);
    let business_days = (i32::try_from(day).ok()? + 1..=30)
        .filter(|&d| matches!((dec31_weekday - (31 - d)).rem_euclid(7), 1..=5))
        .count();
    Some(year + i32::from(business_days < 2))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::{Date, Month, Weekday};

    fn holding(account: &str, pnl: Option<Decimal>) -> Holding {
        Holding {
            account: account.parse().unwrap(),
            shares: dec!(100),
            market_value: pnl.map(|value| dec!(100000) + value),
            unrealized_pnl: pnl,
        }
    }

    #[test]
    fn sale_tax_is_rounded_for_each_account_and_missing_prices_propagate() {
        let mut security = SecurityPerformance {
            kind: SecurityKind::DomesticStock,
            security_code: Some("9901".into()),
            security_name: "架空工業".into(),
            net_dividends: dec!(800),
            realized_pnl_after_tax: dec!(-300),
            holdings: vec![],
        };
        assert_eq!(security.total_pnl_after_tax(), Some(dec!(500)));
        security.holdings = vec![
            holding("特定", Some(dec!(10000))),
            holding("特定口座", Some(dec!(-500))),
            holding("NISA", Some(dec!(1000))),
        ];
        assert_eq!(security.sale_pnl_after_tax(), Some(dec!(8469)));
        assert_eq!(security.total_pnl_after_tax(), Some(dec!(8969)));
        security.holdings[2].unrealized_pnl = None;
        assert_eq!(security.sale_pnl_after_tax(), None);
        assert_eq!(security.total_pnl_after_tax(), None);
    }

    #[test]
    fn yearly_tax_offsets_dividends_and_never_refunds_more_than_the_tax() {
        let response = SecurityPerformanceResponse {
            securities: vec![],
            current_year_taxable_realized_pnl: dec!(-1000),
            current_year_taxable_dividends: dec!(2000),
            first_dividend_date: None,
            first_trade_date: None,
        };
        assert_eq!(response.current_year_tax(), dec!(203));
        let sale = |pnl| {
            response.current_year_tax_change(
                "2026-06-10",
                &[holding("特定", pnl), holding("NISA", Some(dec!(5000)))],
            )
        };
        assert_eq!(sale(Some(dec!(10000))), Some(dec!(2031)));
        assert_eq!(sale(Some(dec!(-500))), Some(dec!(-102)));
        assert_eq!(sale(Some(dec!(-3000))), Some(dec!(-203)));
        assert_eq!(sale(None), None);
        let selected = [
            holding("特定", Some(dec!(10000))),
            holding("特定口座", Some(dec!(-2000))),
        ];
        assert_eq!(
            response.current_year_tax_change("2026-12-28", &selected),
            Some(dec!(1625))
        );
        assert_eq!(
            response.current_year_tax_change("2026-12-29", &selected),
            Some(dec!(1625))
        );
        assert_eq!(
            response.settlement_tax("2026-12-29"),
            Some(SettlementTax {
                year: 2027,
                realized_pnl: dec!(0),
                dividends: dec!(0)
            })
        );
        assert_eq!(
            response.current_year_tax_change("2026-12-29", &selected[1..]),
            Some(dec!(0))
        );
    }

    #[test]
    fn settlement_year_matches_two_business_days_across_weekends_and_new_year() {
        for year in 1999..=2101 {
            for day in 24..=31 {
                let sale = Date::from_calendar_date(year, Month::December, day).unwrap();
                let mut date = sale;
                let mut remaining = 2;
                while remaining > 0 {
                    date = date.next_day().unwrap();
                    if !matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday)
                        && !matches!(
                            (date.month(), date.day()),
                            (Month::December, 31) | (Month::January, 1..=3)
                        )
                    {
                        remaining -= 1;
                    }
                }
                assert_eq!(
                    settlement_year(&sale.to_string()),
                    Some(date.year()),
                    "{sale}"
                );
            }
        }
        assert_eq!(settlement_year("2026-01-03"), Some(2026));
        assert_eq!(settlement_year("2026-02-29"), None);
    }
}
