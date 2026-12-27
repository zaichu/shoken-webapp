use crate::features::asset_balance::{self, AssetKind, AssetSearch, SortOrder, SortTarget};
use crate::support::list_search::{self, FilterConfig};
use crate::ui::{badge, labels};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use shared::security_performance::{
    self, AccountPerformance, Holding, SecurityKind, SecurityPerformance,
    SecurityPerformanceResponse,
};
use std::cmp::Ordering;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Code,
    Name,
    Account,
    Quantity,
    Price,
    PriceDate,
    Unrealized,
    Realized,
    Dividends,
    Total,
}

impl Column {
    pub const ALL: [Self; 10] = [
        Self::Code,
        Self::Name,
        Self::Account,
        Self::Quantity,
        Self::Price,
        Self::PriceDate,
        Self::Unrealized,
        Self::Realized,
        Self::Dividends,
        Self::Total,
    ];

    /// 表の見出し。2つ目は2行目に出す補足
    pub const fn heading(self, kind: AssetKind) -> (&'static str, &'static str) {
        match (self, kind) {
            (Self::Code, _) => (labels::CODE_COLUMN, ""),
            (Self::Name, AssetKind::Fund) => (labels::FUND_NAME, ""),
            (Self::Quantity, AssetKind::Fund) => (labels::FUND_SHARES, ""),
            (Self::Price, AssetKind::Stock) => (labels::STOCK_PRICE, ""),
            (Self::Price, AssetKind::Fund) => (labels::BASE_PRICE_SHORT, labels::PER_10K_UNIT),
            (Self::PriceDate, AssetKind::Stock) => (labels::STOCK_PRICE_DATE, ""),
            (Self::PriceDate, AssetKind::Fund) => (labels::BASE_PRICE_DATE, ""),
            (Self::Dividends, AssetKind::Stock) => (labels::DIVIDEND_TOTAL, ""),
            (Self::Dividends, AssetKind::Fund) => (labels::DISTRIBUTION_TOTAL, ""),
            (Self::Price, AssetKind::All) => labels::PRICE_LINES,
            (Self::Dividends, AssetKind::All) => labels::PAYOUT_TOTAL_LINES,
            (Self::Realized, _) => (labels::REALIZED_PROFIT_LOSS, labels::AFTER_TAX_SUB),
            _ => (self.common_label(), ""),
        }
    }

    const fn common_label(self) -> &'static str {
        match self {
            Self::Code => labels::SECURITY_CODE,
            Self::Name => labels::SECURITY_NAME,
            Self::Account => labels::ACCOUNT,
            Self::Quantity => labels::QUANTITY,
            Self::Price => labels::PRICE,
            Self::PriceDate => labels::PRICE_DATE,
            Self::Unrealized => labels::VALUATION_PROFIT_LOSS,
            Self::Realized => labels::REALIZED_AFTER_TAX,
            Self::Dividends => labels::PAYOUT_TOTAL,
            Self::Total => labels::PERFORMANCE_TOTAL,
        }
    }
}

impl SortTarget for Column {
    fn label(self) -> &'static str {
        self.common_label()
    }

    fn value(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Name => "name",
            Self::Account => "account",
            Self::Quantity => "quantity",
            Self::Price => "price",
            Self::PriceDate => "price_date",
            Self::Unrealized => "unrealized",
            Self::Realized => "realized",
            Self::Dividends => "dividends",
            Self::Total => "total",
        }
    }
}

/// 一覧の行を見分ける鍵。取り直した後も同じ行を選んだままにする
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RowKey {
    pub domestic: bool,
    instrument: String,
    account: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Held,
    Sold,
    DividendsOnly,
}

impl Status {
    pub const ALL: [Self; 3] = [Self::Held, Self::Sold, Self::DividendsOnly];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Held => labels::HELD,
            Self::Sold => labels::SOLD,
            Self::DividendsOnly => labels::DIVIDENDS_ONLY,
        }
    }
}

/// 1行 = 銘柄 × 口座
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: RowKey,
    pub code: Option<String>,
    pub name: String,
    pub account: String,
    pub status: Status,
    pub holdings: Vec<Holding>,
    pub unrealized: Option<Decimal>,
    /// 税引後。売ったことがなければ無い
    pub realized: Option<Decimal>,
    /// 元本の払い戻し(特別分配金)を除いた受け取り
    pub dividends: Decimal,
    pub returned: Decimal,
    /// 評価損益 + 実現損益 + 配当。どれかが分からなければ無い
    pub total: Option<Decimal>,
    unknown_return: bool,
}

fn yen(value: Decimal) -> Decimal {
    value.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
}

