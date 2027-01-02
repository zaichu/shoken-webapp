use super::filter::ReceiptSearch;
use super::review::Year;
use super::{ReceiptRow, ReceiptsTab};
use crate::api::dto::Dividend;
use rust_decimal::Decimal;
use shared::{format, normalize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

type YearMonth = (i32, u32);

#[derive(Debug, PartialEq, Clone, Copy)]
pub(super) enum Change {
    Amount(Decimal),
    Missing,
    Shifted(YearMonth),
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub(super) struct Comparison {
    pub previous: Option<Decimal>,
    pub current: Option<Decimal>,
    pub change: Change,
}

#[derive(Debug, PartialEq)]
pub(super) struct Security {
    pub amounts: Comparison,
    pub payments: Vec<Dividend>,
}

pub(super) struct PaymentTotal<'a> {
    pub dates: BTreeSet<&'a str>,
    pub shares: Decimal,
    pub prices: Vec<Option<Decimal>>,
    pub gross: Decimal,
    pub tax: Decimal,
    pub net: Decimal,
}

impl Security {
    pub fn name(&self) -> String {
        let payment = &self.payments[0];
        normalize::normalize_display_name(confirmed_name(payment).unwrap_or(&payment.security_name))
    }

    pub fn totals(&self, year: i32) -> [Option<PaymentTotal<'_>>; 2] {
        [
            (year - 1, self.amounts.previous),
            (year, self.amounts.current),
        ]
        .map(|(year, net)| {
            let mut total = PaymentTotal {
                dates: BTreeSet::new(),
                shares: Decimal::ZERO,
                prices: Vec::new(),
                gross: Decimal::ZERO,
                tax: Decimal::ZERO,
                net: net?,
            };
            for payment in self.payments.iter().rev() {
                if format::date_parts(&payment.settlement_date).is_none_or(|(y, _, _)| y != year) {
                    continue;
                }
                total.dates.insert(&payment.settlement_date);
                total.shares += payment.shares;
                total.gross += payment.dividends_before_tax;
                total.tax += payment.taxes;
                let price =
                    super::dividend_unit_price(payment.unit_price, payment.dividends_before_tax);
                if !total.prices.contains(&price) {
                    total.prices.push(price);
                }
            }
            Some(total)
        })
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct Month {
    pub number: u32,
    pub amounts: Comparison,
    pub securities: Vec<Security>,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Review {
    pub months: Vec<Month>,
    pub count: usize,
}

const fn adjacent((year, month): YearMonth) -> [YearMonth; 2] {
    [
        if month == 1 {
            (year - 1, 12)
        } else {
            (year, month - 1)
        },
        if month == 12 {
            (year + 1, 1)
        } else {
            (year, month + 1)
        },
    ]
}

fn payment_range(rows: &[ReceiptRow]) -> Option<(YearMonth, YearMonth)> {
    let mut dates = rows
        .iter()
        .filter_map(|r| format::date_parts(r.date()))
        .map(|(y, m, _)| (y, m));
    let initial = dates.next()?;
    Some(dates.fold((initial, initial), |(first, last), date| {
        (first.min(date), last.max(date))
    }))
}

fn confirmed_name(payment: &Dividend) -> Option<&'static str> {
    if payment.product.trim() == crate::ui::labels::MUTUAL_FUND {
        shared::fund_name::confirmed(&payment.security_name)
    } else {
        None
    }
}

pub(super) fn monthly_dividends(
    rows: &[ReceiptRow],
    search: &ReceiptSearch,
    year: i32,
    today: YearMonth,
) -> Review {
    let Some((first, last)) = payment_range(rows) else {
        return Review::default();
    };
    let mut history = BTreeMap::new();
    for row in search.review_rows(ReceiptsTab::Dividend, rows) {
        let ReceiptRow::Dividend(payment) = row else {
            continue;
        };
        let Some((y, m, _)) = format::date_parts(&payment.settlement_date) else {
            continue;
        };
        if !(year - 2..=year + 1).contains(&y) || (y, m) > today {
            continue;
        }
        let (code, name) = if let Some(current) = confirmed_name(&payment) {
            (String::new(), Some(current.to_owned()))
        } else {
            let code = normalize::normalize_security_code(&payment.security_code);
            let name = code
                .is_empty()
                .then(|| normalize::normalize_display_name(payment.security_name.trim()));
            (code, name)
        };
        let key = (payment.product.clone(), code, name);
        history
            .entry(key)
            .or_insert_with(BTreeMap::new)
            .entry((y, m))
            .or_insert_with(Vec::new)
            .push(payment);
    }

    let mut review = Review::default();
    for number in (1..=12).rev() {
        let previous = (year - 1, number);
        let current = (year, number);
        let compare = |a: Option<Decimal>, b: Option<Decimal>| {
            let change = if current > today || current > last || (a.is_none() && first >= previous)
            {
                Change::Missing
            } else {
                Change::Amount(b.unwrap_or_default() - a.unwrap_or_default())
            };
            Comparison {
                previous: a,
                current: b,
                change,
            }
        };
        let mut securities = Vec::new();
        for months in history.values() {
            let a = months.get(&previous);
            let b = months.get(&current);
            if a.is_none() && b.is_none() {
                continue;
            }
            let sum =
                |payments: &Vec<Dividend>| payments.iter().map(|p| p.net_amount_received).sum();
            let mut amounts = compare(a.map(sum), b.map(sum));
            let mut payments: Vec<_> = b.into_iter().chain(a).flatten().cloned().collect();
            payments.sort_by(|a, b| {
                (&b.settlement_date, b.net_amount_received)
                    .cmp(&(&a.settlement_date, a.net_amount_received))
            });
            review.count += b.map_or(0, Vec::len);
            if current <= today && (a.is_none() || b.is_none()) {
                let missing = if a.is_none() { previous } else { current };
                if let Some(date) = adjacent(missing)
                    .into_iter()
                    .find(|date| months.contains_key(date))
                {
                    amounts.change = Change::Shifted(date);
                }
            }
            securities.push(Security { amounts, payments });
        }
        if securities.is_empty() {
            continue;
        }
        securities.sort_by_key(|s| {
            let diff = match s.amounts.change {
                Change::Amount(value) => Some(value.abs()),
                _ => None,
            };
            Reverse((diff, s.amounts.previous.max(s.amounts.current)))
        });
        let total = |get: fn(&Security) -> Option<Decimal>| {
            securities.iter().filter_map(get).reduce(|a, b| a + b)
        };
        let amounts = compare(total(|s| s.amounts.previous), total(|s| s.amounts.current));
        review.months.push(Month {
            number,
            amounts,
            securities,
        });
    }
    review
}

impl Review {
    pub fn into_year(self) -> Year<Month> {
        let mut months = std::array::from_fn(|_| None);
        for month in self.months {
            let index = month.number as usize - 1;
            months[index] = Some(month);
        }
        Year {
            months,
            count: self.count,
        }
    }
}

impl Year<Month> {
    pub fn selected(&self, preferred: Option<usize>) -> Option<usize> {
        preferred
            .filter(|&i| self.months.get(i).is_some_and(Option::is_some))
            .or_else(|| {
                self.months
                    .iter()
                    .rposition(|month| month.as_ref().is_some_and(|m| m.amounts.current.is_some()))
            })
            .or_else(|| self.months.iter().rposition(Option::is_some))
    }

    pub fn totals(&self) -> Comparison {
        let sum = |get: fn(Comparison) -> Option<Decimal>| {
            self.months
                .iter()
                .flatten()
                .filter_map(|m| get(m.amounts))
                .reduce(|a, b| a + b)
        };
        let previous = sum(|a| a.previous);
        let current = sum(|a| a.current);
        Comparison {
            previous,
            current,
            change: previous.map_or(Change::Missing, |prior| {
                Change::Amount(current.unwrap_or_default() - prior)
            }),
        }
    }
}

#[cfg(test)]
mod tests;
