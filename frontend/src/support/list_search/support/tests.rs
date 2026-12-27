use super::*;
use crate::support::list_search;
use rust_decimal_macros::dec;

#[derive(Clone)]
struct Item {
    category: &'static str,
    date: &'static str,
    amount: Decimal,
    tax: Decimal,
}

#[test]
fn unique_values_preserve_whitespace_and_distinct_raw_values() {
    assert_eq!(
        list_search::get_unique_values(&[" 特定 ", "特定", " 特定 ", "\u{feff}", "　", ""], |r| r),
        vec![" 特定 ", "特定"]
    );
}

fn summary_data() -> Vec<Item> {
    [
        ("2023-01-01", "A", 100),
        ("2023-01-02", "A", 200),
        ("2023-02-01", "B", 300),
        ("2023-02-15", "C", 400),
    ]
    .into_iter()
    .map(|(date, category, amount)| Item {
        date,
        category,
        amount: Decimal::from(amount),
        tax: Decimal::from(amount) / dec!(10),
    })
    .collect()
}
const FIELDS: &[fn(&Item) -> Decimal] = &[|r| r.amount, |r| r.tax];
fn summary(filter: &str, amount: i32, tax: i32, rows: &[usize]) -> GroupSummary {
    GroupSummary {
        filter: filter.into(),
        values: vec![amount.into(), tax.into()],
        rows: rows.to_vec(),
    }
}
#[test]
fn groups_month_descending() {
    assert_eq!(
        group_and_summarize(&summary_data(), |r| r.date[..7].into(), FIELDS, true),
        vec![
            summary("2023-02", 700, 70, &[2, 3]),
            summary("2023-01", 300, 30, &[0, 1])
        ]
    );
}
#[test]
fn groups_category() {
    let mut rows = summary_data();
    rows.reverse();
    assert_eq!(
        group_and_summarize(&rows, |r| r.category.into(), FIELDS, false),
        vec![
            summary("A", 300, 30, &[2, 3]),
            summary("B", 300, 30, &[1]),
            summary("C", 400, 40, &[0])
        ]
    );
}
fn check_group_order(desc: bool, expected: &[&str]) {
    let source = summary_data();
    let rows = vec![
        source[2].clone(),
        source[0].clone(),
        source[3].clone(),
        source[1].clone(),
    ];
    let original: Vec<_> = rows.iter().map(|r| r.date).collect();
    let groups = group_and_summarize(&rows, |r| r.category.into(), FIELDS, desc);
    assert_eq!(
        groups.iter().map(|r| r.filter.as_str()).collect::<Vec<_>>(),
        expected
    );
    assert_eq!(
        groups.iter().find(|r| r.filter == "A"),
        Some(&summary("A", 300, 30, &[1, 3]))
    );
    assert_eq!(rows.iter().map(|r| r.date).collect::<Vec<_>>(), original);
}
#[test]
fn groups_input_order_independent_ascending() {
    check_group_order(false, &["A", "B", "C"]);
}
#[test]
fn groups_input_order_independent_descending() {
    check_group_order(true, &["C", "B", "A"]);
}
#[test]
fn groups_search_query() {
    assert_eq!(
        group_and_summarize(&summary_data(), |_| "search".into(), FIELDS, false),
        vec![summary("search", 1000, 100, &[0, 1, 2, 3])]
    );
}
