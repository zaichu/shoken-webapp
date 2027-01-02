use std::collections::HashMap;

use rust_decimal::Decimal;
use shared::normalize::normalize_display_name;

use crate::api::dto::{DividendSummary, DomesticStock};
use crate::features::receipts::fills;
use crate::features::receipts::model;
use crate::features::receipts::{ReceiptCell, ReceiptsTab};
use crate::support::list_search::group_key;
use crate::support::list_search::group_key::GroupKeyRule;
use crate::support::list_search::support;
use crate::ui::labels;

use super::{ReceiptRow, ReceiptRowData};

#[derive(Debug, PartialEq)]
pub(crate) struct TableRow {
    pub cells: Vec<ReceiptCell>,
    pub amounts: (Decimal, Decimal, Decimal),
    pub fills: Vec<DomesticStock>,
}

impl TableRow {
    pub(crate) fn new(row: &impl ReceiptRowData) -> Self {
        Self {
            cells: row.cells(),
            amounts: row.summary_amounts(),
            fills: Vec::new(),
        }
    }

    pub(crate) fn sale(sale: fills::Sale) -> Self {
        let mut row = Self::new(&sale.total);
        if sale
            .fills
            .iter()
            .any(|fill| fill.purchase_price != sale.total.purchase_price)
        {
            for (cell, column) in row
                .cells
                .iter_mut()
                .zip(ReceiptsTab::DomesticStock.columns())
            {
                if column.header == labels::ACQUISITION_PRICE {
                    *cell = ReceiptCell::Text(labels::MULTIPLE_PRICES.to_owned());
                }
            }
        }
        row.fills = sale.fills;
        row
    }
}

#[derive(PartialEq)]
pub(crate) struct TableGroup {
    pub(crate) label: String,
    pub(crate) has_year: bool,
    pub(crate) summary_values: [Decimal; 3],
    pub(crate) rows: Vec<TableRow>,
}

pub(crate) use crate::support::period::group_label;

pub(super) fn sorted_rows(
    rows: &[ReceiptRow],
    order: crate::features::receipts::filter::ReceiptSortOrder,
) -> Vec<ReceiptRow> {
    let mut sorted = rows.to_vec();
    sorted.sort_by(|a, b| b.date().cmp(a.date()));
    if order == crate::features::receipts::filter::ReceiptSortOrder::Oldest {
        sorted.reverse();
    }
    sorted
}

pub(super) fn summarize_groups(
    sorted: &[ReceiptRow],
    key: impl Fn(&ReceiptRow) -> String,
    descending: bool,
) -> Vec<TableGroup> {
    support::group_and_summarize(
        sorted,
        &key,
        &[
            |row: &ReceiptRow| row.summary_amounts().0,
            |row: &ReceiptRow| row.summary_amounts().1,
            |row: &ReceiptRow| row.summary_amounts().2,
        ],
        descending,
    )
    .into_iter()
    .map(|summary| {
        table_group(
            &summary.filter,
            std::array::from_fn(|i| summary.values[i]),
            summary
                .rows
                .into_iter()
                .map(|index| TableRow::new(&sorted[index]))
                .collect(),
        )
    })
    .collect()
}

fn table_group(key: &str, summary_values: [Decimal; 3], rows: Vec<TableRow>) -> TableGroup {
    TableGroup {
        label: group_label(key),
        has_year: crate::support::period::is_date_group_key(key),
        summary_values,
        rows,
    }
}

pub(super) fn totals_from_amounts<S>(
    rows: &[ReceiptRow],
    build: impl Fn((Decimal, Decimal, Decimal)) -> S,
) -> S {
    let mut sum = (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO);
    for row in rows {
        let (a, b, c) = row.summary_amounts();
        sum = (sum.0 + a, sum.1 + b, sum.2 + c);
    }
    build(sum)
}

pub(crate) fn dividend_totals(rows: &[ReceiptRow]) -> DividendSummary {
    totals_from_amounts(rows, |(before_tax, taxes, net)| DividendSummary {
        total_dividends_before_tax: before_tax,
        total_taxes: taxes,
        total_net_amount_received: net,
    })
}

