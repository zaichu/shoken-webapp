use super::*;

fn report() -> SecurityPerformanceResponse {
    serde_json::from_str(
        r#"{
        "securities": [],
        "account_rows": [
            {"account":"特定","security_code":"9901","security_name":"架空工業","kind":"domestic_stock",
             "net_dividends":100,"return_of_capital":0,"gross_sales":1200,"realized_pnl":500,"sale_taxes":100,"holdings":[]},
            {"account":"特定","security_code":"9902","security_name":"架空商事","kind":"domestic_stock",
             "net_dividends":500,"return_of_capital":0,"gross_sales":1100,"realized_pnl":100,"sale_taxes":0,"holdings":[
                {"account":"特定","shares":100,"unit_price":200,"market_value":20000,"purchase_amount":21000,"price_as_of":"2026-06-09"}]},
            {"account":"NISA成長投資枠","security_code":"9902","security_name":"架空商事","kind":"domestic_stock",
             "net_dividends":0,"return_of_capital":0,"gross_sales":null,"realized_pnl":0,"sale_taxes":0,"holdings":[
                {"account":"NISA成長投資枠","shares":150,"unit_price":200,"market_value":30000,"purchase_amount":32000,"price_as_of":"2026-06-08"}]},
            {"account":null,"security_code":"9902","security_name":"架空商事","kind":"domestic_stock",
             "net_dividends":70,"return_of_capital":0,"gross_sales":null,"realized_pnl":0,"sale_taxes":0,"holdings":[]},
            {"account":"特定","security_code":null,"security_name":"架空投信","kind":"mutual_fund",
             "net_dividends":0,"return_of_capital":0,"gross_sales":null,"realized_pnl":0,"sale_taxes":0,"holdings":[
                {"account":"特定","shares":10000,"unit_price":null,"market_value":null,"purchase_amount":39500,"price_as_of":null}]},
            {"account":null,"security_code":"9903","security_name":"架空水産","kind":"domestic_stock",
             "net_dividends":30,"return_of_capital":0,"gross_sales":null,"realized_pnl":0,"sale_taxes":0,"holdings":[]}
        ],
        "current_year_taxable_realized_pnl":10000,"current_year_taxable_dividends":0,
        "first_dividend_date":null,"first_trade_date":null
    }"#,
    )
    .unwrap()
}

const SOLD: usize = 0;
const SPECIFIC: usize = 1;
const NISA: usize = 2;
const UNDECIDED: usize = 3;
const FUND: usize = 4;

fn search(text: &str, statuses: &[Status]) -> AssetSearch {
    AssetSearch {
        text: text.to_owned(),
        statuses: statuses.iter().map(|s| s.label().to_owned()).collect(),
        ..AssetSearch::default()
    }
}

fn keys(rows: &[Row], indexes: &[usize]) -> HashSet<RowKey> {
    indexes.iter().map(|&i| rows[i].key.clone()).collect()
}

fn sell(report: &SecurityPerformanceResponse, date: &str, closed: bool, ids: &[usize]) -> Sale {
    let rows = account_rows(report);
    sale(report, date, closed, &rows, &keys(&rows, ids)).unwrap()
}

#[test]
fn row_adds_up_from_left_to_right_and_missing_price_has_no_total() {
    let rows = account_rows(&report());
    let specific = &rows[SPECIFIC];
    assert_eq!(specific.unrealized, Some((-1000).into()));
    assert_eq!(specific.realized, Some(100.into()));
    assert_eq!(specific.dividends, 500.into());
    assert_eq!(specific.total, Some((-400).into()));
    assert_eq!(rows[SOLD].unrealized, None);
    assert_eq!(rows[SOLD].realized, Some(400.into()));
    assert_eq!(rows[SOLD].total, Some(500.into()));
    assert_eq!(rows[NISA].realized, None);
    let fund = &rows[FUND];
    assert_eq!((fund.unrealized, fund.total), (None, None));
    assert_eq!(fund.missing_reason(), Some(labels::NO_PRICE));
    assert!(!fund.selectable());
}

