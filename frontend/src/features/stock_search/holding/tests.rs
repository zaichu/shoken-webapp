use super::*;
use crate::api::dto::Stock;
use crate::features::asset_balance::HoldingGroup;
use crate::features::asset_balance::HoldingView;
use rust_decimal_macros::dec;

fn tile_group(rows: Vec<HoldingView>) -> HoldingGroup {
    let total_shares = rows.iter().map(|row| row.shares).sum();
    let total_purchase = rows.iter().map(|row| row.purchase).sum();
    HoldingGroup {
        code: "9904".to_string(),
        name: "架空自動車".to_string(),
        current_price: dec!(2600),
        price_as_of: Some("2026-01-01".to_string()),
        rows,
        total_shares,
        total_purchase,
    }
}

fn tile_row(account: &str, shares: Decimal, purchase: Decimal) -> HoldingView {
    HoldingView {
        id: None,
        code: "9904".to_string(),
        name: "架空自動車".to_string(),
        account: Some(account.to_string()),
        shares,
        average_price: purchase / shares,
        purchase,
        current_price: dec!(2600),
        day_change: None,
        price_as_of: Some("2026-01-01".to_string()),
    }
}

fn zero_maps(code: &str) -> DividendMaps {
    let mut maps = DividendMaps {
        responded: true,
        ..DividendMaps::default()
    };
    maps.status.insert(code.to_string(), "zero".to_string());
    maps
}

fn ok_maps(code: &str, per_share: f64) -> DividendMaps {
    let mut maps = DividendMaps {
        responded: true,
        ..DividendMaps::default()
    };
    maps.status.insert(code.to_string(), "ok".to_string());
    maps.per_share.insert(code.to_string(), per_share);
    maps
}

fn stock(code: &str) -> Stock {
    Stock {
        code: code.to_string(),
        name: "ＴＥＳＴテスト".to_string(),
        date: String::new(),
        market_category: "プライム".to_string(),
        industry_category_33: Some("情報・通信業".to_string()),
        industry_category_17: None,
        size_category: None,
        current_price: None,
        prev_close: None,
        price_as_of: None,
    }
}

#[test]
fn empty_search_titles_distinguish_initial_and_no_results() {
    assert_ne!(
        labels::STOCK_SEARCH_INITIAL_TITLE,
        labels::STOCK_SEARCH_NOT_FOUND_TITLE
    );
    assert_ne!(labels::STOCK_SEARCH_INITIAL_TITLE, "");
    assert_ne!(labels::STOCK_SEARCH_NOT_FOUND_TITLE, "");
}

#[test]
fn stock_meta_joins_only_present_categories() {
    let mut master = stock("9904");
    assert_eq!(super::stock_display_name(&master), "TESTテスト");
    master.industry_category_17 = Some("電機・精密".to_string());
    assert_eq!(super::stock_meta(&master), "プライム · 情報・通信業");
    master.size_category = Some("TOPIX Mid400".to_string());
    master.industry_category_33 = None;
    assert_eq!(super::stock_meta(&master), "プライム · TOPIX Mid400");
    master.market_category = "　".to_string();
    assert_eq!(super::stock_meta(&master), "TOPIX Mid400");
    master.size_category = Some(String::new());
    assert_eq!(super::stock_meta(&master), "");
}

#[test]
fn holding_section_data_splits_total_and_accounts() {
    let single = tile_group(vec![tile_row("特定", dec!(100), dec!(250_000))]);
    let one = super::holding_section_data(&single, &DividendMaps::default());
    assert!(!one.multi);
    assert_eq!(one.accounts.len(), 1);
    assert_eq!(one.accounts[0].0.as_deref(), Some("特定"));
    assert!(one.total.market.contains("260,000"));

    let group = tile_group(vec![
        tile_row("特定", dec!(100), dec!(250_000)),
        tile_row("NISA成長", dec!(50), dec!(130_000)),
    ]);
    let multi = super::holding_section_data(&group, &DividendMaps::default());
    assert!(multi.multi);
    assert_eq!(multi.accounts.len(), 2);
    assert_eq!(multi.accounts[0].0.as_deref(), Some("特定"));
    assert_eq!(multi.accounts[1].0.as_deref(), Some("NISA成長"));
    assert!(multi.total.market.contains("390,000"));
}

