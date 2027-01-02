use super::*;
use crate::features::receipts::ReceiptItem;
use crate::support::period::{DateInputs, DateSegment};
use crate::testing::receipts;

#[test]
fn renamed_fund_filters_and_subtotals_keep_original_detail_names() {
    use rust_decimal::Decimal;
    let previous = "架空旧投信";
    let current = "架空成長投信(青空)";
    let other = "架空成長投信別コース";
    for tab in [ReceiptsTab::Dividend, ReceiptsTab::MutualFund] {
        let rows = [previous, current, other].map(|name| {
            let current_fund_name = (name == previous).then(|| current.to_owned());
            if tab == ReceiptsTab::Dividend {
                let ReceiptItem::Dividend(mut row) = receipts::dividends().remove(0) else {
                    unreachable!()
                };
                row.product = "投資信託".into();
                row.security_code.clear();
                row.security_name = name.into();
                row.current_fund_name = current_fund_name;
                ReceiptItem::Dividend(row)
            } else {
                let ReceiptItem::MutualFund(mut row) = receipts::funds().remove(0) else {
                    unreachable!()
                };
                row.fund_name = name.into();
                row.current_fund_name = current_fund_name;
                ReceiptItem::MutualFund(row)
            }
        });
        assert_eq!(filter_receipts(tab, &rows, previous), rows[..1]);
        for query in [current, "青空"] {
            let filtered = filter_receipts(tab, &rows, query);
            assert_eq!(filtered, rows[..2]);
            let groups = tab.table_groups(&filtered, &rows, query, ReceiptSortOrder::Newest);
            assert_eq!(groups.len(), 1);
            assert_eq!(groups[0].label, current);
            assert_eq!(
                groups[0].summary_values[2],
                Decimal::from(if tab == ReceiptsTab::Dividend {
                    800
                } else {
                    1800
                })
            );
            assert!(
                groups[0]
                    .rows
                    .iter()
                    .flat_map(|row| &row.cells)
                    .any(|cell| cell.text() == previous)
            );
        }
    }
}

#[test]
fn dividend_filter_uses_exact_fields_and_all_amount_fields() {
    let rows = receipts::dividends();
    for query in [
        "9910 2024",
        "架空電信電話",
        "国内株式 特定 2024",
        "5 2024",
        "100 2024",
        "500 2024",
        "400 2024",
    ] {
        assert_eq!(
            filter_receipts(ReceiptsTab::Dividend, &rows, query),
            rows[..1],
            "{query}"
        );
    }
    assert_eq!(
        filter_receipts(ReceiptsTab::Dividend, &rows, "991"),
        rows[..2],
        "991"
    );
}
#[test]
fn domestic_filter_matches_trade_date_and_amount_fields() {
    let rows = receipts::domestic();
    for query in [
        "9904",
        "架空自動車",
        "特定",
        "2024-03-01",
        "100",
        "2000",
        "200000",
        "199000",
        "1000",
    ] {
        assert_eq!(
            filter_receipts(ReceiptsTab::DomesticStock, &rows, query),
            rows,
            "{query}"
        );
    }
    for query in ["2024-03-05", "888", "112"] {
        assert!(
            filter_receipts(ReceiptsTab::DomesticStock, &rows, query).is_empty(),
            "{query}"
        );
    }
    assert_eq!(
        filter_receipts(ReceiptsTab::DomesticStock, &rows, "架空"),
        rows,
        "架空"
    );
}
#[test]
fn mutual_fund_filter_is_exact_and_has_no_amount_search() {
    let rows = receipts::funds();
    for query in [
        "\"Alpha Fund A\"",
        "nisa",
        "2024-03-01",
        "2024-03-01..2024-03-02",
    ] {
        assert_eq!(
            filter_receipts(ReceiptsTab::MutualFund, &rows, query),
            rows,
            "{query}"
        );
    }
    let query = "2024-03-05";
    assert!(
        filter_receipts(ReceiptsTab::MutualFund, &rows, query).is_empty(),
        "{query}"
    );
    assert_eq!(
        filter_receipts(ReceiptsTab::MutualFund, &rows, "Alpha"),
        rows,
        "Alpha"
    );
}
#[test]
fn full_width_names_match_half_width_query() {
    let rows = receipts::dividends();
    assert_eq!(
        filter_receipts(ReceiptsTab::Dividend, &rows, "TELE"),
        rows[1..2]
    );
    assert_eq!(
        filter_receipts(ReceiptsTab::Dividend, &rows, "ＴＥＬＥ"),
        rows[1..2]
    );
}