#[test]
fn totals_match_the_sum_of_the_rows_and_leave_out_unknown_ones() {
    let rows = account_rows(&report());
    let all = totals(&rows);
    assert_eq!(all.unrealized, Some((-3000).into()));
    assert_eq!(all.realized, Some(500.into()));
    assert_eq!(all.dividends, 700.into());
    assert_eq!(all.total, Some((-1800).into()));
    let fund = totals(&rows[FUND..=FUND]);
    assert_eq!(
        (fund.unrealized, fund.realized, fund.total),
        (None, None, None)
    );
}

#[test]
fn undecided_dividends_follow_the_security_and_count_once() {
    let rows = account_rows(&report());
    assert_eq!(rows[UNDECIDED].account, labels::ACCOUNT_UNDECIDED);
    assert_eq!(rows[UNDECIDED].status, Status::Held);
    assert_eq!(rows[5].status, Status::DividendsOnly);
    let held = visible(
        &rows,
        &search("9902", &[Status::Held]),
        Column::Total,
        SortOrder::Asc,
    );
    assert_eq!(held.len(), 3);
    assert_eq!(totals(&held).dividends, 570.into());
}

#[test]
fn conditions_combine_and_unknown_values_sort_last_both_ways() {
    let rows = account_rows(&report());
    let names = |search: &AssetSearch, order| -> Vec<_> {
        visible(&rows, search, Column::Total, order)
            .into_iter()
            .map(|r| (r.name, r.account))
            .collect()
    };
    let held = search("", &[Status::Held]);
    assert_eq!(names(&held, SortOrder::Asc)[0].1, "NISA成長");
    assert_eq!(names(&held, SortOrder::Asc)[3].0, "架空投信");
    assert_eq!(names(&held, SortOrder::Desc)[3].0, "架空投信");
    assert_eq!(names(&search("", &[Status::Sold]), SortOrder::Asc).len(), 1);
    assert_eq!(names(&search("特定 商事", &[]), SortOrder::Asc).len(), 1);
    let by_account = AssetSearch {
        accounts: vec!["特定".into()],
        ..held
    };
    assert_eq!(names(&by_account, SortOrder::Asc).len(), 2);
}

#[test]
fn returned_capital_is_not_income_and_unknown_return_hides_only_the_total() {
    let mut data = report();
    let fund = &mut data.account_rows[FUND].performance;
    fund.net_dividends = 5000.into();
    fund.return_of_capital = Some(2000.into());
    fund.holdings[0].market_value = Some(40000.into());
    let row = &account_rows(&data)[FUND];
    assert_eq!((row.dividends, row.returned), (3000.into(), 2000.into()));
    assert_eq!(row.total, Some(3500.into()));

    data.account_rows[FUND].performance.return_of_capital = None;
    let row = &account_rows(&data)[FUND];
    assert_eq!((row.dividends, row.total), (5000.into(), None));
    assert_eq!(row.missing_reason(), Some(labels::RETURN_UNKNOWN));
    assert!(row.selectable());
}

#[test]
fn outdated_holding_hides_its_quantity_and_cannot_be_sold() {
    let mut data = report();
    let holding = &mut data.account_rows[SPECIFIC].performance.holdings[0];
    holding.is_stale = true;
    holding.market_value = None;
    let row = &account_rows(&data)[SPECIFIC];
    assert_eq!(
        (row.quantity(), row.purchase(), row.price()),
        (None, None, None)
    );
    assert_eq!(row.missing_reason(), Some(labels::HOLDING_OUTDATED));
    assert!(!row.selectable());
}

#[test]
fn undated_price_leaves_the_row_without_a_date() {
    let mut data = report();
    assert_eq!(
        account_rows(&data)[SPECIFIC].price_date(),
        Some("2026-06-09")
    );
    data.account_rows[SPECIFIC].performance.holdings[0].price_as_of = None;
    assert_eq!(account_rows(&data)[SPECIFIC].price_date(), None);
}

