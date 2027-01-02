use super::fills::Sale;
use super::{ReceiptRow, fills, model};
use rust_decimal::Decimal;
use std::cmp::Reverse;
use std::collections::BTreeMap;

#[derive(Debug, Default, PartialEq)]
pub(super) struct Month {
    pub key: String,
    pub sales: Vec<Sale>,
    pub wins: usize,
    pub profit: Decimal,
    pub loss: Decimal,
}

fn monthly_sales(sales: Vec<Sale>) -> Vec<Month> {
    let mut months = BTreeMap::new();
    for sale in sales {
        let amount = sale.total.realized_profit_and_loss;
        if amount.is_zero() {
            continue;
        }
        let key = model::create_year_month_key(&sale.total.trade_date);
        let month = months.entry(key.clone()).or_insert_with(|| Month {
            key,
            ..Month::default()
        });
        if amount > Decimal::ZERO {
            month.wins += 1;
            month.profit += amount;
        } else {
            month.loss += amount;
        }
        month.sales.push(sale);
    }
    let mut months: Vec<_> = months.into_values().rev().collect();
    for month in &mut months {
        month
            .sales
            .sort_by_key(|sale| Reverse(sale.total.realized_profit_and_loss));
    }
    months
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Year<T> {
    pub months: [Option<T>; 12],
    pub count: usize,
}

impl Year<Month> {
    pub fn selected(&self, preferred: Option<usize>) -> Option<usize> {
        preferred
            .filter(|&i| self.months.get(i).is_some_and(Option::is_some))
            .or_else(|| self.months.iter().rposition(Option::is_some))
    }
}

pub(super) fn entry_year(
    rows: &[ReceiptRow],
    choice: Option<i32>,
    first: i32,
    current: i32,
) -> i32 {
    if rows.is_empty() {
        return current;
    }
    choice
        .or_else(|| {
            rows.iter()
                .filter_map(|row| shared::format::date_parts(row.date()).map(|d| d.0))
                .max()
        })
        .unwrap_or(current)
        .clamp(first.min(current), current)
}

pub(super) fn yearly_sales(rows: &[ReceiptRow], year: i32, today: (i32, u32)) -> Year<Month> {
    let mut result = Year::default();
    let selected = rows.iter().filter(|row| {
        shared::format::date_parts(row.date()).is_some_and(|(y, m, _)| y == year && (y, m) <= today)
    });
    let sales = fills::merge(selected);
    result.count = sales.len();
    for month in monthly_sales(sales) {
        if let Some((_, m, _)) = shared::format::date_parts(&month.sales[0].total.trade_date) {
            result.months[m as usize - 1] = Some(month);
        }
    }
    result
}

pub(super) struct SalesTotals {
    pub wins: usize,
    pub losses: usize,
    pub profit: Option<Decimal>,
    pub loss: Option<Decimal>,
    pub net: Option<Decimal>,
}

impl Year<Month> {
    pub fn totals(&self) -> SalesTotals {
        let mut wins = 0;
        let mut losses = 0;
        let mut profit = Decimal::ZERO;
        let mut loss = Decimal::ZERO;
        for month in self.months.iter().flatten() {
            wins += month.wins;
            losses += month.sales.len() - month.wins;
            profit += month.profit;
            loss += month.loss;
        }
        SalesTotals {
            wins,
            losses,
            profit: (wins > 0).then_some(profit),
            loss: (losses > 0).then_some(loss),
            net: (self.count > 0).then_some(profit + loss),
        }
    }
}

#[cfg(test)]
mod tests;
