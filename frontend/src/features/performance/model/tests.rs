use super::*;

#[test]
fn undated_prices_prevent_a_dated_total() {
    let mut data = data();
    data.securities[1].holdings[1].price_as_of = None;
    let list = positions(&data);
    let selected = HashSet::from([0, 1]);
    let result = sale(&data, "2026-06-10", false, &list, &selected);
    assert_eq!(result.value, Decimal::from(50000));
    assert_eq!(result.price_as_of, None);
    assert_eq!(Row::from(&data.securities[1]).price_date(), None);
}

fn data() -> SecurityPerformanceResponse {
    serde_json::from_str(r#"{
        "securities": [
            {"security_code":"9901","security_name":"架空工業","kind":"domestic_stock","net_dividends":100,"gross_sales":1200,"realized_pnl":500,"sale_taxes":100,"holdings":[]},
            {"security_code":"9902","security_name":"架空商事","kind":"domestic_stock","net_dividends":500,"gross_sales":1100,"realized_pnl":100,"sale_taxes":0,"holdings":[
                {"account":"特定","shares":100,"market_value":20000,"purchase_amount":21000,"price_as_of":"2026-06-09"},
                {"account":"NISA","shares":100,"market_value":30000,"purchase_amount":32000,"price_as_of":"2026-06-08"}
            ]},
            {"security_code":null,"security_name":"架空投信","kind":"mutual_fund","net_dividends":0,"gross_sales":null,"realized_pnl":0,"sale_taxes":0,"holdings":[
                {"account":"特定","shares":10000,"market_value":null,"purchase_amount":39500,"price_as_of":null}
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
    assert_eq!(sorted[0].pnl.market, Some(Decimal::ZERO));
    assert_eq!(sorted[0].pnl.total(), Some(500.into()));
    assert!(sorted[0].href.is_none());
    assert!(sorted[1].href.is_some());
    assert_eq!(sorted[2].pnl.total(), None);
    assert_eq!(Pnl::sum(sorted.iter().map(|r| r.pnl)).market, None);
    assert_eq!(Pnl::sum(sorted.iter().map(|r| r.pnl)).total(), None);
    assert_eq!(
        Pnl::sum(sorted[..2].iter().map(|r| r.pnl)).total(),
        Some((-1900).into())
    );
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
fn price_date_sort_uses_oldest_date_per_security_and_each_accounts_own_date() {
    let mut data = data();
    let mut previous = data.securities[1].clone();
    previous.holdings.truncate(1);
    previous.holdings[0].price_as_of = Some("2025-12-25".into());
    data.securities.push(previous);
    data.securities[2].holdings[0].price_as_of = Some("2025-01-01".into());

    let all: Vec<_> = data.securities.iter().map(Row::from).collect();
    let sorted = rows(&all, "", "", Column::PriceDate, SortOrder::Asc);
    assert_eq!(
        sorted.iter().map(Row::price_date).collect::<Vec<_>>(),
        [Some("2025-12-25"), Some("2026-06-08"), None, None]
    );
    let list = positions(&data);
    let sort = |order| visible_positions(&list, "", SaleColumn::PriceDate, order);
    assert_eq!(sort(SortOrder::Asc), [3, 1, 0, 2]);
    assert_eq!(sort(SortOrder::Desc), [0, 1, 3, 2]);

    data.securities[3].holdings[0].price_as_of = None;
    assert_eq!(Row::from(&data.securities[3]).price_date(), None);
    assert_eq!(positions(&data)[3].price_date(), None);
}

#[test]
fn each_sort_option_can_be_identified_by_its_value_and_label() {
    let options = Column::ALL;
    assert_eq!(
        options
            .map(Column::value)
            .into_iter()
            .collect::<HashSet<_>>()
            .len(),
        options.len()
    );
    assert_eq!(
        options
            .map(Column::label)
            .into_iter()
            .collect::<HashSet<_>>()
            .len(),
        options.len()
    );
}

#[test]
fn no_taxable_loss_leaves_the_sale_selection_empty() {
    let mut data = data();
    data.securities[1].holdings[0].market_value = Some(22000.into());
    assert!(losses(&positions(&data)).is_empty());
}

#[test]
fn loss_selection_excludes_nisa_and_missing_prices_but_manual_sale_includes_nisa_cash() {
    let data = data();
    let list = positions(&data);
    assert_eq!(list.len(), 3);
    assert!(!list[2].selectable());
    assert_eq!(losses(&list), HashSet::from([0]));
    let sell = |ids| sale(&data, "2026-06-10", false, &list, &ids);
    assert_eq!(sell(HashSet::new()).proceeds, Some(Decimal::ZERO));
    let selected = sell(losses(&list));
    assert_eq!(selected.price_as_of.as_deref(), Some("2026-06-09"));
    assert_eq!(selected.pnl, (-1000).into());
    assert_eq!(selected.tax, Some((-203).into()));
    assert_eq!(selected.proceeds, Some(20203.into()));
    let all = sell(HashSet::from([0, 1, 2]));
    assert_eq!(all.price_as_of.as_deref(), Some("2026-06-08"));
    assert_eq!(all.pnl, (-3000).into());
    assert_eq!(all.proceeds, Some(50203.into()));
}

#[test]
fn general_account_hides_tax_and_proceeds_only_when_selected() {
    let mut data = data();
    data.securities[1].holdings[1].account = "一般口座".parse().unwrap();
    let list = positions(&data);
    let sell = |ids| sale(&data, "2026-06-10", false, &list, &ids);
    assert_eq!(sell(HashSet::from([0])).proceeds, Some(20203.into()));
    for ids in [HashSet::from([1]), HashSet::from([0, 1])] {
        let result = sell(ids);
        assert_eq!((result.tax, result.proceeds), (None, None));
    }
}

#[test]
fn missing_next_year_totals_hide_tax_and_proceeds_only_for_taxable_sales() {
    let data = data();
    let list = positions(&data);
    let sell = |id| sale(&data, "2026-12-28", true, &list, &HashSet::from([id]));
    let stock = sell(0);
    assert_eq!((stock.value, stock.pnl), (20000.into(), (-1000).into()));
    assert_eq!((stock.tax, stock.proceeds), (None, None));
    assert_eq!(sell(1).proceeds, Some(30000.into()));
}

#[test]
fn only_selected_taxable_funds_make_the_year_uncertain() {
    let mut data = data();
    data.next_year_taxable_realized_pnl = Some(300.into());
    data.next_year_taxable_dividends = Some(200.into());
    data.securities[2].holdings[0].market_value = Some(38500.into());
    let mut list = positions(&data);
    let both = HashSet::from([0, 2]);
    let sell = |date, closed, ids: &HashSet<usize>| sale(&data, date, closed, &list, ids);
    assert_eq!(
        sell("2026-12-17", false, &both).proceeds,
        Some(58906.into())
    );
    assert_eq!(sell("2026-12-17", true, &both).proceeds, None);
    assert_eq!(
        sell("2026-12-28", false, &HashSet::from([0])).tax,
        Some((-203).into())
    );
    let mixed = sell("2026-12-28", false, &both);
    assert_eq!((mixed.value, mixed.pnl), (58500.into(), (-2000).into()));
    assert_eq!((mixed.tax, mixed.proceeds), (None, None));
    assert_eq!(sell("2026-12-28", true, &both).proceeds, Some(58601.into()));
    list[2].holding.account = "NISA".parse().unwrap();
    assert_eq!(
        sale(&data, "2026-12-28", false, &list, &both).proceeds,
        Some(58703.into())
    );
}

#[test]
fn sale_search_keeps_hidden_selections_in_totals() {
    let mut data = data();
    let fund = &mut data.securities[2].holdings[0];
    fund.market_value = Some(40000.into());
    fund.price_as_of = Some("2026-06-01".into());
    let list = positions(&data);
    let mut selected = losses(&list);
    let sell = |ids: &HashSet<usize>| sale(&data, "2026-06-10", false, &list, ids);
    assert_eq!(
        sell(&HashSet::new()).price_as_of.as_deref(),
        Some("2026-06-01")
    );
    let before = sell(&selected);
    let sorted = visible_positions(&list, "", SaleColumn::Pnl, SortOrder::Asc);
    assert_eq!(sorted, [1, 0, 2]);
    assert!(selected.contains(&sorted[1]));

    let visible = visible_positions(&list, "投信", SaleColumn::Market, SortOrder::Asc);
    assert_eq!(visible, [2]);
    assert_eq!(sell(&selected), before);
    selected.insert(visible[0]);
    assert_eq!(sell(&selected).price_as_of.as_deref(), Some("2026-06-01"));
    assert_eq!(sell(&selected).value, 60000.into());
    assert_eq!(sell(&selected).pnl, (-500).into());
    assert_eq!(
        visible_positions(&list, "9901", SaleColumn::Market, SortOrder::Asc),
        [] as [usize; 0]
    );
    assert_eq!(
        visible_positions(&list, "９９０２ 商事", SaleColumn::Market, SortOrder::Asc),
        [0, 1]
    );
    assert_eq!(selected, HashSet::from([0, 2]));
    assert_eq!(
        visible_positions(&list, "", SaleColumn::Market, SortOrder::Asc),
        [0, 1, 2]
    );
}

#[test]
fn purchase_and_market_sort_keep_missing_values_last() {
    let data = data();
    let mut list: Vec<_> = data.securities.iter().map(Row::from).collect();
    let mut dividend = data.securities[0].clone();
    dividend.gross_sales = None;
    dividend.realized_pnl = Decimal::ZERO;
    dividend.sale_taxes = Decimal::ZERO;
    list.push(Row::from(&dividend));
    let by_cost = rows(&list, "", "", Column::Purchase, SortOrder::Desc);
    assert_eq!(
        by_cost,
        [
            list[1].clone(),
            list[2].clone(),
            list[0].clone(),
            list[3].clone()
        ]
    );
    assert_eq!(by_cost[0].price_as_of.as_deref(), Some("2026-06-08"));
    let by_value = rows(&list, "", "", Column::Market, SortOrder::Asc);
    assert_eq!(by_value.last(), Some(&list[2]));
    assert_eq!(
        rows(&list, "", "sold", Column::Sales, SortOrder::Desc),
        list[..1]
    );
}

#[test]
fn refreshed_selection_keeps_the_account_and_drops_unpriced_or_removed_holdings() {
    let mut data = data();
    let previous: Vec<_> = positions(&data).into_iter().map(|p| p.key).collect();
    let selected = HashSet::from([0]);
    data.securities[1].holdings.reverse();
    assert_eq!(
        refreshed_selection(&previous, &selected, &positions(&data)),
        HashSet::from([1])
    );
    data.securities[1].holdings[1].market_value = None;
    assert!(refreshed_selection(&previous, &selected, &positions(&data)).is_empty());
    data.securities[1].holdings.pop();
    assert!(refreshed_selection(&previous, &selected, &positions(&data)).is_empty());
}