#[test]
fn holding_total_tiles_collapse_zero_dividends_into_single_item() {
    let group = tile_group(vec![tile_row("特定", dec!(100), dec!(250_000))]);
    let zero = HoldingTilesData::total(&group, &zero_maps("9904"));
    assert!(zero.no_dividend);
    assert_eq!(zero.annual, labels::NO_DIVIDEND);
    let ok = HoldingTilesData::total(&group, &ok_maps("9904", 90.0));
    assert!(!ok.no_dividend);
    assert_ne!(ok.annual, labels::NO_DIVIDEND);
}

#[test]
fn holding_account_tiles_collapse_zero_dividends_into_single_item() {
    let group = tile_group(vec![
        tile_row("特定", dec!(100), dec!(250_000)),
        tile_row("NISA成長", dec!(50), dec!(130_000)),
    ]);
    for row in &group.rows {
        let zero = HoldingTilesData::account(row, &group, &zero_maps("9904"));
        assert!(zero.no_dividend);
        assert_eq!(zero.annual, labels::NO_DIVIDEND);
        let ok = HoldingTilesData::account(row, &group, &ok_maps("9904", 90.0));
        assert!(!ok.no_dividend);
        assert_ne!(ok.annual, labels::NO_DIVIDEND);
    }
}

#[test]
fn holding_total_tiles_sum_accounts_without_unit_price() {
    let group = tile_group(vec![
        tile_row("特定", dec!(100), dec!(250_000)),
        tile_row("NISA成長", dec!(50), dec!(130_000)),
    ]);
    let data = HoldingTilesData::total(&group, &DividendMaps::default());
    assert!(data.market.contains("390,000"));
    assert!(data.pnl.contains("10,000"));
    assert!(data.quantity.contains("150"));
    assert!(data.purchase.contains("380,000"));
    assert!(data.average_price.is_none());
    assert!(data.account.is_none());
    assert!(data.show_common);
}

#[test]
fn total_valuation_uses_only_priced_accounts_in_either_order() {
    let mut priced = self::tile_row("特定", dec!(100), dec!(80_000));
    priced.current_price = dec!(1000);
    let mut missing = self::tile_row("NISA成長", dec!(100), dec!(150_000));
    missing.current_price = Decimal::ZERO;
    let maps = self::ok_maps("9904", 46.0);
    let mut rows = [priced, missing];
    for _ in 0..2 {
        let group = super::find_holding_group(&rows, "9904").unwrap();
        let total = HoldingTilesData::total(&group, &maps);
        assert_eq!(total.pnl_tone, SummaryTone::Gain);
        assert_eq!(
            total.market,
            asset_balance::format_row_valuation_amount(Some(dec!(100_000)))
        );
        assert_eq!(
            total.pnl,
            asset_balance::format_signed_row_valuation_amount(Some(dec!(20_000)))
        );
        assert_eq!(
            total.pnl_rate,
            asset_balance::format_signed_valuation_rate(Some(25.0), 1)
        );
        assert_eq!(group.total_shares, dec!(200));
        assert_eq!(group.total_purchase, dec!(230_000));
        assert_eq!(group.average_price(), dec!(1150));
        assert_eq!(total.yield_text, format::format_percentage_value(4.0));
        rows.reverse();
    }
}

#[test]
fn missing_quote_does_not_duplicate_the_missing_price_or_profit() {
    let mut row = tile_row("特定", dec!(100), dec!(250_000));
    row.current_price = Decimal::ZERO;
    let group = super::find_holding_group(&[row], "9904").unwrap();
    let total = HoldingTilesData::total(&group, &DividendMaps::default());
    let rows = valuation_rows(&total, true);
    assert!(!rows.iter().any(|row| row.label == labels::STOCK_PRICE));
    let pnl = rows
        .iter()
        .find(|row| row.label == labels::VALUATION_PROFIT_LOSS)
        .unwrap();
    assert!(pnl.yen.is_none());
    assert_eq!(pnl.rate, "");
}

