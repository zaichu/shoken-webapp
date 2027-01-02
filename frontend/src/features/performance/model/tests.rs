use super::*;

fn report() -> SecurityPerformanceResponse {
    serde_json::from_str(
        r#"{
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
        "current_year_taxable_realized_pnl":10000,"current_year_taxable_dividends":0
    }"#,
    )
    .unwrap()
}

const SOLD: usize = 0;
const SPECIFIC: usize = 1;
const NISA: usize = 2;
const UNDECIDED: usize = 3;
const FUND: usize = 4;
const DIVIDENDS_ONLY: usize = 5;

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
fn renamed_fund_is_found_in_fund_tab_by_previous_name() {
    use shared::fund_name;
    let mut data = report();
    data.account_rows[FUND].performance.security_name = fund_name::CURRENT.into();
    let rows = account_rows(&data);
    let query = search(fund_name::PREVIOUS, &[]);
    let filtered = matching(&rows, &query)
        .filter(|row| in_kind(row, AssetKind::Fund))
        .collect::<Vec<_>>();
    assert_eq!(filtered, [&rows[FUND]]);
}

#[test]
fn stock_profit_subtracts_the_original_cost_from_the_yen_value() {
    let mut data = report();
    let holding = &mut data.account_rows[SPECIFIC].performance.holdings[0];
    holding.market_value = Some(Decimal::from(302));
    holding.purchase_amount = Decimal::new(3005, 1);
    let rows = account_rows(&data);
    assert_eq!(rows[SPECIFIC].unrealized, Some(Decimal::from(2)));
}