impl Row {
    fn new(source: &AccountPerformance, held_elsewhere: bool) -> Self {
        let performance = &source.performance;
        let holdings = performance.holdings.clone();
        let code = performance.security_code.clone().filter(|c| !c.is_empty());
        let status = if !holdings.is_empty() || (source.account.is_none() && held_elsewhere) {
            Status::Held
        } else if performance.gross_sales.is_some() {
            Status::Sold
        } else {
            Status::DividendsOnly
        };
        let unknown_return = performance.kind == SecurityKind::MutualFund
            && !performance.net_dividends.is_zero()
            && performance.return_of_capital.is_none();
        let returned = yen(performance.return_of_capital.unwrap_or_default());
        // 行ごとに円へ丸めてから足し、行の横の足し算と縦の合計のどちらも表示どおりに合わせる。
        let unrealized = holdings
            .iter()
            .map(|h| Some(yen(h.market_value?) - yen(h.purchase_amount)))
            .sum::<Option<Decimal>>()
            .filter(|_| !holdings.is_empty());
        let realized = performance
            .gross_sales
            .map(|_| yen(performance.realized_pnl - performance.sale_taxes));
        let dividends = yen(performance.net_dividends) - returned;
        let total = (!unknown_return && (holdings.is_empty() || unrealized.is_some()))
            .then(|| unrealized.unwrap_or_default() + realized.unwrap_or_default() + dividends);
        Self {
            key: RowKey {
                domestic: performance.kind == SecurityKind::DomesticStock,
                instrument: self::instrument(performance).to_owned(),
                account: source.account.as_ref().map(|a| a.as_str().to_owned()),
            },
            name: shared::normalize::normalize_display_name(&performance.security_name),
            account: source
                .account
                .as_ref()
                .map_or(labels::ACCOUNT_UNDECIDED, |account| {
                    badge::account_display_name(account.as_str())
                })
                .to_owned(),
            code,
            status,
            holdings,
            unrealized,
            realized,
            dividends,
            returned,
            total,
            unknown_return,
        }
    }

    pub const fn kind(&self) -> AssetKind {
        if self.key.domestic {
            AssetKind::Stock
        } else {
            AssetKind::Fund
        }
    }

    pub fn href(&self) -> Option<String> {
        self.code
            .as_deref()
            .filter(|_| self.key.domestic)
            .map(asset_balance::holding_stock_href)
    }

    /// 売却の試算に入れられるか。価格が分からない保有は選べない
    pub const fn selectable(&self) -> bool {
        self.unrealized.is_some()
    }

    /// 保有の数量。取り込んだ後に売った保有は、今の数量が分からない
    pub fn quantity(&self) -> Option<Decimal> {
        (!self.holdings.is_empty() && !self.holdings.iter().any(|h| h.is_stale))
            .then(|| self.holdings.iter().map(|h| h.shares).sum())
    }

    pub fn price(&self) -> Option<Decimal> {
        self.holdings
            .first()
            .filter(|_| self.unrealized.is_some())
            .and_then(|h| h.unit_price)
    }

    pub fn price_date(&self) -> Option<&str> {
        self.holdings
            .iter()
            .filter(|h| h.market_value.is_some())
            .map(|h| h.price_as_of.as_deref())
            .min()
            .flatten()
    }

    pub fn market(&self) -> Option<Decimal> {
        self.holdings
            .iter()
            .map(|h| h.market_value)
            .sum::<Option<Decimal>>()
            .filter(|_| !self.holdings.is_empty())
    }

    pub fn purchase(&self) -> Option<Decimal> {
        self.quantity()
            .map(|_| self.holdings.iter().map(|h| h.purchase_amount).sum())
    }

    /// 通算を出せない理由
    pub fn missing_reason(&self) -> Option<&'static str> {
        if self.holdings.iter().any(|h| h.is_stale) {
            Some(labels::HOLDING_OUTDATED)
        } else if !self.holdings.is_empty() && self.unrealized.is_none() {
            Some(labels::NO_PRICE)
        } else if self.unknown_return {
            Some(labels::RETURN_UNKNOWN)
        } else {
            None
        }
    }

    fn is_specific_loss(&self) -> bool {
        self.unrealized.is_some_and(|pnl| pnl < Decimal::ZERO)
            && self.holdings.iter().all(|h| h.account.is_specific())
    }
}

fn instrument(performance: &SecurityPerformance) -> &str {
    performance
        .security_code
        .as_deref()
        .filter(|code| !code.is_empty())
        .unwrap_or(&performance.security_name)
}

pub fn account_rows(report: &SecurityPerformanceResponse) -> Vec<Row> {
    let held: HashSet<_> = report
        .account_rows
        .iter()
        .filter(|row| !row.performance.holdings.is_empty())
        .map(|row| instrument(&row.performance))
        .collect();
    report
        .account_rows
        .iter()
        .map(|row| Row::new(row, held.contains(instrument(&row.performance))))
        .collect()
}

pub fn in_kind(row: &Row, kind: AssetKind) -> bool {
    kind == AssetKind::All || row.kind() == kind
}

fn compare<T: Ord>(a: Option<T>, b: Option<T>, order: SortOrder) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) if order == SortOrder::Desc => b.cmp(&a),
        (Some(a), Some(b)) => a.cmp(&b),
        (a, b) => b.is_some().cmp(&a.is_some()),
    }
}

