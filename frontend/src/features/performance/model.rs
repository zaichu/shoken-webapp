use crate::features::asset_balance::{self, SortOrder, SortTarget};
use crate::support::list_search::{self, FilterConfig};
use crate::ui::labels;
use rust_decimal::Decimal;
use shared::security_performance::{
    Holding, Pnl, SecurityKind, SecurityPerformance, SecurityPerformanceResponse,
};
use std::cmp::Ordering;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Code,
    Name,
    Purchase,
    Sales,
    Dividends,
    PriceDate,
    Market,
    Total,
}

impl Column {
    pub fn table_label(self) -> &'static str {
        match self {
            Self::Sales => labels::SALE_VALUE,
            Self::Dividends => labels::DIVIDEND_AMOUNT,
            _ => self.label(),
        }
    }

    pub const ALL: [Self; 8] = [
        Self::Code,
        Self::Name,
        Self::Purchase,
        Self::Sales,
        Self::Dividends,
        Self::PriceDate,
        Self::Market,
        Self::Total,
    ];
}

impl SortTarget for Column {
    fn label(self) -> &'static str {
        match self {
            Self::Code => labels::SECURITY_CODE,
            Self::Name => labels::SECURITY_NAME,
            Self::Purchase => labels::PURCHASE_AMOUNT,
            Self::Sales => labels::RECEIVED_SALES,
            Self::Dividends => labels::RECEIVED_DIVIDEND_AFTER_TAX,
            Self::PriceDate => labels::STOCK_PRICE_DATE,
            Self::Market => labels::MARKET_VALUE,
            Self::Total => labels::PERFORMANCE_TOTAL,
        }
    }

    fn value(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Name => "name",
            Self::Purchase => "purchase",
            Self::Sales => "sales",
            Self::Dividends => "dividends",
            Self::PriceDate => "price_date",
            Self::Market => "market",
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
    pub sold: bool,
    pub key: SecurityKey,
    pub pnl: Pnl,
    pub price_as_of: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SecurityKey {
    pub domestic: bool,
    instrument: String,
}

impl From<&SecurityPerformance> for SecurityKey {
    fn from(security: &SecurityPerformance) -> Self {
        Self {
            domestic: security.kind == SecurityKind::DomesticStock,
            instrument: security
                .security_code
                .as_ref()
                .filter(|code| !code.is_empty())
                .unwrap_or(&security.security_name)
                .clone(),
        }
    }
}

impl Row {
    pub fn price_date(&self) -> Option<&str> {
        self.pnl.market.and(self.price_as_of.as_deref())
    }
}

fn oldest_price<'a>(holdings: impl Iterator<Item = &'a Holding>) -> Option<String> {
    holdings
        .filter(|h| h.market_value.is_some())
        .map(|h| h.price_as_of.as_ref())
        .min()
        .flatten()
        .cloned()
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
            sold: !held && s.gross_sales.is_some(),
            key: SecurityKey::from(s),
            pnl: s.pnl(),
            price_as_of: oldest_price(s.holdings.iter()),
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
        "sold" => r.sold,
        _ => true,
    })
    .cloned()
    .collect();
    rows.sort_by(|a, b| match key {
        Column::Code => compare(a.code.as_ref(), b.code.as_ref(), order),
        Column::Name => compare(Some(&a.name), Some(&b.name), order),
        Column::Purchase => compare(a.pnl.purchase, b.pnl.purchase, order),
        Column::Dividends => compare(Some(a.pnl.dividends), Some(b.pnl.dividends), order),
        Column::Sales => compare(Some(a.pnl.sales), Some(b.pnl.sales), order),
        Column::PriceDate => compare(a.price_date(), b.price_date(), order),
        Column::Market => compare(a.pnl.market, b.pnl.market, order),
        Column::Total => compare(a.pnl.total(), b.pnl.total(), order),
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SaleColumn {
    Name,
    Account,
    PriceDate,
    Market,
    Pnl,
}

impl SaleColumn {
    pub const ALL: [Self; 5] = [
        Self::Name,
        Self::Account,
        Self::PriceDate,
        Self::Market,
        Self::Pnl,
    ];
}

impl SortTarget for SaleColumn {
    fn label(self) -> &'static str {
        match self {
            Self::Name => labels::SECURITY_NAME,
            Self::Account => labels::ACCOUNT,
            Self::PriceDate => labels::STOCK_PRICE_DATE,
            Self::Market => labels::MARKET_VALUE,
            Self::Pnl => labels::PNL_BEFORE_TAX,
        }
    }

    fn value(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Account => "account",
            Self::PriceDate => "price_date",
            Self::Market => "market",
            Self::Pnl => "pnl",
        }
    }
}

