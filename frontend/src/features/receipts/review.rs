use super::fills::Sale;
use super::{ReceiptRow, ReceiptsTab, fills, model};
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
pub(super) struct Security {
    pub sales: Vec<Sale>,
    pub profit: Decimal,
}

#[derive(Debug, PartialEq)]
pub(super) struct Year<T, S> {
    pub months: [Option<T>; 12],
    pub count: usize,
    pub securities: Vec<S>,
}

impl<T, S> Year<T, S> {
    pub fn selected(&self, preferred: Option<usize>) -> Option<usize> {
        preferred.filter(|&i| self.months.get(i).is_some_and(Option::is_some))
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(super) struct Annual {
    pub count: usize,
    pub amounts: [Decimal; 3],
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct History {
    pub current: i32,
    pub years: BTreeMap<i32, Annual>,
    pub total: Annual,
}

impl History {
    pub fn new(tab: ReceiptsTab, rows: &[ReceiptRow], today: (i32, u32)) -> Self {
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for row in rows {
            if let Some((year, month, _)) = shared::format::date_parts(row.date())
                && (year, month) <= today
            {
                groups.entry(year).or_default().push(row.clone());
            }
        }
        let mut history = Self {
            current: today.0,
            ..Self::default()
        };
        for (year, rows) in groups {
            let count = if tab == ReceiptsTab::DomesticStock {
                fills::count(&rows)
            } else {
                rows.len()
            };
            let amounts = tab.client_summary_triple(&rows);
            history.years.insert(year, Annual { count, amounts });
            history.total.count += count;
            for (sum, value) in history.total.amounts.iter_mut().zip(amounts) {
                *sum += value;
            }
        }
        history
    }

    pub fn first(&self) -> i32 {
        self.years.keys().next().copied().unwrap_or(self.current)
    }

    pub fn window(&self, year: i32) -> [Option<Decimal>; 5] {
        [4, 3, 2, 1, 0].map(|offset| self.net(year - offset))
    }

    pub fn net(&self, year: i32) -> Option<Decimal> {
        self.years.get(&year).map(|a| a.amounts[2])
    }
}

pub(super) fn percentage(value: Option<Decimal>, total: Option<Decimal>) -> Option<Decimal> {
    value?
        .checked_div(total?)?
        .checked_mul(Decimal::ONE_HUNDRED)
}

pub(super) fn growth(value: Option<Decimal>, previous: Option<Decimal>) -> Option<Decimal> {
    Some(percentage(Some(value.unwrap_or_default()), previous)? - Decimal::ONE_HUNDRED)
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

pub(super) fn yearly_sales(
    rows: &[ReceiptRow],
    year: i32,
    today: (i32, u32),
) -> Year<Month, Security> {
    let selected = rows.iter().filter(|row| {
        shared::format::date_parts(row.date()).is_some_and(|(y, m, _)| y == year && (y, m) <= today)
    });
    let sales = fills::merge(selected);
    let mut groups = BTreeMap::new();
    for sale in &sales {
        let stock = &sale.total;
        let code = shared::normalize::normalize_security_code(stock.security_code.as_str());
        let name = code
            .is_empty()
            .then(|| shared::normalize::normalize_display_name(stock.security_name.trim()));
        let security = groups.entry((code, name)).or_insert_with(Security::default);
        security.profit += stock.realized_profit_and_loss;
        security.sales.push(sale.clone());
    }
    let mut securities: Vec<_> = groups.into_values().collect();
    securities.sort_by_key(|security| Reverse(security.profit));
    let mut result = Year {
        count: sales.len(),
        months: std::array::from_fn(|_| None),
        securities,
    };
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

impl Year<Month, Security> {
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