/// 条件に合う行を並べる。値の無い行は昇降どちらでも末尾
pub fn visible(data: &[Row], search: &AssetSearch, key: Column, order: SortOrder) -> Vec<Row> {
    let config = FilterConfig {
        string_fields: None,
        partial_string_fields: Some(vec![
            |row: &Row| &row.name,
            |row: &Row| row.code.as_deref().unwrap_or_default(),
            |row: &Row| &row.account,
        ]),
        date_field: None,
        date_matches: vec![],
        amount_fields: None,
    };
    let chosen = |list: &[String], value: &str| list.is_empty() || list.iter().any(|v| v == value);
    let mut rows: Vec<_> = list_search::filter_by_config(data, &search.text, &config)
        .into_iter()
        .filter(|row| chosen(&search.accounts, &row.account))
        .filter(|row| chosen(&search.statuses, row.status.label()))
        .cloned()
        .collect();
    rows.sort_by(|a, b| match key {
        Column::Code => compare(a.code.as_ref(), b.code.as_ref(), order),
        Column::Name => compare(Some(&a.name), Some(&b.name), order),
        Column::Account => compare(Some(&a.account), Some(&b.account), order),
        Column::Quantity => compare(a.quantity(), b.quantity(), order),
        Column::Price => compare(a.price(), b.price(), order),
        Column::PriceDate => compare(a.price_date(), b.price_date(), order),
        Column::Unrealized => compare(a.unrealized, b.unrealized, order),
        Column::Realized => compare(a.realized, b.realized, order),
        Column::Dividends => compare(Some(a.dividends), Some(b.dividends), order),
        Column::Total => compare(a.total, b.total, order),
    });
    rows
}

/// 一覧に出ている値だけを足した合計。1件も値が無い列は無い
#[derive(Clone, Debug, PartialEq)]
pub struct Totals {
    pub count: usize,
    pub unrealized: Option<Decimal>,
    pub realized: Option<Decimal>,
    pub dividends: Decimal,
    pub total: Option<Decimal>,
    /// 通算を出せず、通算の合計に入れていない件数
    pub excluded: usize,
}

pub fn totals(rows: &[Row]) -> Totals {
    let sum = |value: fn(&Row) -> Option<Decimal>| {
        rows.iter()
            .filter_map(value)
            .reduce(|total, value| total + value)
    };
    Totals {
        count: rows.len(),
        unrealized: sum(|r| r.unrealized),
        realized: sum(|r| r.realized),
        dividends: rows.iter().map(|r| r.dividends).sum(),
        total: sum(|r| r.total),
        excluded: rows.iter().filter(|r| r.total.is_none()).count(),
    }
}

pub fn specific_losses(rows: &[Row]) -> HashSet<RowKey> {
    rows.iter()
        .filter(|row| row.is_specific_loss())
        .map(|row| row.key.clone())
        .collect()
}

/// 全部選んであれば外し、そうでなければ選ぶ。ほかの選択は変えない
pub fn toggle(selected: &mut HashSet<RowKey>, keys: HashSet<RowKey>) {
    if keys.is_subset(selected) {
        selected.retain(|key| !keys.contains(key));
    } else {
        selected.extend(keys);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sale {
    pub count: usize,
    pub value: Decimal,
    /// 戻るときは負
    pub tax: Option<Decimal>,
    /// 受渡が翌年になるときの年
    pub next_tax_year: Option<i32>,
    pub proceeds: Option<Decimal>,
    /// 選んだ行の通算損益から、増減する税金を引いた額
    pub total: Option<Decimal>,
}

/// 選んだ行を全部売った場合。1件も選んでいなければ無い
pub fn sale(
    report: &SecurityPerformanceResponse,
    date: &str,
    after_close: bool,
    rows: &[Row],
    selected: &HashSet<RowKey>,
) -> Option<Sale> {
    let chosen: Vec<_> = rows
        .iter()
        .filter(|row| row.selectable() && selected.contains(&row.key))
        .collect();
    if chosen.is_empty() {
        return None;
    }
    let holdings = || {
        chosen.iter().flat_map(|row| {
            let kind = if row.key.domestic {
                SecurityKind::DomesticStock
            } else {
                SecurityKind::MutualFund
            };
            row.holdings.iter().map(move |holding| (kind, holding))
        })
    };
    let value = chosen.iter().filter_map(|row| row.market()).sum();
    let tax = report.current_year_tax_change(date, after_close, holdings());
    let this_year = shared::format::date_parts(date).map(|(year, _, _)| year);
    let next_tax_year = tax.and_then(|_| {
        holdings()
            .filter(|(_, holding)| holding.account.is_specific())
            .filter_map(|(kind, _)| security_performance::settlement_year(date, after_close, kind))
            .max()
            .filter(|&year| this_year.is_some_and(|this_year| year > this_year))
    });
    let total: Option<Decimal> = chosen.iter().map(|row| row.total).sum();
    Some(Sale {
        count: chosen.len(),
        value,
        tax,
        next_tax_year,
        proceeds: tax.map(|tax| value - tax),
        total: total.zip(tax).map(|(total, tax)| total - tax),
    })
}

#[cfg(test)]
mod tests;
