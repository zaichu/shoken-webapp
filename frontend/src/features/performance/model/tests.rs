use super::*;

fn data() -> SecurityPerformanceResponse {
    serde_json::from_str(r#"{
        "securities": [
            {"security_code":"9901","security_name":"架空工業","kind":"domestic_stock","net_dividends":100,"realized_pnl_after_tax":400,"holdings":[]},
            {"security_code":"9902","security_name":"架空商事","kind":"domestic_stock","net_dividends":500,"realized_pnl_after_tax":100,"holdings":[
                {"account":"特定","shares":100,"market_value":20000,"unrealized_pnl":-1000},
                {"account":"NISA","shares":100,"market_value":30000,"unrealized_pnl":-2000}
            ]},
            {"security_code":null,"security_name":"架空投信","kind":"mutual_fund","net_dividends":0,"realized_pnl_after_tax":0,"holdings":[
                {"account":"特定","shares":10000,"market_value":null,"unrealized_pnl":null}
            ]}
        ],
        "current_year_taxable_realized_pnl":10000,"current_year_taxable_dividends":0,
        "first_dividend_date":"2021-01-10","first_trade_date":"2020-12-01"
    }"#).unwrap()
}

#[test]
fn sold_positions_have_totals_but_missing_prices_propagate() {
    let response = data();
    assert_eq!(first_month(&response), Some((2020, 12)));
    let all: Vec<_> = response.securities.iter().map(Row::from).collect();
    let sorted = rows(&all, "", "", Column::Total, SortOrder::Desc);
    assert_eq!(sorted[0].pnl.sale_now, None);
    assert_eq!(sorted[0].pnl.total, Some(500.into()));
    assert!(sorted[0].href.is_none());
    assert!(sorted[1].href.is_some());
    assert_eq!(sorted[2].pnl.total, None);
    assert_eq!(Pnl::sum(&sorted).sale_now, None);
    assert_eq!(Pnl::sum(&sorted).total, None);
    assert_eq!(Pnl::sum(&sorted[..2]).total, Some((-1900).into()));
    let held = rows(&all, "架空", "held", Column::Total, SortOrder::Asc);
    assert_eq!(held, sorted[1..]);
    assert_eq!(
        rows(&all, "9901", "sold", Column::Code, SortOrder::Asc),
        sorted[..1]
    );
    assert_eq!(
        rows(&all, "商事", "sold", Column::Name, SortOrder::Desc),
        [] as [Row; 0]
    );
    assert_eq!(
        rows(&all, "", "", Column::Dividends, SortOrder::Desc)[0],
        sorted[1]
    );
}

#[test]
fn loss_selection_excludes_nisa_and_missing_prices_but_manual_sale_includes_nisa_cash() {
    let data = data();
    let list = positions(&data);
    assert_eq!(list.len(), 3);
    assert!(!list[2].selectable());
    assert_eq!(losses(&list), HashSet::from([1]));
    let sell = |ids| sale(&data, "2026-06-10", &list, &ids).unwrap();
    assert_eq!(sell(HashSet::new()).proceeds, Decimal::ZERO);
    let selected = sell(losses(&list));
    assert_eq!(selected.pnl, (-1000).into());
    assert_eq!(selected.tax, (-203).into());
    assert_eq!(selected.proceeds, 20203.into());
    let all = sell(HashSet::from([0, 1, 2]));
    assert_eq!(all.pnl, (-3000).into());
    assert_eq!(all.proceeds, 50203.into());
}

#[test]
fn sale_search_keeps_hidden_selections_in_totals() {
    let mut data = data();
    let fund = &mut data.securities[2].holdings[0];
    fund.market_value = Some(40000.into());
    fund.unrealized_pnl = Some(500.into());
    let list = positions(&data);
    let mut selected = losses(&list);
    let sell = |ids: &HashSet<usize>| sale(&data, "2026-06-10", &list, ids).unwrap();
    let before = sell(&selected);

    let visible = visible_positions(&list, "投信");
    assert_eq!(visible, [2]);
    assert_eq!(sell(&selected), before);
    selected.insert(visible[0]);
    assert_eq!(sell(&selected).value, 60000.into());
    assert_eq!(sell(&selected).pnl, (-500).into());
    assert_eq!(visible_positions(&list, "9901"), [] as [usize; 0]);
    assert_eq!(visible_positions(&list, "９９０２ 商事"), [0, 1]);
    assert_eq!(selected, HashSet::from([1, 2]));
    assert_eq!(visible_positions(&list, ""), [0, 1, 2]);
}