#[test]
fn stock_yen_rounding_applies_to_sale_and_tax() {
    let mut data = report();
    data.current_year_taxable_realized_pnl = Decimal::ZERO;
    let stock = data.account_rows[SPECIFIC].clone();
    data.account_rows = [("9911", 3), ("9912", 5)]
        .map(|(code, shares)| {
            let mut row = stock.clone();
            row.performance.security_code = Some(code.to_owned());
            let h = &mut row.performance.holdings[0];
            h.shares = shares.into();
            h.unit_price = Some(Decimal::new(1005, 1));
            h.market_value = Some(if shares == 3 { 302.into() } else { 503.into() });
            h.purchase_amount = h.shares * Decimal::ONE_HUNDRED + Decimal::new(5, 1);
            row
        })
        .to_vec();
    assert_eq!(
        totals(&account_rows(&data), false).unrealized,
        Some(Decimal::from(5))
    );
    let result = sell(&data, "2026-06-10", false, &[0, 1]);
    assert_eq!(result.value, Decimal::from(805));
    assert_eq!(result.tax, Some(Decimal::ONE));
    assert_eq!(result.proceeds, Some(Decimal::from(804)));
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
    let all = totals(&rows, false);
    assert_eq!(all.unrealized, Some((-3000).into()));
    assert_eq!(all.realized, Some(500.into()));
    assert_eq!(all.dividends, 700.into());
    assert_eq!(all.total, Some((-1800).into()));
    let fund = totals(&rows[FUND..=FUND], false);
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
    assert_eq!(rows[DIVIDENDS_ONLY].status, Status::DividendsOnly);
    let held = visible(
        &rows,
        &search("9902", &[Status::Held]),
        Column::Total,
        SortOrder::Asc,
    );
    assert_eq!(held.len(), 3);
    assert_eq!(totals(&held, false).dividends, 570.into());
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
fn switching_to_funds_replaces_only_an_unavailable_sort() {
    let funds = Column::for_kind(AssetKind::Fund);
    assert!(!funds.contains(&Column::Code));
    assert_eq!(funds.len() + 1, Column::for_kind(AssetKind::Stock).len());
    let default = Column::valid_sort(AssetKind::Fund, None, None);
    assert!(funds.contains(&default.0));
    for order in [SortOrder::Asc, SortOrder::Desc] {
        for key in Column::ALL {
            let sort = Column::valid_sort(AssetKind::Fund, Some(key), Some(order));
            assert_eq!(
                sort,
                if key == Column::Code {
                    default
                } else {
                    (key, order)
                }
            );
        }
    }
}

#[test]
fn each_sort_option_can_be_identified_by_its_value_and_label() {
    for texts in [
        Column::ALL.map(Column::value),
        Column::ALL.map(|column| column.label_in(AssetKind::All, false)),
        Column::ALL.map(|column| column.label_in(AssetKind::Stock, false)),
        Column::ALL.map(|column| column.label_in(AssetKind::Fund, false)),
    ] {
        assert_eq!(HashSet::from(texts).len(), Column::ALL.len());
    }
}

#[test]
fn losses_are_taken_only_from_specific_accounts_and_toggle_keeps_other_picks() {
    let rows = account_rows(&report());
    let losses = specific_losses(&rows, &AssetSearch::default());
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

fn period_report() -> SecurityPerformanceResponse {
    use shared::security_performance::PeriodPerformance;
    let mut data = report();
    let period = |pnl: Option<i32>, net: i32, capital: Option<i32>| {
        Some(PeriodPerformance {
            realized_pnl_after_tax: pnl.map(Into::into),
            net_dividends: net.into(),
            return_of_capital: capital.map(Into::into),
        })
    };
    data.account_rows[SOLD].period = period(Some(0), 0, Some(0));
    data.account_rows[SPECIFIC].period = period(Some(-200), 50, Some(0));
    data.account_rows[UNDECIDED].period = period(None, 30, Some(0));
    data.account_rows[FUND].period = period(None, 400, Some(100));
    data
}

#[test]
fn period_including_today_keeps_holdings_and_uses_only_settled_amounts() {
    let data = period_report();
    let rows = period_rows(&data, "2026-06-10..", "2026-06-10");
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[SOLD].realized, Some(Decimal::ZERO));
    assert_eq!(rows[SOLD].total, Some(Decimal::ZERO));
    assert_eq!(rows[NISA].realized, None);
    assert_eq!(rows[NISA].total, None);
    assert_eq!(rows[SPECIFIC].total, Some((-150).into()));
    assert_eq!(rows[UNDECIDED].total, None);
    assert_eq!(rows[FUND].returned, 100.into());
    assert_eq!(rows[FUND].total, None);
    let sum = totals(&rows, true);
    assert_eq!(sum.unrealized, Some((-3000).into()));
    assert_eq!(sum.realized, Some((-200).into()));
    assert_eq!(sum.dividends, 380.into());
    assert_eq!(sum.total, Some(180.into()));
}

#[test]
fn period_total_distinguishes_no_activity_from_breaking_even() {
    let rows = period_rows(&period_report(), "2026-06-10..", "2026-06-10");
    let held = totals(&rows[NISA..=NISA], true);
    assert_eq!(held.realized, None);
    assert_eq!(held.dividends, Decimal::ZERO);
    assert_eq!(held.total, None);
    let sold = totals(&rows[SOLD..=SOLD], true);
    assert_eq!(sold.realized, Some(Decimal::ZERO));
    assert_eq!(sold.total, Some(Decimal::ZERO));
}

#[test]
fn dividends_without_a_sale_count_towards_the_period_total_but_not_row_totals() {
    let mut data = period_report();
    data.account_rows[SOLD].period = data.account_rows[UNDECIDED].period.clone();
    data.account_rows[DIVIDENDS_ONLY].period = data.account_rows[UNDECIDED].period.clone();
    let rows = period_rows(&data, "2025", "2026-06-10");
    let unsold = visible(
        &rows,
        &search("", &[Status::Sold, Status::DividendsOnly]),
        Column::Total,
        SortOrder::Asc,
    );
    assert_eq!(unsold.len(), 2);
    assert!(unsold.iter().all(|row| row.total.is_none()));
    let sum = totals(&unsold, true);
    assert_eq!(sum.realized, None);
    assert_eq!(sum.dividends, 60.into());
    assert_eq!(sum.total, Some(60.into()));

    let lifetime = period_rows(&data, "", "2026-06-10");
    assert_eq!(lifetime[SOLD].total, Some(500.into()));
    assert_eq!(lifetime[DIVIDENDS_ONLY].total, Some(30.into()));
    assert_eq!(lifetime[NISA].total, Some((-2000).into()));
}

#[test]
fn confirmed_totals_sort_missing_sales_last_in_both_directions() {
    let rows = period_rows(&period_report(), "2026", "2026-06-10");
    for order in [SortOrder::Asc, SortOrder::Desc] {
        let sorted = visible(&rows, &AssetSearch::default(), Column::Total, order);
        assert!(sorted[..2].iter().all(|row| row.total.is_some()));
        assert!(sorted[2..].iter().all(|row| row.total.is_none()));
    }
}

#[test]
fn past_period_requires_activity_and_disables_selection_without_hiding_prices() {
    let mut data = period_report();
    data.account_rows[FUND].performance.holdings[0].market_value = Some(40000.into());
    let original = account_rows(&data);
    let fund = data.account_rows[FUND].period.as_mut().unwrap();
    fund.realized_pnl_after_tax = Some(100.into());
    fund.return_of_capital = None;
    let rows = period_rows(&data, "2025", "2026-06-10");
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|row| row.unrealized.is_none()));
    assert_eq!(totals(&rows, true).unrealized, None);
    assert_eq!(rows[1].price(), Some(200.into()));
    assert!(rows.iter().all(|row| !row.selectable()));
    assert_eq!(rows[3].total, None);
    assert_eq!(rows[3].missing_reason(), Some(labels::RETURN_UNKNOWN));
    assert_eq!(totals(&rows, true).total, Some(380.into()));
    assert_eq!(
        sell(&data, "2026-06-10", false, &[SPECIFIC]).total,
        Some((-197).into())
    );
    assert_eq!(period_rows(&data, "", "2026-06-10"), original);
}

#[test]
fn selection_requires_a_period_including_today_or_no_period() {
    let data = period_report();
    let today = "2026-06-10";
    let selected = keys(&account_rows(&data), &[SPECIFIC]);
    for (period, enabled) in [
        ("2025", false),
        ("2026-05", false),
        ("2026-06-11..", false),
        ("2026-06-01..2026-06-10", true),
        ("", true),
    ] {
        let rows = period_rows(&data, period, today);
        let row = rows.iter().find(|row| selected.contains(&row.key)).unwrap();
        assert_eq!(row.selectable(), enabled, "{period}");
    }
}

#[test]
fn holding_elsewhere_does_not_count_as_activity_for_undecided_dividends() {
    let rows = period_rows(&report(), "2026-06", "2026-06-10");
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|r| !r.holdings.is_empty()));
    assert_eq!(
        period_rows(&report(), "..2026-06-09", "2026-06-10"),
        Vec::<Row>::new()
    );
}