#[test]
fn fund_filter_and_groups_merge_names_differing_only_by_width() {
    let mut rows = receipts::funds();
    let mut twin = match &rows[0] {
        ReceiptItem::MutualFund(row) => row.clone(),
        _ => panic!("fund row"),
    };
    twin.id = "fund2".to_string().into();
    twin.fund_name = "Ａｌｐｈａ Ｆｕｎｄ Ａ".into();
    rows.push(ReceiptItem::MutualFund(twin));
    let query = "\"Alpha Fund A\"";
    assert_eq!(
        filter_receipts(ReceiptsTab::MutualFund, &rows, query).len(),
        2
    );
    assert_eq!(
        ReceiptsTab::MutualFund
            .table_groups(
                &rows,
                &rows,
                query,
                crate::features::receipts::filter::ReceiptSortOrder::Newest
            )
            .len(),
        1
    );
}

#[test]
fn whitespace_returns_all_three_tabs() {
    for (tab, rows) in [
        (ReceiptsTab::Dividend, receipts::dividends()),
        (ReceiptsTab::DomesticStock, receipts::domestic()),
        (ReceiptsTab::MutualFund, receipts::funds()),
    ] {
        assert_eq!(filter_receipts(tab, &rows, " \t　\u{feff}"), rows);
    }
}
#[test]
fn multiple_accounts_match_either_but_still_require_the_search_text() {
    let mut state = ReceiptSearch::default();
    let rows = receipts::dividends();
    let tab = ReceiptsTab::Dividend;
    state.set_securities_query("9910".into());
    let expected = state.filter_rows(tab, &rows);
    state.select_quick(SearchKey::Accounts, "特定".into());
    let first = state.filter_rows(tab, &rows);
    state.select_quick(SearchKey::Accounts, "NISA".into());
    assert_eq!(state.filter_rows(tab, &rows), expected);
    state.select_quick(SearchKey::Accounts, "特定".into());
    assert_eq!(
        first.len() + state.filter_rows(tab, &rows).len(),
        expected.len()
    );
    state.select_quick(SearchKey::Accounts, "NISA".into());
    assert_eq!(state.selected_queries.accounts, [] as [String; 0]);
}

#[test]
fn categories_use_sorted_dates_and_tab_fields() {
    let result = search_categories(ReceiptsTab::Dividend, &receipts::dividends());
    assert!(result.dates);
    assert_eq!(result.products[0].value, "国内株式");
    assert_eq!(
        result
            .accounts
            .iter()
            .map(|o| o.value.as_str())
            .collect::<Vec<_>>(),
        ["特定", "NISA"]
    );
    assert_eq!(
        result
            .years
            .iter()
            .map(|o| o.value.as_str())
            .collect::<Vec<_>>(),
        ["2026", "2024"]
    );
    let stock = search_categories(ReceiptsTab::DomesticStock, &receipts::domestic());
    assert_eq!(stock.products, [] as [SearchOption; 0]);
    assert_eq!(stock.accounts[0].value, "特定");
    let fund = search_categories(ReceiptsTab::MutualFund, &receipts::funds());
    assert_eq!(fund.products, [] as [SearchOption; 0]);
    assert_eq!(fund.accounts[0].value, "NISA");
}
#[test]
fn category_selections_quote_spaces_and_combine_with_year() {
    let mut state = ReceiptSearch::new(true);
    state.select_quick(SearchKey::Securities, "Alpha Fund A".into());
    state.selected_queries.period.select_year("2024".into());
    assert_eq!(state.query, "\"Alpha Fund A\"");
    assert_eq!(
        state.filter_rows(ReceiptsTab::MutualFund, &receipts::funds()),
        receipts::funds()
    );
    state.select_quick(SearchKey::Securities, String::new());
    assert_eq!(state.selected_queries.period.query, "2024");
    assert_eq!(state.query, "");
}