#[test]
fn total_valuation_sums_each_accounts_own_price() {
    let first = self::tile_row("特定", dec!(100), dec!(250_000));
    let mut second = self::tile_row("NISA成長", dec!(50), dec!(130_000));
    second.current_price = dec!(2000);
    let group = self::tile_group(vec![first, second]);
    let total = HoldingTilesData::total(&group, &DividendMaps::default());
    assert_eq!(
        total.market,
        asset_balance::format_row_valuation_amount(Some(dec!(360_000)))
    );
    assert_eq!(total.pnl_tone, SummaryTone::Loss);
}

#[test]
fn holding_account_tiles_hide_common_items() {
    let group = tile_group(vec![
        tile_row("特定", dec!(100), dec!(250_000)),
        tile_row("NISA成長", dec!(50), dec!(130_000)),
    ]);
    let total = HoldingTilesData::total(&group, &DividendMaps::default());
    assert!(total.show_common);
    for row in &group.rows {
        let account = HoldingTilesData::account(row, &group, &DividendMaps::default());
        assert!(!account.show_common);
    }
}

#[test]
fn holding_single_account_tiles_keep_unit_price_and_badge() {
    let group = tile_group(vec![tile_row("特定", dec!(100), dec!(250_000))]);
    let data = HoldingTilesData::total(&group, &DividendMaps::default());
    assert!(data.average_price.is_some());
    assert_eq!(data.account.as_deref(), Some("特定"));
    assert!(data.show_common);

    let account = HoldingTilesData::account(&group.rows[0], &group, &DividendMaps::default());
    assert!(account.average_price.is_some());
    assert_eq!(account.account.as_deref(), Some("特定"));
    assert!(account.quantity.contains("100"));
}

#[test]
fn holding_and_account_round_amounts_but_copy_original_yen() {
    let group = tile_group(vec![tile_row("特定", dec!(3), dec!(7501.5))]);
    let maps = ok_maps("9904", 10.25);
    for data in [
        HoldingTilesData::total(&group, &maps),
        HoldingTilesData::account(&group.rows[0], &group, &maps),
    ] {
        assert_eq!(data.purchase, "¥7,502");
        assert_eq!(data.purchase_yen, dec!(7501.5));
        assert_eq!(data.annual, "¥31");
        assert_eq!(data.annual_yen, Some(dec!(30.75)));
    }
}

#[test]
fn holding_average_price_shows_at_most_two_decimals() {
    for (purchase, expected) in [
        (dec!(1000), "¥333.33"),
        (dec!(7501.5), "¥2,500.5"),
        (dec!(7500), "¥2,500"),
    ] {
        let group = tile_group(vec![tile_row("特定", dec!(3), purchase)]);
        let maps = DividendMaps::default();
        let total = HoldingTilesData::total(&group, &maps);
        assert_eq!(total.average_price.as_deref(), Some(expected));
        let account = HoldingTilesData::account(&group.rows[0], &group, &maps);
        assert_eq!(account.average_price.as_deref(), Some(expected));
    }
}

#[test]
fn holding_total_tiles_keep_large_amounts_and_rates() {
    let row = HoldingView {
        id: None,
        code: "9904".to_string(),
        name: "架空自動車".to_string(),
        account: Some("特定".to_string()),
        shares: dec!(1200),
        average_price: dec!(1000),
        purchase: dec!(1_200_000),
        current_price: dec!(11000),
        day_change: None,
        price_as_of: Some("2026-12-01".to_string()),
    };
    let mut group = tile_group(vec![row]);
    group.current_price = dec!(11_000);
    group.price_as_of = Some("2026-12-01".to_string());
    let data = HoldingTilesData::total(&group, &DividendMaps::default());
    assert!(data.market.contains("13,200,000"));
    assert!(data.pnl.contains("12,000,000"));
    assert!(data.pnl_rate.contains("1000"));
    assert_eq!(data.price_as_of, "2026/12/01");
    assert!(!data.price_as_of.contains('('));
    assert!(!data.price_as_of.contains("時点"));
}