pub(super) fn dividend_table_groups(
    rows: &[ReceiptRow],
    all_rows: &[ReceiptRow],
    query: &str,
    order: crate::features::receipts::filter::ReceiptSortOrder,
) -> Vec<TableGroup> {
    let sorted = sorted_rows(rows, order);
    // 同じ銘柄コードでも新しい行の銘柄名を優先する。絞り込み前の全行から引く
    let mut latest: HashMap<&str, (&str, &str)> = HashMap::new();
    for row in all_rows {
        if row.code().is_empty() {
            continue;
        }
        match latest.get_mut(row.code()) {
            Some(entry) if row.date() > entry.0 => {
                *entry = (row.date(), row.name());
            }
            None => {
                latest.insert(row.code(), (row.date(), row.name()));
            }
            _ => {}
        }
    }
    let is_renamed = super::renamed_funds(all_rows);
    let security_key = |row: &ReceiptRow| {
        if is_renamed(row) {
            return normalize_display_name(row.current_fund_name().unwrap_or_else(|| row.name()));
        }
        let name = latest
            .get(row.code())
            .map_or_else(|| row.name().to_string(), |(_, name)| (*name).to_string());
        // 見出しは半角化して出すのでキーも揃え、全角・半角だけ違う名が別コード間で分かれないようにする
        normalize_display_name(&name)
    };
    let rules = [
        GroupKeyRule {
            test: &|row: &ReceiptRow, token| {
                row.code().to_lowercase() == token
                    || normalize_display_name(row.name()).to_lowercase() == token
                    || (is_renamed(row) && security_key(row).to_lowercase().contains(token))
            },
            key_fn: &security_key,
        },
        GroupKeyRule {
            test: &|row: &ReceiptRow, token| {
                normalize_display_name(row.product()).to_lowercase() == token
            },
            key_fn: &|row: &ReceiptRow| normalize_display_name(row.product()),
        },
        GroupKeyRule {
            test: &|row: &ReceiptRow, token| {
                normalize_display_name(row.account()).to_lowercase() == token
            },
            key_fn: &|row: &ReceiptRow| normalize_display_name(row.account()),
        },
    ];
    let key = group_key::create_group_key_fn(
        query,
        |row| model::create_year_month_key(row.date()),
        &rules,
    );
    summarize_groups(
        &sorted,
        key,
        order == crate::features::receipts::filter::ReceiptSortOrder::Newest,
    )
}

pub(super) fn domestic_table_groups(
    rows: &[ReceiptRow],
    order: crate::features::receipts::filter::ReceiptSortOrder,
) -> Vec<TableGroup> {
    let sorted = sorted_rows(rows, order);
    sorted
        .chunk_by(|a, b| a.date().get(..7) == b.date().get(..7))
        .map(|month| {
            let totals = ReceiptsTab::DomesticStock.client_summary_triple(month);
            table_group(
                &model::create_year_month_key(month[0].date()),
                totals,
                fills::merge(month)
                    .into_iter()
                    .map(TableRow::sale)
                    .collect(),
            )
        })
        .collect()
}

pub(super) fn mutual_fund_table_groups(
    rows: &[ReceiptRow],
    query: &str,
    order: crate::features::receipts::filter::ReceiptSortOrder,
) -> Vec<TableGroup> {
    let sorted = sorted_rows(rows, order);
    let rules = [GroupKeyRule {
        test: &|row: &ReceiptRow, token| {
            normalize_display_name(row.name())
                .to_lowercase()
                .contains(token)
                || row
                    .current_fund_name()
                    .is_some_and(|name| normalize_display_name(name).to_lowercase().contains(token))
        },
        // 見出しは半角化して出すのでキーも揃え、全角・半角だけ違う名をまとめる
        key_fn: &|row: &ReceiptRow| {
            normalize_display_name(row.current_fund_name().unwrap_or_else(|| row.name()))
        },
    }];
    let key = group_key::create_group_key_fn(
        query,
        |row| model::create_year_month_key(row.date()),
        &rules,
    );
    summarize_groups(
        &sorted,
        key,
        order == crate::features::receipts::filter::ReceiptSortOrder::Newest,
    )
}
