use std::collections::HashMap;

use rust_decimal::Decimal;
use shared::normalize::normalize_display_name;

use crate::api::dto::DividendSummary;
use crate::features::receipts::model;
use crate::features::receipts::{ReceiptCell, ReceiptsTab};
use crate::settings;
use crate::support::list_search::group_key;
use crate::support::list_search::group_key::GroupKeyRule;
use crate::support::list_search::support;
use crate::ui::labels;

use super::ReceiptRow;

/// 表の1グループ。行識別子は保存済み行の id。
pub(crate) struct TableGroup {
    pub(crate) label: String,
    pub(crate) summary: Vec<String>,
    pub(crate) summary_values: Vec<Decimal>,
    pub(crate) rows: Vec<(Option<String>, String, Vec<ReceiptCell>)>,
    pub(crate) row_amounts: Vec<(Decimal, Decimal, Decimal)>,
}

// 検索語が銘柄名・口座などに一致したグループはキーが日付形にならない
pub(crate) fn is_date_group_key(key: &str) -> bool {
    (key.len() == 7 || key.len() == 10)
        && key.bytes().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

pub(crate) fn group_label(key: &str) -> String {
    if !is_date_group_key(key) {
        return normalize_display_name(key);
    }
    let parts: Vec<_> = key.split('-').collect();
    match parts.as_slice() {
        [year, month, day] => labels::receipt_year_month_day_label(
            year,
            month.parse::<u32>().unwrap_or(0),
            day.parse::<u32>().unwrap_or(0),
        ),
        [year, month] => labels::receipt_year_month_label(year, month.parse::<u32>().unwrap_or(0)),
        _ => key.to_string(),
    }
}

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

pub(super) fn row_tuple(row: &ReceiptRow) -> (Option<String>, String, Vec<ReceiptCell>) {
    (Some(row.id().to_string()), row.raw_key(), row.cells())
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
            summary.values,
            summary.rows.into_iter().map(|index| &sorted[index]),
        )
    })
    .collect()
}

fn table_group<'a>(
    key: &str,
    summary_values: Vec<Decimal>,
    items: impl Iterator<Item = &'a ReceiptRow>,
) -> TableGroup {
    let (rows, row_amounts) = items
        .map(|row| (row_tuple(row), row.summary_amounts()))
        .unzip();
    TableGroup {
        label: group_label(key),
        summary: summary_values
            .iter()
            .copied()
            .map(settings::format_amount)
            .collect(),
        summary_values,
        rows,
        row_amounts,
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
    let security_key = |row: &ReceiptRow| {
        let name = latest
            .get(row.code())
            .map_or_else(|| row.name().to_string(), |(_, name)| (*name).to_string());
        // 見出しは半角化して出すのでキーも揃え、全角・半角だけ違う名が別コード間で分かれないようにする
        normalize_display_name(&name)
    };
    let rules = [
        GroupKeyRule {
            test: |row: &ReceiptRow, token| {
                row.code().to_lowercase() == token
                    || normalize_display_name(row.name()).to_lowercase() == token
            },
            key_fn: &security_key,
        },
        GroupKeyRule {
            test: |row: &ReceiptRow, token| {
                normalize_display_name(row.product()).to_lowercase() == token
            },
            key_fn: &|row: &ReceiptRow| normalize_display_name(row.product()),
        },
        GroupKeyRule {
            test: |row: &ReceiptRow, token| {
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
                totals.to_vec(),
                month.iter(),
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
        test: |row: &ReceiptRow, token| {
            normalize_display_name(row.name())
                .to_lowercase()
                .contains(token)
        },
        // 見出しは半角化して出すのでキーも揃え、全角・半角だけ違う名をまとめる
        key_fn: &|row: &ReceiptRow| normalize_display_name(row.name()),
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
