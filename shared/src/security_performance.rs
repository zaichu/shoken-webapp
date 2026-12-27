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
    /// 株は1株、投資信託は1万口あたり
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<f64>))]
    pub unit_price: Option<Decimal>,
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<f64>))]
    pub market_value: Option<Decimal>,
    #[cfg_attr(feature = "utoipa", schema(value_type = f64))]
    pub purchase_amount: Decimal,
    #[serde(default)]
    pub is_stale: bool,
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
    pub return_of_capital: Option<Decimal>,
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
pub struct AccountPerformance {
    /// どの口座か決められない配当は None
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<String>))]
    #[serde(
        default,
        deserialize_with = "crate::value::unchecked::optional_account"
    )]
    pub account: Option<Account>,
    #[serde(flatten)]
    pub performance: SecurityPerformance,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SecurityPerformanceResponse {
    #[serde(default)]
    pub securities: Vec<SecurityPerformance>,
    #[serde(default)]
    pub account_rows: Vec<AccountPerformance>,
    #[cfg_attr(feature = "utoipa", schema(value_type = f64))]
    pub current_year_taxable_realized_pnl: Decimal,
    #[cfg_attr(feature = "utoipa", schema(value_type = f64))]
    pub current_year_taxable_dividends: Decimal,
    pub next_year_taxable_realized_pnl: Option<Decimal>,
    pub next_year_taxable_dividends: Option<Decimal>,
    #[cfg_attr(feature = "utoipa", schema(format = Date))]
    pub first_dividend_date: Option<String>,
    #[cfg_attr(feature = "utoipa", schema(format = Date))]
    pub first_trade_date: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pnl {
    pub purchase: Option<Decimal>,
    pub unknown_purchase: bool,
    pub sales: Decimal,
    pub dividends: Decimal,
    pub market: Option<Decimal>,
}

impl Pnl {
    pub fn total(self) -> Option<Decimal> {
        if self.unknown_purchase {
            return None;
        }
        Some(self.sales + self.dividends + self.market? - self.purchase.unwrap_or_default())
    }

    pub fn sum(rows: impl Iterator<Item = Self> + Clone) -> Self {
        let unknown_purchase = rows.clone().any(|p| p.unknown_purchase);
        Self {
            purchase: (!unknown_purchase).then(|| rows.clone().filter_map(|p| p.purchase).sum()),
            unknown_purchase,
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
        let unknown_return = self.kind == SecurityKind::MutualFund
            && !self.net_dividends.is_zero()
            && self.return_of_capital.is_none();
        let unknown_purchase = unknown_return || self.holdings.iter().any(|h| h.is_stale);
        let returned = self.return_of_capital.unwrap_or_default();
        let receipts_only = self.gross_sales.is_none() && self.holdings.is_empty();
        let purchase = (!unknown_purchase && !receipts_only).then(|| {
            let held_cost: Decimal = self.holdings.iter().map(|h| h.purchase_amount).sum();
            yen(gross - self.realized_pnl + held_cost + returned)
        });
        let market: Option<Decimal> = self.holdings.iter().map(|h| h.market_value).sum();
        // 行ごとに表示額を確定し、集計でも丸め差が出ないようにする。
        Pnl {
            purchase,
            unknown_purchase,
            sales: yen(gross - self.sale_taxes),
            dividends: yen(if receipts_only {
                self.net_dividends - returned
            } else {
                self.net_dividends
            }),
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

impl SettlementTax {
    pub fn amount(&self) -> Decimal {
        tax::tax_amount(self.realized_pnl + self.dividends)
    }
}

impl SecurityPerformanceResponse {
    pub fn current_year_tax(&self) -> Decimal {
        tax::tax_amount(
            self.current_year_taxable_realized_pnl + self.current_year_taxable_dividends,
        )
    }

    pub fn settlement_tax(&self, sale_date: &str, after_close: bool) -> Option<SettlementTax> {
        let year = settlement_year(sale_date, after_close, SecurityKind::DomesticStock)?;
        let (realized_pnl, dividends) = if year == format::date_parts(sale_date)?.0 {
            (
                self.current_year_taxable_realized_pnl,
                self.current_year_taxable_dividends,
            )
        } else {
            (
                self.next_year_taxable_realized_pnl?,
                self.next_year_taxable_dividends?,
            )
        };
        Some(SettlementTax {
            year,
            realized_pnl,
            dividends,
        })
    }

    pub fn current_year_tax_change<'a>(
        &self,
        sale_date: &str,
        after_close: bool,
        selected: impl IntoIterator<Item = (SecurityKind, &'a Holding)>,
    ) -> Option<Decimal> {
        let mut additional_pnl = Decimal::ZERO;
        let mut has_fund = false;
        for (kind, holding) in selected {
            if holding.account.is_specific() {
                has_fund |= kind == SecurityKind::MutualFund;
                additional_pnl += holding.unrealized_pnl()?;
            } else if holding
                .account
                .as_str()
                .contains(tax::GENERAL_ACCOUNT_KEYWORD)
            {
                return None;
            }
        }
        if additional_pnl.is_zero() && !has_fund {
            return Some(Decimal::ZERO);
        }
        if has_fund {
            settlement_year(sale_date, after_close, SecurityKind::MutualFund)?;
        }
        let base = self.settlement_tax(sale_date, after_close)?;
        let taxable = base.realized_pnl + base.dividends;
        Some(tax::tax_amount(taxable + additional_pnl) - tax::tax_amount(taxable))
    }
}

pub fn settlement_year(sale_date: &str, after_close: bool, kind: SecurityKind) -> Option<i32> {
    if !format::is_valid_iso_date(sale_date) {
        return None;
    }
    let (year, month, day) = format::date_parts(sale_date)?;
    if month != 12 {
        return Some(year);
    }
    // 12/31〜1/3 は休業。約定できる最初の営業日を含め、年内に残る営業日を数える。
    let dec31_weekday = (year + year / 4 - year / 100 + year / 400).rem_euclid(7);
    let start = i32::try_from(day).ok()? + i32::from(after_close);
    let business_days = (start..=30)
        .filter(|&d| matches!((dec31_weekday - (31 - d)).rem_euclid(7), 1..=5))
        .count();
    // 投信はファンド別の受渡日がないため、申込日を含めて3〜9営業日と申込不可日1日を見込む。
    if kind == SecurityKind::MutualFund && (3..10).contains(&business_days) {
        return None;
    }
    Some(year + i32::from(business_days < 3))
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
            unit_price: None,
            market_value: pnl.map(|value| dec!(100000) + value),
            purchase_amount: dec!(100000),
            is_stale: false,
            price_as_of: None,
        }
    }

    fn security() -> SecurityPerformance {
        SecurityPerformance {
            kind: SecurityKind::DomesticStock,
            security_code: Some("9901".into()),
            security_name: "架空工業".into(),
            net_dividends: dec!(800),
            return_of_capital: None,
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
    fn partial_sale_restores_capital_once_and_unknown_cost_propagates_to_totals() {
        let mut fund = SecurityPerformance {
            kind: SecurityKind::MutualFund,
            net_dividends: dec!(50797),
            return_of_capital: Some(dec!(50000)),
            holdings: vec![holding("特定", Some(dec!(3000)))],
            ..security()
        };
        let pnl = fund.pnl();
        assert_eq!(pnl.purchase, Some(dec!(250000)));
        assert_eq!(pnl.total(), Some(dec!(19734)));
        let mut stale = fund.clone();
        stale.holdings[0].is_stale = true;
        stale.holdings[0].market_value = None;
        assert_eq!(stale.pnl().dividends, dec!(50797));
        fund.return_of_capital = None;
        let total = Pnl::sum([fund.pnl(), security().pnl()].into_iter());
        assert_eq!((total.purchase, total.total()), (None, None));
        assert_eq!(total.dividends, dec!(51597));
        assert_eq!(total.market, Some(dec!(103000)));
    }

    #[test]
    fn stale_balance_after_sale_hides_purchase_in_row_and_summary() {
        let holdings = serde_json::from_value(serde_json::json!([
            {"account": "特定", "shares": 100, "purchase_amount": 100_000, "market_value": null, "is_stale": true},
            {"account": "NISA", "shares": 10, "purchase_amount": 10000, "market_value": 12000}
        ]))
        .unwrap();
        let row = SecurityPerformance {
            gross_sales: Some(dec!(60000)),
            realized_pnl: dec!(10000),
            holdings,
            ..security()
        }
        .pnl();
        assert_eq!(row.purchase, None);
        let summary = Pnl::sum([row, security().pnl()].into_iter());
        assert_eq!(summary.purchase, None);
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
            account_rows: vec![],
            current_year_taxable_realized_pnl: dec!(-1000),
            current_year_taxable_dividends: dec!(2000),
            next_year_taxable_realized_pnl: Some(dec!(0)),
            next_year_taxable_dividends: Some(dec!(0)),
            first_dividend_date: None,
            first_trade_date: None,
        };
        assert_eq!(response.current_year_tax(), dec!(203));
        let sale = |pnl| {
            response.current_year_tax_change(
                "2026-06-10",
                false,
                [
                    (SecurityKind::DomesticStock, &holding("特定", pnl)),
                    (SecurityKind::MutualFund, &holding("NISA", Some(dec!(5000)))),
                ],
            )
        };
        assert_eq!(sale(Some(dec!(10000))), Some(dec!(2031)));
        assert_eq!(sale(Some(dec!(-500))), Some(dec!(-102)));
        assert_eq!(sale(Some(dec!(-3000))), Some(dec!(-203)));
        assert_eq!(sale(None), None);
        assert_eq!(
            response.current_year_tax_change(
                "2026-06-10",
                false,
                [(
                    SecurityKind::MutualFund,
                    &holding("一般", Some(dec!(10000)))
                )],
            ),
            None
        );
        let selected = [
            (
                SecurityKind::DomesticStock,
                &holding("特定", Some(dec!(10000))),
            ),
            (
                SecurityKind::DomesticStock,
                &holding("特定口座", Some(dec!(-2000))),
            ),
        ];
        assert_eq!(
            response.current_year_tax_change("2026-12-28", false, selected),
            Some(dec!(1625))
        );
        assert_eq!(
            response.current_year_tax_change("2026-12-29", false, selected),
            Some(dec!(1625))
        );
        assert_eq!(
            response.settlement_tax("2026-12-29", false),
            Some(SettlementTax {
                year: 2027,
                realized_pnl: dec!(0),
                dividends: dec!(0)
            })
        );
        assert_eq!(
            response.current_year_tax_change("2026-12-29", false, selected[1..].iter().copied()),
            Some(dec!(0))
        );
    }

    #[test]
    fn response_without_security_totals_keeps_account_rows() {
        let response: SecurityPerformanceResponse = serde_json::from_value(serde_json::json!({
            "account_rows": [{
                "account": "特定", "kind": "domestic_stock", "security_code": "9901",
                "security_name": "架空工業", "net_dividends": 100, "return_of_capital": 0,
                "gross_sales": null, "realized_pnl": 0, "sale_taxes": 0, "holdings": []
            }],
            "current_year_taxable_realized_pnl": 0,
            "current_year_taxable_dividends": 100
        }))
        .unwrap();
        assert_eq!(response.securities, []);
        assert_eq!(
            response.account_rows[0].performance.net_dividends,
            dec!(100)
        );
    }

    #[test]
    fn estimated_tax_offsets_losses_against_dividends() {
        let tax = |realized_pnl, dividends| {
            SettlementTax {
                year: 2026,
                realized_pnl,
                dividends,
            }
            .amount()
        };
        assert_eq!(tax(dec!(300000), dec!(100000)), dec!(81260));
        assert_eq!(tax(dec!(-300000), dec!(400000)), dec!(20315));
        assert_eq!(tax(dec!(-300000), dec!(100000)), dec!(0));
    }

    #[test]
    fn sunday_before_the_last_two_business_days_settles_next_year() {
        let stock = |day, closed| settlement_year(day, closed, SecurityKind::DomesticStock);
        assert_eq!(stock("2025-12-28", false), Some(2026));
        assert_eq!(stock("2026-12-26", false), Some(2026));
        assert_eq!(stock("2026-12-28", false), Some(2026));
        assert_eq!(stock("2026-12-28", true), Some(2027));
    }

    #[test]
    fn settlement_year_matches_two_business_days_across_weekends_and_new_year() {
        for year in 1999..=2101 {
            for day in 24..=31 {
                let sale = Date::from_calendar_date(year, Month::December, day).unwrap();
                let mut date = sale;
                let mut remaining =
                    if matches!(sale.weekday(), Weekday::Saturday | Weekday::Sunday) || day == 31 {
                        3
                    } else {
                        2
                    };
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
                    settlement_year(&sale.to_string(), false, SecurityKind::DomesticStock),
                    Some(date.year()),
                    "{sale}"
                );
            }
        }
        assert_eq!(
            settlement_year("2026-01-03", false, SecurityKind::DomesticStock),
            Some(2026)
        );
        assert_eq!(
            settlement_year("2026-02-29", false, SecurityKind::DomesticStock),
            None
        );
    }
}
