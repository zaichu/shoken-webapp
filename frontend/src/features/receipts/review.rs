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

#[cfg(test)]
mod tests;