pub type PositionKey = (SecurityKey, shared::value::Account);

#[derive(Clone)]
pub struct Position {
    pub key: PositionKey,
    kind: SecurityKind,
    code: Option<String>,
    pub name: String,
    pub holding: Holding,
}

impl Position {
    pub fn price_date(&self) -> Option<&str> {
        self.holding
            .market_value
            .and(self.holding.price_as_of.as_deref())
    }

    pub const fn selectable(&self) -> bool {
        self.holding.market_value.is_some()
    }
}

pub fn positions(data: &SecurityPerformanceResponse) -> Vec<Position> {
    data.securities
        .iter()
        .flat_map(|s| {
            s.holdings.iter().map(move |holding| Position {
                key: (SecurityKey::from(s), holding.account.clone()),
                kind: s.kind,
                code: s.security_code.clone(),
                name: shared::normalize::normalize_display_name(&s.security_name),
                holding: holding.clone(),
            })
        })
        .collect()
}

pub fn visible_positions(
    positions: &[Position],
    query: &str,
    key: SaleColumn,
    order: SortOrder,
) -> Vec<usize> {
    let indexed: Vec<_> = positions.iter().enumerate().collect();
    let mut visible = filter_securities(
        &indexed,
        query,
        |(_, p)| &p.name,
        |(_, p)| p.code.as_deref().unwrap_or_default(),
    );
    visible.sort_by(|(_, a), (_, b)| match key {
        SaleColumn::Name => compare(Some(&a.name), Some(&b.name), order),
        SaleColumn::Account => compare(
            Some(a.holding.account.as_str()),
            Some(b.holding.account.as_str()),
            order,
        ),
        SaleColumn::PriceDate => compare(a.price_date(), b.price_date(), order),
        SaleColumn::Market => compare(a.holding.market_value, b.holding.market_value, order),
        SaleColumn::Pnl => compare(
            a.holding.unrealized_pnl(),
            b.holding.unrealized_pnl(),
            order,
        ),
    });
    visible.into_iter().map(|(index, _)| *index).collect()
}

pub fn refreshed_selection(
    previous: &[PositionKey],
    selected: &HashSet<usize>,
    positions: &[Position],
) -> HashSet<usize> {
    let keys: HashSet<_> = selected.iter().filter_map(|&i| previous.get(i)).collect();
    positions
        .iter()
        .enumerate()
        .filter(|(_, p)| p.selectable() && keys.contains(&p.key))
        .map(|(i, _)| i)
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
                    .unrealized_pnl()
                    .is_some_and(|pnl| pnl < Decimal::ZERO)
        })
        .map(|(i, _)| i)
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sale {
    pub count: usize,
    pub value: Decimal,
    pub price_as_of: Option<String>,
    pub pnl: Decimal,
    pub tax: Option<Decimal>,
    pub proceeds: Option<Decimal>,
}

pub fn sale(
    data: &SecurityPerformanceResponse,
    sale_date: &str,
    after_close: bool,
    positions: &[Position],
    selected: &HashSet<usize>,
) -> Sale {
    let chosen = selected
        .iter()
        .filter_map(|&i| positions.get(i))
        .filter(|p| p.selectable());
    let holdings = chosen.clone().map(|p| &p.holding);
    let value = holdings.clone().filter_map(|h| h.market_value).sum();
    let pnl = holdings.clone().filter_map(Holding::unrealized_pnl).sum();
    let price_as_of = if selected.is_empty() {
        oldest_price(positions.iter().map(|p| &p.holding))
    } else {
        oldest_price(holdings)
    };
    let tax =
        data.current_year_tax_change(sale_date, after_close, chosen.map(|p| (p.kind, &p.holding)));
    Sale {
        count: selected.len(),
        value,
        price_as_of,
        pnl,
        tax,
        proceeds: tax.map(|tax| value - tax),
    }
}

#[cfg(test)]
mod tests;