#[test]
fn holding_total_tiles_keep_negative_amounts() {
    let row = HoldingView {
        id: None,
        code: "9904".to_string(),
        name: "架空自動車".to_string(),
        account: Some("特定".to_string()),
        shares: dec!(100),
        average_price: dec!(2600),
        purchase: dec!(260_000),
        current_price: dec!(1000),
        day_change: None,
        price_as_of: Some("2026-12-01".to_string()),
    };
    let mut group = tile_group(vec![row]);
    group.current_price = dec!(1000);
    let data = HoldingTilesData::total(&group, &DividendMaps::default());
    assert_eq!(data.pnl_tone, SummaryTone::Loss);
    assert!(data.pnl.contains("160,000"));
}

#[test]
fn holding_rows_omit_date_note_without_hiding_value() {
    let group = tile_group(vec![tile_row("特定", dec!(100), dec!(250_000))]);
    let mut missing_date = HoldingTilesData::total(&group, &DividendMaps::default());
    missing_date.price_as_of = String::new();
    let rows = super::holding_rows(&missing_date, true);
    let price = rows
        .iter()
        .find(|row| row.label == labels::STOCK_PRICE)
        .expect("株価の行がある");
    assert_eq!(price.label_note, String::new());
    assert_ne!(price.value, labels::MISSING);
}

#[test]
fn holding_rows_use_single_line_labels_without_parentheses() {
    let group = tile_group(vec![tile_row("特定", dec!(100), dec!(250_000))]);
    let data = HoldingTilesData::total(&group, &ok_maps("9904", 90.0));
    let rows = super::holding_rows(&data, true);
    assert!(rows.iter().any(|row| row.label == labels::MARKET_VALUE));
    assert!(
        rows.iter()
            .any(|row| row.label == labels::VALUATION_PROFIT_LOSS)
    );
    let price = rows
        .iter()
        .find(|row| row.label == labels::STOCK_PRICE)
        .expect("株価の行がある");
    assert!(!price.label_note.contains('('));
    assert!(!price.label_note.contains(')'));
    assert!(!price.label_note.contains("時点"));
    assert!(rows.iter().all(|row| !row.label.contains("時点")));
    assert!(
        rows.iter()
            .any(|row| row.label == labels::ANNUAL_EXPECTED_DIVIDEND)
    );
    assert!(rows.iter().all(|row| row.label != labels::TAX_SUB));
    assert!(!rows.iter().any(|row| row.label.contains('\n')));
}

#[test]
fn holding_rows_keep_dividends_neutral_for_positive_values() {
    let group = tile_group(vec![tile_row("特定", dec!(100), dec!(250_000))]);
    let data = HoldingTilesData::total(&group, &ok_maps("9904", 90.0));
    let rows = super::holding_rows(&data, true);
    for label in [
        labels::PER_SHARE_DIVIDEND,
        labels::ANNUAL_EXPECTED_DIVIDEND,
        labels::ACQUISITION_YIELD,
        labels::AVERAGE_PRICE,
        labels::TOTAL_ACQUISITION,
        labels::STOCK_PRICE,
    ] {
        if let Some(row) = rows.iter().find(|row| row.label == label) {
            assert_eq!(row.tone, SummaryTone::Neutral, "{label}は緑にしない");
            assert_eq!(
                row.rate_tone,
                SummaryTone::Neutral,
                "{label}の率は緑にしない"
            );
        }
    }
    let pnl = rows
        .iter()
        .find(|row| row.label == labels::VALUATION_PROFIT_LOSS)
        .expect("評価損益の行がある");
    assert_eq!(pnl.tone, data.pnl_tone);
    assert_eq!(pnl.rate_tone, data.pnl_rate_tone);
}