#[test]
fn combined_query_uses_fixed_order_and_quotes_whitespace() {
    let queries = SelectedQueries {
        period: Period {
            query: " 2026-06 ".into(),
            ..Default::default()
        },
        securities: "9911: ABCD".into(),
        years: "2025".into(),
        products: "国内 株式".into(),
        accounts: vec!["特定・一般".into()],
    };
    assert_eq!(
        build_combined_query(&queries),
        "\"9911: ABCD\" \"国内 株式\""
    );
    assert_eq!(
        format_query_token("  Alpha \"Fund\"  "),
        "\"Alpha \\\"Fund\\\"\""
    );

    let mut state = ReceiptSearch::new(true);
    state.select_quick(SearchKey::Products, " ".into());
    assert!(!state.is_default());
}

#[test]
fn date_and_year_queries_keep_search_keys_separate() {
    let mut state = ReceiptSearch::new(true);
    state.selected_queries.period.select_year("2026".into());
    assert_eq!(state.selected_queries.period.query, "2026");
    assert_eq!(state.selected_queries.years, "");

    state.selected_queries.years = "2025".into();
    assert_eq!(state.selected_queries.years, "2025");
    assert_eq!(
        state.filter_rows(ReceiptsTab::Dividend, &receipts::dividends()),
        Vec::<ReceiptItem>::new()
    );
}

#[test]
fn selected_period_only_matches_dates_while_free_text_still_matches_amounts() {
    let mut rows = receipts::dividends();
    if let ReceiptItem::Dividend(row) = &mut rows[1] {
        row.dividends_before_tax = 20240.into();
        row.security_name = "2024-06-21".into();
    }
    let mut state = ReceiptSearch::default();
    let tab = ReceiptsTab::Dividend;
    state.set_securities_query("2024".into());
    assert_eq!(state.filter_rows(tab, &rows), rows[..2]);
    state.set_securities_query("9910".into());
    for period in [
        "2024",
        "2024-06",
        "2024-06-21",
        "..2024-06-21",
        "2024-06-21..2024-06-21",
    ] {
        state.selected_queries.period.set_date_query(period.into());
        assert_eq!(state.filter_rows(tab, &rows), rows[..1], "{period}");
    }
    state
        .selected_queries
        .period
        .set_date_query("2026-06-01..".into());
    assert_eq!(state.filter_rows(tab, &rows), rows[1..2]);
}

#[test]
fn quick_buttons_toggle_independently_of_date_condition() {
    let mut state = ReceiptSearch::new(true);
    assert_eq!(
        state.selected_queries.period.date_segment,
        DateSegment::Year
    );

    state.select_quick(SearchKey::Securities, "9911".into());
    state.select_quick(SearchKey::Products, "国内株式".into());
    state.selected_queries.period.date_inputs.month_value = "2026-06".into();
    state
        .selected_queries
        .period
        .set_date_query("2026-06".into());
    assert_eq!(state.query, "9911 国内株式");

    state.select_quick(SearchKey::Products, "国内株式".into());
    assert_eq!(state.query, "9911");
    assert_eq!(state.selected_queries.period.query, "2026-06");
    assert_eq!(state.selected_queries.products, "");
}

#[test]
fn changing_year_to_month_preserves_account_and_year() {
    let mut state = ReceiptSearch::new(true);
    state.select_quick(SearchKey::Accounts, "特定".into());
    state.selected_queries.period.select_year("2026".into());
    assert_eq!(state.selected_queries.period.query, "2026");

    state
        .selected_queries
        .period
        .change_date_segment(DateSegment::Month);
    assert_eq!(state.query, "");
    assert_eq!(
        state.selected_queries.period.date_segment,
        DateSegment::Month
    );
    assert_eq!(
        state.selected_queries.period.date_inputs,
        DateInputs {
            year_value: "2026".into(),
            ..DateInputs::default()
        }
    );
    assert_eq!(state.selected_queries.accounts, ["特定"]);
}

