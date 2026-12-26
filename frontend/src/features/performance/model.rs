use crate::features::asset_balance::{self, SortOrder, SortTarget};
use crate::support::list_search::{self, FilterConfig};
use crate::ui::labels;
use rust_decimal::Decimal;
use shared::security_performance::{
    Holding, SecurityKind, SecurityPerformance, SecurityPerformanceResponse,
};
use std::cmp::Ordering;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Code,
    Name,
    Dividends,
    Sales,
    SaleNow,
    Total,
}

impl Column {
    pub const ALL: [Self; 6] = [
        Self::Code,
        Self::Name,
        Self::Dividends,
        Self::Sales,
        Self::SaleNow,
        Self::Total,
    ];
}

impl SortTarget for Column {
    fn label(self) -> &'static str {
        match self {
            Self::Code => labels::SECURITY_CODE,
            Self::Name => labels::SECURITY_NAME,
            Self::Dividends => labels::DIVIDENDS,
            Self::Sales => labels::SALES,
            Self::SaleNow => labels::SALE_NOW,
            Self::Total => labels::PERFORMANCE_TOTAL,
        }
    }

    fn value(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Name => "name",
            Self::Dividends => "dividends",
            Self::Sales => "sales",
            Self::SaleNow => "sale_now",
            Self::Total => "total",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub code: Option<String>,
    pub name: String,
    pub href: Option<String>,
    pub held: bool,
    pub pnl: Pnl,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pnl {
    pub dividends: Decimal,
    pub sales: Decimal,
    pub sale_now: Option<Decimal>,
    pub total: Option<Decimal>,
}

impl Pnl {
    pub fn sum(rows: &[Row]) -> Self {
        Self {
            dividends: rows.iter().map(|r| r.pnl.dividends).sum(),
            sales: rows.iter().map(|r| r.pnl.sales).sum(),
            sale_now: rows.iter().filter(|r| r.held).map(|r| r.pnl.sale_now).sum(),
            total: rows.iter().map(|r| r.pnl.total).sum(),
        }
    }
}

impl From<&SecurityPerformance> for Row {
    fn from(s: &SecurityPerformance) -> Self {
        let held = !s.holdings.is_empty();
        let code = s.security_code.clone().filter(|c| !c.is_empty());
        let href = if held && s.kind == SecurityKind::DomesticStock {
            code.as_deref().map(asset_balance::holding_stock_href)
        } else {
            None
        };
        Self {
            code,
            name: shared::normalize::normalize_display_name(&s.security_name),
            href,
            held,
            pnl: Pnl {
                dividends: s.net_dividends,
                sales: s.realized_pnl_after_tax,
                sale_now: if held { s.sale_pnl_after_tax() } else { None },
                total: s.total_pnl_after_tax(),
            },
        }
    }
}

fn compare<T: Ord>(a: Option<T>, b: Option<T>, order: SortOrder) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) if order == SortOrder::Desc => b.cmp(&a),
        (Some(a), Some(b)) => a.cmp(&b),
        (a, b) => b.is_some().cmp(&a.is_some()),
    }
}

fn filter_securities<'a, T>(
    data: &'a [T],
    query: &str,
    name: fn(&T) -> &str,
    code: fn(&T) -> &str,
) -> Vec<&'a T> {
    let config = FilterConfig {
        string_fields: None,
        partial_string_fields: Some(vec![name, code]),
        date_field: None,
        date_matches: vec![],
        amount_fields: None,
    };
    list_search::filter_by_config(data, query, &config)
}

pub fn rows(data: &[Row], query: &str, status: &str, key: Column, order: SortOrder) -> Vec<Row> {
    let mut rows: Vec<_> = filter_securities(
        data,
        query,
        |r| &r.name,
        |r| r.code.as_deref().unwrap_or_default(),
    )
    .into_iter()
    .filter(|r| match status {
        "held" => r.held,
        "sold" => !r.held,
        _ => true,
    })
    .cloned()
    .collect();
    rows.sort_by(|a, b| match key {
        Column::Code => compare(a.code.as_ref(), b.code.as_ref(), order),
        Column::Name => compare(Some(&a.name), Some(&b.name), order),
        Column::Dividends => compare(Some(a.pnl.dividends), Some(b.pnl.dividends), order),
        Column::Sales => compare(Some(a.pnl.sales), Some(b.pnl.sales), order),
        Column::SaleNow => compare(a.pnl.sale_now, b.pnl.sale_now, order),
        Column::Total => compare(a.pnl.total, b.pnl.total, order),
    });
    rows
}

pub fn first_month(data: &SecurityPerformanceResponse) -> Option<(i32, u32)> {
    [
        data.first_trade_date.as_deref(),
        data.first_dividend_date.as_deref(),
    ]
    .into_iter()
    .flatten()
    .filter_map(shared::format::date_parts)
    .min()
    .map(|(year, month, _)| (year, month))
}

#[derive(Clone)]
pub struct Position {
    code: Option<String>,
    pub name: String,
    pub holding: Holding,
}

impl Position {
    pub const fn selectable(&self) -> bool {
        self.holding.market_value.is_some() && self.holding.unrealized_pnl.is_some()
    }
}

pub fn positions(data: &SecurityPerformanceResponse) -> Vec<Position> {
    let mut result: Vec<_> = data
        .securities
        .iter()
        .flat_map(|s| {
            s.holdings.iter().map(|holding| Position {
                code: s.security_code.clone(),
                name: shared::normalize::normalize_display_name(&s.security_name),
                holding: holding.clone(),
            })
        })
        .collect();
    result.sort_by(|a, b| {
        compare(
            a.holding.unrealized_pnl,
            b.holding.unrealized_pnl,
            SortOrder::Asc,
        )
    });
    result
}

pub fn visible_positions(positions: &[Position], query: &str) -> Vec<usize> {
    let indexed: Vec<_> = positions.iter().enumerate().collect();
    filter_securities(
        &indexed,
        query,
        |(_, p)| &p.name,
        |(_, p)| p.code.as_deref().unwrap_or_default(),
    )
    .into_iter()
    .map(|(index, _)| *index)
    .collect()
}

pub fn losses(positions: &[Position]) -> HashSet<usize> {
    positions
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            p.selectable()
                && p.holding.account.is_specific()
                && p.holding
                    .unrealized_pnl
                    .is_some_and(|pnl| pnl < Decimal::ZERO)
        })
        .map(|(i, _)| i)
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sale {
    pub value: Decimal,
    pub pnl: Decimal,
    pub tax: Decimal,
    pub proceeds: Decimal,
}

pub fn sale(
    data: &SecurityPerformanceResponse,
    sale_date: &str,
    positions: &[Position],
    selected: &HashSet<usize>,
) -> Option<Sale> {
    let holdings = selected
        .iter()
        .filter_map(|&i| positions.get(i))
        .filter(|p| p.selectable())
        .map(|p| &p.holding);
    let value = holdings.clone().filter_map(|h| h.market_value).sum();
    let pnl = holdings.clone().filter_map(|h| h.unrealized_pnl).sum();
    let tax = data.current_year_tax_change(sale_date, holdings)?;
    Some(Sale {
        value,
        pnl,
        tax,
        proceeds: value - tax,
    })
}

#[cfg(test)]
mod tests;
