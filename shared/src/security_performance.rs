use crate::value::Account;
use crate::{format, tax};
use rust_decimal::{Decimal, RoundingStrategy};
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
    #[cfg_attr(feature = "utoipa", schema(value_type = f64))]
    pub purchase_amount: Decimal,
    #[cfg_attr(feature = "utoipa", schema(format = Date))]
    pub price_as_of: Option<String>,
}

impl Holding {
    pub fn unrealized_pnl(&self) -> Option<Decimal> {
        Some(self.market_value? - self.purchase_amount)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SecurityPerformance {
    pub kind: SecurityKind,
    pub security_code: Option<String>,
    pub security_name: String,
    #[cfg_attr(feature = "utoipa", schema(value_type = f64))]
    pub net_dividends: Decimal,
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<f64>))]
    pub gross_sales: Option<Decimal>,
    #[cfg_attr(feature = "utoipa", schema(value_type = f64))]
    pub realized_pnl: Decimal,
    #[cfg_attr(feature = "utoipa", schema(value_type = f64))]
    pub sale_taxes: Decimal,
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pnl {
    pub purchase: Option<Decimal>,
    pub sales: Decimal,
    pub dividends: Decimal,
    pub market: Option<Decimal>,
}

impl Pnl {
    pub fn total(self) -> Option<Decimal> {
        Some(self.sales + self.dividends + self.market? - self.purchase.unwrap_or_default())
    }

    pub fn sum(rows: impl Iterator<Item = Self> + Clone) -> Self {
        Self {
            purchase: Some(rows.clone().filter_map(|p| p.purchase).sum()),
            sales: rows.clone().map(|p| p.sales).sum(),
            dividends: rows.clone().map(|p| p.dividends).sum(),
            market: rows.map(|p| p.market).sum(),
        }
    }
}

fn yen(value: Decimal) -> Decimal {
    value.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
}

impl SecurityPerformance {
    pub fn pnl(&self) -> Pnl {
        let gross = self.gross_sales.unwrap_or_default();
        let purchase = (self.gross_sales.is_some() || !self.holdings.is_empty()).then(|| {
            let held_cost: Decimal = self.holdings.iter().map(|h| h.purchase_amount).sum();
            yen(gross - self.realized_pnl + held_cost)
        });
        let market: Option<Decimal> = self.holdings.iter().map(|h| h.market_value).sum();
        // 行ごとに表示額を確定し、集計でも丸め差が出ないようにする。
        Pnl {
            purchase,
            sales: yen(gross - self.sale_taxes),
            dividends: yen(self.net_dividends),
            market: market.map(yen),
        }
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
            .map(Holding::unrealized_pnl)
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
            purchase_amount: dec!(100000),
            price_as_of: None,
        }
    }

    fn security() -> SecurityPerformance {
        SecurityPerformance {
            kind: SecurityKind::DomesticStock,
            security_code: Some("9901".into()),
            security_name: "架空工業".into(),
            net_dividends: dec!(800),
            gross_sales: Some(dec!(120000)),
            realized_pnl: dec!(20000),
            sale_taxes: dec!(4063),
            holdings: vec![],
        }
    }

    fn assert_amounts(
        pnl: Pnl,
        purchase: Option<Decimal>,
        sales: Decimal,
        dividends: Decimal,
        market: Decimal,
        total: Decimal,
    ) {
        assert_eq!(pnl.purchase, purchase);
        assert_eq!(pnl.sales, sales);
        assert_eq!(pnl.dividends, dividends);
        assert_eq!(pnl.market, Some(market));
        assert_eq!(pnl.total(), Some(total));
        assert_eq!(
            sales + dividends + market - purchase.unwrap_or_default(),
            total
        );
    }

    #[test]
    fn rows_and_summary_balance_to_the_yen_without_taxing_holdings() {
        let sold = security().pnl();
        assert_amounts(
            sold,
            Some(dec!(100000)),
            dec!(115937),
            dec!(800),
            dec!(0),
            dec!(16737),
        );
        let mut partial = security();
        partial.holdings = vec![
            holding("特定", Some(dec!(10000.25))),
            holding("NISA", Some(dec!(-500.75))),
        ];
        let partial = partial.pnl();
        assert_amounts(
            partial,
            Some(dec!(300000)),
            dec!(115937),
            dec!(800),
            dec!(209500),
            dec!(26237),
        );
        let fund = SecurityPerformance {
            kind: SecurityKind::MutualFund,
            security_code: None,
            gross_sales: Some(dec!(90000)),
            realized_pnl: dec!(-10000),
            sale_taxes: dec!(-2031),
            net_dividends: dec!(0),
            holdings: vec![holding("特定", Some(dec!(-100.5)))],
            ..security()
        }
        .pnl();
        assert_amounts(
            fund,
            Some(dec!(200000)),
            dec!(92031),
            dec!(0),
            dec!(99900),
            dec!(-8069),
        );
        let receipt = SecurityPerformance {
            gross_sales: None,
            realized_pnl: dec!(0),
            sale_taxes: dec!(0),
            ..security()
        }
        .pnl();
        assert_amounts(receipt, None, dec!(0), dec!(800), dec!(0), dec!(800));
        let rows = [sold, partial, fund, receipt];
        let band = Pnl::sum(rows.into_iter());
        assert_amounts(
            band,
            Some(dec!(600000)),
            dec!(323905),
            dec!(2400),
            dec!(309400),
            dec!(35705),
        );
        assert_eq!(band.total(), rows.iter().map(|p| p.total()).sum());
    }

    #[test]
    fn missing_price_keeps_cost_and_cash_but_hides_market_and_total() {
        let mut mixed = security();
        mixed.holdings = vec![holding("特定", Some(dec!(1000))), holding("NISA", None)];
        let row = mixed.pnl();
        assert_eq!(row.purchase, Some(dec!(300000)));
        assert_eq!(row.sales, dec!(115937));
        let summary = Pnl::sum([row, security().pnl()].into_iter());
        assert_eq!(summary.purchase, Some(dec!(400000)));
        for amounts in [row, summary] {
            assert_eq!(amounts.market, None);
            assert_eq!(amounts.total(), None);
        }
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