#[test]
fn range_inputs_and_clear_reset_search_state() {
    let mut state = ReceiptSearch::new(true);
    state
        .selected_queries
        .period
        .change_date_segment(DateSegment::Range);
    state.selected_queries.period.date_inputs.range_start = "2026-06-01".into();
    state.selected_queries.period.update_range_query();
    assert_eq!(state.selected_queries.period.query, "2026-06-01..");
    state.selected_queries.period.date_inputs.range_end = "2026-06-30".into();
    state.selected_queries.period.update_range_query();
    assert_eq!(
        state.selected_queries.period.query,
        "2026-06-01..2026-06-30"
    );

    state.clear(false);
    assert_eq!(state.query, "");
    assert_eq!(
        state.selected_queries,
        ReceiptSearch::new(false).selected_queries
    );
    assert_eq!(
        state.selected_queries.period.date_inputs,
        DateInputs::default()
    );
    assert_eq!(
        state.selected_queries.period.date_segment,
        DateSegment::Month
    );
}

#[test]
fn clear_keeps_year_segment_when_years_exist() {
    let mut state = ReceiptSearch::new(true);
    state.set_securities_query("no-such-name".to_string());
    assert!(state.has_any_filter());
    let rows = receipts::dividends();
    let has_years = !search_categories(ReceiptsTab::Dividend, &rows)
        .years
        .is_empty();
    assert!(has_years);
    state.clear(has_years);
    assert_eq!(state.query, "");
    assert!(state.is_default());
    assert_eq!(
        state.selected_queries.period.date_segment,
        DateSegment::Year
    );
}
#[test]
fn selected_queries_is_empty_only_when_all_fields_blank() {
    assert!(SelectedQueries::default().is_empty());
    for key in [
        SearchKey::Securities,
        SearchKey::Products,
        SearchKey::Accounts,
        SearchKey::Date,
    ] {
        let mut queries = SelectedQueries::default();
        queries.set(key, "x".into());
        assert!(!queries.is_empty(), "{key:?}");
    }
}

#[test]
fn default_search_state_is_default() {
    assert!(ReceiptSearch::new(true).is_default());
    let mut state = ReceiptSearch::new(true);
    state
        .selected_queries
        .set(SearchKey::Accounts, "特定".into());
    state.rebuild_query();
    assert!(!state.is_default());
}

#[test]
fn date_all_separates_no_period_from_the_year_segment() {
    let mut state = ReceiptSearch::new(true);
    assert!(
        state.selected_queries.period.date_all,
        "初期状態は期間なしで絞り込まない"
    );

    // 既定のセグメントが年のまま「年」を選んでも「すべて」と区別できる
    state
        .selected_queries
        .period
        .change_date_segment(DateSegment::Year);
    assert!(!state.selected_queries.period.date_all);

    state.clear_key(SearchKey::Date, true);
    assert!(state.selected_queries.period.date_all);
    assert_eq!(
        state.selected_queries.period.date_segment,
        DateSegment::Year
    );
    assert_eq!(state.query, "");

    state.selected_queries.period.select_year("2026".into());
    assert!(!state.selected_queries.period.date_all);
    assert_eq!(state.selected_queries.period.query, "2026");
}

#[test]
fn set_date_updates_input_query_and_selected() {
    let mut state = ReceiptSearch::new(true);
    state.selected_queries.period.date_inputs.date_value = "2026-06-15".into();
    state
        .selected_queries
        .period
        .set_date_query("2026-06-15".into());
    assert_eq!(
        state.selected_queries.period.date_inputs.date_value,
        "2026-06-15"
    );
    assert_eq!(state.selected_queries.period.query, "2026-06-15");
    assert_eq!(state.query, "");
}