#[test]
fn holding_rows_keep_all_three_zero_dividend_fields_for_totals_and_accounts() {
    let group = tile_group(vec![
        tile_row("特定", dec!(100), dec!(250_000)),
        tile_row("NISA成長", dec!(50), dec!(130_000)),
    ]);
    let data = super::holding_section_data(&group, &zero_maps("9904"));
    for tiles in
        std::iter::once(data.total).chain(data.accounts.into_iter().map(|(_, tiles)| tiles))
    {
        let rows = super::holding_rows(&tiles, true);
        for label in [
            labels::PER_SHARE_DIVIDEND,
            labels::ANNUAL_EXPECTED_DIVIDEND,
            labels::ACQUISITION_YIELD,
        ] {
            assert_eq!(
                rows.iter().find(|row| row.label == label).unwrap().value,
                labels::NO_DIVIDEND
            );
        }
    }
}

#[test]
fn holding_rows_hide_common_items_for_accounts() {
    let group = tile_group(vec![
        tile_row("特定", dec!(100), dec!(250_000)),
        tile_row("NISA成長", dec!(50), dec!(130_000)),
    ]);
    let total = HoldingTilesData::total(&group, &DividendMaps::default());
    let rows = super::holding_rows(&total, false);
    assert!(rows.iter().all(|item| item.label != labels::STOCK_PRICE));
    let total_rows = super::holding_rows(&total, true);
    assert!(
        total_rows
            .iter()
            .any(|row| row.label == labels::STOCK_PRICE)
    );
    for row in &group.rows {
        let account = HoldingTilesData::account(row, &group, &DividendMaps::default());
        let rows = super::holding_rows(&account, false);
        assert!(rows.iter().all(|item| item.label != labels::STOCK_PRICE));
        assert!(
            rows.iter()
                .all(|item| item.label != labels::PER_SHARE_DIVIDEND)
        );
    }
}

#[test]
fn holding_price_dates_include_the_year() {
    assert_eq!(labels::price_as_of(Some("2026-10-20")), "2026/10/20");
    assert_eq!(labels::price_as_of(Some("2026-01-05")), "2026/01/05");
    assert_eq!(labels::price_as_of(None), String::new());
    assert_eq!(labels::stock_holding_accounts_label(3), "口座ごと(3)");
}

#[test]
fn select_holding_code_prefers_search_result() {
    assert_eq!(
        select_holding_code(Some("9904".to_string()), "9901".to_string(), "9901"),
        "9904"
    );
    assert_eq!(
        select_holding_code(Some(String::new()), "9901".to_string(), "9901"),
        "9901"
    );
}

#[test]
fn select_holding_code_falls_back_to_url_only_for_matching_input() {
    assert_eq!(
        select_holding_code(None, "9901".to_string(), "9901"),
        "9901"
    );
    assert_eq!(select_holding_code(None, "9901".to_string(), "9921"), "");
    assert_eq!(select_holding_code(None, String::new(), ""), "");
}

#[test]
fn holding_average_weights_each_account_by_shares() {
    let views = [
        tile_row("特定", dec!(100), dec!(100_000)),
        tile_row("一般", dec!(300), dec!(600_000)),
    ];
    let group = find_holding_group(&views, &views[0].code).unwrap();
    let weighted = views
        .iter()
        .map(|row| row.average_price * row.shares)
        .sum::<Decimal>()
        / views.iter().map(|row| row.shares).sum::<Decimal>();
    assert_eq!(group.average_price(), weighted);
}

#[test]
fn find_holding_group_matches_code_and_rejects_empty() {
    let first = tile_row("特定", dec!(100), dec!(250_000));
    let second = tile_row("一般", dec!(200), dec!(400_000));
    let other = HoldingView {
        code: "9905".to_string(),
        ..first.clone()
    };
    let views = [other, first.clone(), second.clone()];
    assert_eq!(
        find_holding_group(&views, "9904"),
        Some(tile_group(vec![first, second]))
    );
    assert!(find_holding_group(&views, "9921").is_none());
    assert!(find_holding_group(&views, "").is_none());
}

#[test]
fn live_search_starts_from_two_chars() {
    assert!(!super::is_live_searchable(""));
    assert!(!super::is_live_searchable("あ"));
    assert!(super::is_live_searchable("あい"));
    assert!(super::is_live_searchable("  あい  "));
    assert!(!super::is_live_searchable(" a "));
}