#[test]
fn each_sort_option_can_be_identified_by_its_value_and_label() {
    for texts in [
        Column::ALL.map(Column::value),
        Column::ALL.map(|column| column.label_in(AssetKind::All)),
        Column::ALL.map(|column| column.label_in(AssetKind::Stock)),
        Column::ALL.map(|column| column.label_in(AssetKind::Fund)),
    ] {
        assert_eq!(HashSet::from(texts).len(), Column::ALL.len());
    }
}

#[test]
fn losses_are_taken_only_from_specific_accounts_and_toggle_keeps_other_picks() {
    let rows = account_rows(&report());
    let losses = specific_losses(&rows);
    assert_eq!(losses, keys(&rows, &[SPECIFIC]));
    let mut selected = keys(&rows, &[NISA]);
    toggle(&mut selected, losses.clone());
    assert_eq!(selected, keys(&rows, &[SPECIFIC, NISA]));
    toggle(&mut selected, losses);
    assert_eq!(selected, keys(&rows, &[NISA]));
}

#[test]
fn sale_adds_the_tax_change_to_proceeds_and_total() {
    let data = report();
    let rows = account_rows(&data);
    assert_eq!(
        sale(&data, "2026-06-10", false, &rows, &HashSet::new()),
        None
    );
    assert_eq!(
        sale(
            &data,
            "2026-06-10",
            false,
            &rows,
            &keys(&rows, &[FUND, SOLD])
        ),
        None
    );
    let specific = sell(&data, "2026-06-10", false, &[SPECIFIC]);
    assert_eq!(specific.tax, Some((-203).into()));
    assert_eq!(specific.proceeds, Some(20203.into()));
    assert_eq!(specific.total, Some((-197).into()));
    let both = sell(&data, "2026-06-10", false, &[SPECIFIC, NISA, FUND]);
    assert_eq!((both.count, both.value), (2, 50000.into()));
    assert_eq!(both.proceeds, Some(50203.into()));
    assert_eq!(both.total, Some((-2197).into()));
}

#[test]
fn general_account_hides_tax_proceeds_and_total() {
    let mut data = report();
    data.account_rows[NISA].performance.holdings[0].account = "一般口座".parse().unwrap();
    assert_eq!(
        sell(&data, "2026-06-10", false, &[SPECIFIC]).proceeds,
        Some(20203.into())
    );
    let mixed = sell(&data, "2026-06-10", false, &[SPECIFIC, NISA]);
    assert_eq!((mixed.tax, mixed.proceeds, mixed.total), (None, None, None));
    assert_eq!(mixed.value, 50000.into());
}

#[test]
fn next_tax_year_is_named_only_for_taxable_sales_settled_next_year() {
    let mut data = report();
    data.next_year_taxable_realized_pnl = Some(300.into());
    data.next_year_taxable_dividends = Some(200.into());
    let year = |closed, ids: &[usize]| sell(&data, "2026-12-28", closed, ids).next_tax_year;
    assert_eq!(year(false, &[SPECIFIC]), None);
    assert_eq!(year(true, &[SPECIFIC]), Some(2027));
    assert_eq!(year(true, &[NISA]), None);
    assert_eq!(
        sell(&data, "2026-12-28", true, &[SPECIFIC]).tax,
        Some((-101).into())
    );
}

#[test]
fn taxable_fund_near_the_year_end_makes_the_tax_uncertain() {
    let mut data = report();
    data.next_year_taxable_realized_pnl = Some(300.into());
    data.next_year_taxable_dividends = Some(200.into());
    data.account_rows[FUND].performance.holdings[0].market_value = Some(38500.into());
    let mixed = sell(&data, "2026-12-28", false, &[SPECIFIC, FUND]);
    assert_eq!(
        (mixed.value, mixed.tax, mixed.next_tax_year),
        (58500.into(), None, None)
    );
    data.account_rows[FUND].performance.holdings[0].account = "NISA".parse().unwrap();
    assert_eq!(
        sell(&data, "2026-12-28", false, &[SPECIFIC, FUND]).proceeds,
        Some(58703.into())
    );
}
