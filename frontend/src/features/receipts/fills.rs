use super::ReceiptRow;
use crate::api::dto::DomesticStock;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sale {
    pub total: DomesticStock,
    pub fills: Vec<DomesticStock>,
}

fn key(stock: &DomesticStock) -> (&str, &str, &str, &str) {
    let code = stock.security_code.as_str();
    let name = if code.is_empty() {
        stock.security_name.as_str()
    } else {
        ""
    };
    (&stock.trade_date, code, name, stock.account.as_str())
}

const fn stock(row: &ReceiptRow) -> Option<&DomesticStock> {
    match row {
        ReceiptRow::DomesticStock(stock) => Some(stock),
        _ => None,
    }
}

pub(super) fn count(rows: &[ReceiptRow]) -> usize {
    rows.iter()
        .filter_map(stock)
        .map(key)
        .collect::<HashSet<_>>()
        .len()
}

pub(super) fn merge<'a>(rows: impl IntoIterator<Item = &'a ReceiptRow>) -> Vec<Sale> {
    let mut positions = HashMap::new();
    let mut sales = Vec::<Sale>::new();
    for fill in rows.into_iter().filter_map(stock) {
        let index = *positions.entry(key(fill)).or_insert(sales.len());
        if index == sales.len() {
            sales.push(Sale {
                total: fill.clone(),
                fills: Vec::new(),
            });
            continue;
        }
        let Sale { total, fills } = &mut sales[index];
        if fills.is_empty() {
            fills.push(total.clone());
        }
        fills.push(fill.clone());
        total.shares += fill.shares;
        total.proceeds += fill.proceeds;
        total.realized_profit_and_loss += fill.realized_profit_and_loss;
        total.taxes += fill.taxes;
        total.realized_profit_and_loss_after_tax += fill.realized_profit_and_loss_after_tax;
    }
    sales
}

#[cfg(test)]
mod tests;
