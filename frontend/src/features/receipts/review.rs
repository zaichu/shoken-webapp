use super::{ReceiptRow, model};
use crate::api::dto::DomesticStock;
use rust_decimal::Decimal;
use std::cmp::Reverse;
use std::collections::BTreeMap;

#[derive(Debug, Default, PartialEq)]
pub(super) struct Month {
    pub key: String,
    pub sales: Vec<DomesticStock>,
    pub wins: usize,
    pub profit: Decimal,
    pub loss: Decimal,
}

pub(super) fn monthly_sales(rows: &[ReceiptRow]) -> Vec<Month> {
    let mut sales = BTreeMap::<_, (DomesticStock, Decimal)>::new();
    for row in rows {
        if let ReceiptRow::DomesticStock(stock) = row {
            let key = (Reverse(row.date()), row.code(), row.account());
            let cost = stock.purchase_price * stock.shares;
            sales
                .entry(key)
                .and_modify(|(sale, total_cost)| {
                    *total_cost += cost;
                    sale.shares += stock.shares;
                    sale.proceeds += stock.proceeds;
                    sale.realized_profit_and_loss += stock.realized_profit_and_loss;
                    sale.taxes += stock.taxes;
                    sale.realized_profit_and_loss_after_tax +=
                        stock.realized_profit_and_loss_after_tax;
                })
                .or_insert_with(|| (stock.clone(), cost));
        }
    }

    let mut months = BTreeMap::new();
    for (mut sale, total_cost) in sales.into_values() {
        let amount = sale.realized_profit_and_loss;
        if amount.is_zero() {
            continue;
        }
        if !sale.shares.is_zero() {
            sale.purchase_price = total_cost / sale.shares;
        }
        let key = model::create_year_month_key(&sale.trade_date);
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
            .sort_by_key(|sale| Reverse(sale.realized_profit_and_loss));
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
    for month in monthly_sales(rows) {
        let Some((y, m, _)) = shared::format::date_parts(month.sales[0].trade_date.as_str()) else {
            continue;
        };
        if y == year && (y, m) <= today {
            result.months[m as usize - 1] = Some(month);
        }
    }
    result.count = rows
        .iter()
        .filter(|row| {
            shared::format::date_parts(row.date())
                .is_some_and(|(y, m, _)| y == year && (y, m) <= today)
        })
        .count();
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