#[test]
fn month_segment_keeps_selected_month_when_year_changes() {
    let mut state = ReceiptSearch::new(true);
    state
        .selected_queries
        .period
        .change_date_segment(DateSegment::Month);
    state.selected_queries.period.select_year("2023".into());
    state.selected_queries.period.date_inputs.month_value = "2023-06".into();
    state
        .selected_queries
        .period
        .set_date_query("2023-06".into());
    state.selected_queries.period.date_inputs.month_value = "06".to_string();
    assert_eq!(state.selected_queries.period.query, "2023-06");

    state.selected_queries.period.select_year("2024".into());
    assert_eq!(state.selected_queries.period.query, "2024-06");
    assert_eq!(state.selected_queries.period.date_inputs.month_value, "06");

    // 年を外すと月だけでは期間を作れないので日付条件は空になる
    state.selected_queries.period.select_year(String::new());
    assert_eq!(state.selected_queries.period.query, "");
    assert_eq!(state.selected_queries.period.date_inputs.month_value, "06");
}

#[test]
fn year_segment_ignores_leftover_month_input() {
    let mut state = ReceiptSearch::new(true);
    state.selected_queries.period.date_inputs.month_value = "06".to_string();
    state.selected_queries.period.select_year("2024".into());
    assert_eq!(state.selected_queries.period.query, "2024");
}

#[test]
fn year_chip_selection_replaces_previous_year() {
    let mut state = ReceiptSearch::new(true);
    state.selected_queries.period.select_year("2025".into());
    assert_eq!(state.selected_queries.period.date_inputs.year_value, "2025");
    assert_eq!(state.selected_queries.period.query, "2025");
    state.selected_queries.period.select_year("2026".into());
    assert_eq!(state.selected_queries.period.date_inputs.year_value, "2026");
    assert_eq!(state.selected_queries.period.query, "2026");
}

#[test]
fn dividend_product_selection_excludes_name_matches_until_cleared() {
    let mut rows = receipts::dividends();
    let ReceiptItem::Dividend(fund) = &mut rows[2] else {
        unreachable!()
    };
    fund.product = "投資信託".into();
    fund.security_name = "架空国内株式インデックス".into();
    let tab = ReceiptsTab::Dividend;
    let mut search = ReceiptSearch::default();
    search.set_securities_query("架空".into());
    search.select_quick(SearchKey::Products, "国内株式".into());
    assert_eq!(search.filter_rows(tab, &rows), rows[..1]);

    search.clear_key(SearchKey::Products, true);
    assert_eq!(
        search.filter_rows(tab, &rows),
        [rows[0].clone(), rows[2].clone()]
    );
}

#[test]
fn dividend_product_selection_normalizes_full_width_letters() {
    let mut rows = receipts::dividends();
    let ReceiptItem::Dividend(row) = &mut rows[0] else {
        unreachable!()
    };
    row.product = "ＥＴＦ".into();
    let mut search = ReceiptSearch::default();
    search.select_quick(SearchKey::Products, "etf".into());
    assert_eq!(search.filter_rows(ReceiptsTab::Dividend, &rows), rows[..1]);
}

#[test]
fn fund_account_selection_excludes_name_matches_in_other_accounts() {
    let mut rows = receipts::funds();
    let mut other = match &rows[0] {
        ReceiptItem::MutualFund(row) => row.clone(),
        _ => panic!("fund row"),
    };
    other.id = "fund-other".to_string().into();
    other.fund_name = "NISA専用インデックスファンド".into();
    other.account = "特定".parse().unwrap();
    rows.push(ReceiptItem::MutualFund(other));

    assert_eq!(
        filter_receipts(ReceiptsTab::MutualFund, &rows, "NISA").len(),
        2
    );

    let mut state = ReceiptSearch::new(true);
    assert_eq!(state.filter_rows(ReceiptsTab::MutualFund, &rows), rows);
    state.select_quick(SearchKey::Accounts, "NISA".into());
    assert_eq!(state.filter_rows(ReceiptsTab::MutualFund, &rows), rows[..1]);
}

#[test]
fn fund_account_filter_matches_account() {
    let rows = receipts::funds();
    assert!(ReceiptsTab::MutualFund.account_category());
    assert_eq!(
        filter_receipts(ReceiptsTab::MutualFund, &rows, "NISA"),
        rows
    );
    assert_eq!(
        filter_receipts(ReceiptsTab::MutualFund, &rows, "特定"),
        Vec::<ReceiptRow>::new()
    );
    let categories = search_categories(ReceiptsTab::MutualFund, &rows);
    assert_eq!(categories.accounts[0].value, "NISA");
}
