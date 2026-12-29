use super::{ReceiptRow, model};
use rust_decimal::Decimal;
use std::cmp::Reverse;
use std::collections::BTreeMap;

#[derive(Debug, PartialEq)]
pub(super) struct Sale {
    pub date: String,
    pub code: String,
    pub name: String,
    pub account: String,
    pub amount: Decimal,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Month {
    pub key: String,
    pub sales: Vec<Sale>,
    pub wins: usize,
    pub profit: Decimal,
    pub loss: Decimal,
}

pub(super) fn monthly_sales(rows: &[ReceiptRow]) -> Vec<Month> {
    let mut sales = BTreeMap::new();
    for row in rows {
        if let ReceiptRow::DomesticStock(stock) = row {
            let key = (Reverse(row.date()), row.code(), row.account());
            let sale = sales.entry(key).or_insert_with(|| Sale {
                date: row.date().to_owned(),
                code: row.code().to_owned(),
                name: shared::normalize::normalize_display_name(row.name()),
                account: row.account().to_owned(),
                amount: Decimal::ZERO,
            });
            sale.amount += stock.realized_profit_and_loss;
        }
    }

    let mut months = BTreeMap::new();
    for sale in sales.into_values().filter(|sale| !sale.amount.is_zero()) {
        let key = model::create_year_month_key(&sale.date);
        let month = months.entry(key.clone()).or_insert_with(|| Month {
            key,
            ..Month::default()
        });
        if sale.amount > Decimal::ZERO {
            month.wins += 1;
            month.profit += sale.amount;
        } else {
            month.loss += sale.amount;
        }
        month.sales.push(sale);
    }
    let mut months: Vec<_> = months.into_values().rev().collect();
    for month in &mut months {
        month.sales.sort_by_key(|sale| Reverse(sale.amount));
    }
    months
}

#[cfg(test)]
mod tests;