#[test]
fn highlight_splits_matched_and_unmatched_parts() {
    assert_eq!(
        super::highlight_parts("架空自動車", "架空"),
        vec![("架空".to_string(), true), ("自動車".to_string(), false)]
    );
    assert_eq!(
        super::highlight_parts("架空自動車", "自動車"),
        vec![("架空".to_string(), false), ("自動車".to_string(), true)]
    );
    assert_eq!(
        super::highlight_parts("ＴＥＳＴテスト", "test"),
        vec![
            ("ＴＥＳＴ".to_string(), true),
            ("テスト".to_string(), false)
        ]
    );
    assert_eq!(
        super::highlight_parts("架空自動車", "存在しない"),
        vec![("架空自動車".to_string(), false)]
    );
    assert_eq!(
        super::highlight_parts("架空自動車", ""),
        vec![("架空自動車".to_string(), false)]
    );
}

#[test]
fn held_groups_sort_by_market_value_descending() {
    fn view(code: &str, shares: Decimal, price: Decimal) -> HoldingView {
        HoldingView {
            id: None,
            code: code.to_string(),
            name: code.to_string(),
            account: Some("特定".to_string()),
            shares,
            average_price: price,
            purchase: shares * price,
            current_price: price,
            day_change: None,
            price_as_of: None,
        }
    }
    let views = vec![
        view("9904", dec!(10), dec!(0)),
        view("9903", dec!(10), dec!(1000)),
        view("9901", dec!(10), dec!(1000)),
        view("9901", dec!(100), dec!(0)),
        view("9902", dec!(100), dec!(500)),
    ];
    let groups = super::held_groups_by_market_value(&views);
    assert_eq!(
        groups
            .iter()
            .map(|group| group.code.as_str())
            .collect::<Vec<_>>(),
        ["9902", "9901", "9903", "9904"]
    );
    assert_eq!(
        super::price_for_code(&views, "9901"),
        Some((dec!(1000), None))
    );
    assert!(super::price_for_code(&views, "9999").is_none());
}

#[test]
fn candidate_rows_show_price_and_held_only_for_holdings() {
    fn view(code: &str) -> HoldingView {
        HoldingView {
            id: None,
            code: code.to_string(),
            name: code.to_string(),
            account: Some("特定".to_string()),
            shares: dec!(10),
            average_price: dec!(1000),
            purchase: dec!(10000),
            current_price: dec!(1200),
            day_change: Some(dec!(50)),
            price_as_of: None,
        }
    }
    let candidates = vec![stock("9901"), stock("9902")];
    let views = vec![view("9901")];
    let rows = super::candidate_table_rows(&candidates, &views, "990");
    assert_eq!(rows.len(), 2);
    assert!(rows[0].row.held);
    assert!(rows[0].row.price_text.contains("1,200"));
    assert!(!rows[1].row.held);
    assert_eq!(rows[1].row.price_text, labels::MISSING);
    assert_eq!(rows[1].row.day_change_text, labels::MISSING);
    assert!(rows[0].code_parts.iter().any(|(_, matched)| *matched));
}

#[test]
fn held_rows_sort_by_market_value_and_mark_held() {
    fn view(code: &str, shares: Decimal, price: Decimal) -> HoldingView {
        HoldingView {
            id: None,
            code: code.to_string(),
            name: code.to_string(),
            account: Some("特定".to_string()),
            shares,
            average_price: price,
            purchase: shares * price,
            current_price: price,
            day_change: Some(dec!(10)),
            price_as_of: None,
        }
    }
    let views = vec![
        view("9901", dec!(10), dec!(1000)),
        view("9902", dec!(100), dec!(500)),
    ];
    let groups = super::held_groups_by_market_value(&views);
    let rows = super::held_table_rows(&groups);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].row.code, "9902");
    assert!(rows.iter().all(|item| item.row.held));

    let integers = rows[0].row.price_text.clone();
    let mut mixed = views;
    mixed[0].current_price += dec!(0.25);
    let groups = super::held_groups_by_market_value(&mixed);
    let held = super::held_table_rows(&groups);
    let candidates = groups
        .iter()
        .map(|group| stock(&group.code))
        .collect::<Vec<_>>();
    let found = super::candidate_table_rows(&candidates, &mixed, "99");
    let fraction = |text: &str| text.split_once('.').map(|(_, digits)| digits.len());
    assert!(fraction(&integers).is_none());
    for rows in [held, found] {
        let digits = fraction(&rows[0].row.price_text);
        assert!(digits.is_some());
        assert_eq!(digits, fraction(&rows[1].row.price_text));
    }
}

#[test]
fn stock_link_urls_embed_code_in_all_templates() {
    let links: Vec<_> = stock_link_urls("9921", "架空自動車")
        .into_iter()
        .flat_map(|(_, sites)| sites)
        .collect();
    assert_eq!(links.len(), 12);
    let names: Vec<&str> = links.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        &names[..3],
        &[
            labels::STOCK_LINK_RAKUTEN,
            labels::STOCK_LINK_SBI,
            labels::STOCK_LINK_YAHOO,
        ]
    );
    for (name, url) in &links {
        assert_ne!(*name, "");
        assert!(url.contains("9921"), "{url}");
        assert!(!url.contains(&format!("{{{}}}", "code")), "{url}");
        assert!(url.starts_with("https://"), "{url}");
    }
}

#[test]
fn google_search_preserves_code_and_display_name_in_query() {
    let mut stock = stock("9905");
    stock.name = "架空ＡＢＣ１２３ & ゲーム#+".to_string();
    let groups = stock_link_urls(&stock.code, &stock_display_name(&stock));
    let (_, news) = groups
        .iter()
        .find(|(title, _)| *title == labels::STOCK_NEWS)
        .unwrap();
    let (name, url) = news.last().unwrap();
    assert_eq!(*name, labels::STOCK_LINK_GOOGLE);
    assert!(url.starts_with("https://www.google.com/search?q="));
    assert_eq!(
        crate::urls::tab_query_value(url, "q").as_deref(),
        Some("9905 架空ABC123 & ゲーム#+")
    );
}

fn priced_stock(current: &str, prev: &str, as_of: &str) -> Stock {
    Stock {
        code: "9904".to_string(),
        name: "架空自動車".to_string(),
        date: String::new(),
        market_category: "プライム".to_string(),
        industry_category_33: None,
        industry_category_17: None,
        size_category: None,
        current_price: Some(current.parse().expect("価格")),
        prev_close: Some(prev.parse().expect("前日終値")),
        price_as_of: Some(as_of.to_string()),
    }
}

#[test]
fn stock_price_shows_value_and_day_change() {
    let up = super::stock_price_display(&priced_stock("2600", "2550", "2026-10-20")).unwrap();
    assert_ne!(up.current, labels::MISSING);
    assert_ne!(up.day_change, labels::MISSING);
    assert_eq!(up.day_tone, SummaryTone::Gain);
    assert_ne!(up.as_of, labels::MISSING);

    let down = super::stock_price_display(&priced_stock("2500", "2550", "2026-10-20")).unwrap();
    assert_eq!(down.day_tone, SummaryTone::Loss);
}

#[test]
fn stock_price_hides_day_change_without_prev_close() {
    let no_prev = Stock {
        prev_close: None,
        price_as_of: Some("2026-10-20".to_string()),
        current_price: Some("2600".parse().expect("価格")),
        ..stock("9904")
    };
    let display = super::stock_price_display(&no_prev).unwrap();
    assert_ne!(display.current, labels::MISSING);
    assert_eq!(display.day_change, labels::MISSING);
    assert_eq!(display.day_tone, SummaryTone::Neutral);
}

#[test]
fn stock_price_omits_row_without_shared_price() {
    assert!(super::stock_price_display(&stock("9904")).is_none());
    let mut missing_date = priced_stock("2600", "2550", "2026-10-20");
    missing_date.price_as_of = None;
    assert!(super::stock_price_display(&missing_date).is_none());
}
