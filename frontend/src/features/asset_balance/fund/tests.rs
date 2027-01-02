use super::*;
use crate::features::asset_balance::format;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

fn dec(value: &str) -> Decimal {
    value.parse().unwrap()
}

fn saved_row(
    name: &str,
    account: &str,
    course: Option<&str>,
    market: &str,
    profit: &str,
) -> FundBalanceRow {
    serde_json::from_value(serde_json::json!({
        "id": format!("fund-{name}"),
        "fund_name": name,
        "dividends_course": course,
        "account": account,
        "shares": 10000,
        "average_purchase_price": 10000,
        "total_purchase_amount": 1000,
        "base_price": 11000,
        "base_price_day_change": null,
        "base_price_month_change": null,
        "market_value": dec(market),
        "profit_loss": dec(profit),
        "profit_loss_rate": null,
        "total_return": null,
        "price_as_of": "2026-10-10",
        "price_source": "csv",
        "nav_is_latest": true,
        "expected_nav_date": null,
        "created_at": "2026-10-17T00:00:00Z"
    }))
    .unwrap()
}

#[test]
fn renamed_balances_in_one_course_share_only_the_total_distribution() {
    let current = "架空成長投信(青空)";
    let balance = |name, account| saved_row(name, account, Some("再投資型"), "12000", "2000");
    let mut old = balance("架空旧投信", "特定");
    old.current_fund_name = Some(current.into());
    let rows = [old, balance(current, "特定"), balance(current, "NISA")];
    for (query, count) in [("架空旧投信", 1), ("青空", 3)] {
        let search = AssetSearch {
            text: query.into(),
            ..AssetSearch::default()
        };
        assert_eq!(filter_fund_rows(&rows, &search).len(), count);
    }
    let mut maps = DividendMaps {
        responded: true,
        ..DividendMaps::default()
    };
    for (account, amount) in [("特定", 300), ("NISA", 400)] {
        let key = dividend_per_share::fund_distribution_key(current, account).unwrap();
        *maps.fund_distributions.by_account.entry(key).or_default() += Decimal::from(amount);
    }
    let courses = FundCourses::new(&rows);
    assert_eq!(
        rows.each_ref()
            .map(|row| courses.view(row).distribution(&maps)),
        [
            Err(labels::UnavailableKind::Missing),
            Err(labels::UnavailableKind::Missing),
            Ok(400.0),
        ]
    );
    assert_eq!(courses.distributions(&rows[..1], &maps), None);
    assert_eq!(courses.distributions(&rows[..2], &maps), Some(dec!(300)));
    assert_eq!(courses.distributions(&rows, &maps), Some(dec!(700)));
}

#[test]
fn distributions_require_all_courses_of_each_selected_account() {
    let rows = [
        saved_row("Aファンド", "特定", Some("再投資型"), "12000", "1997"),
        saved_row("Aファンド", "特定", Some("受取型"), "12000", "1999"),
        saved_row("Aファンド", "NISA", Some("受取型"), "10000", "100"),
    ];
    let mut maps = DividendMaps {
        responded: true,
        ..DividendMaps::default()
    };
    for (account, amount) in [("特定・一般", 1600), ("NISA", 400)] {
        let key = dividend_per_share::fund_distribution_key("Aファンド", account).unwrap();
        maps.fund_distributions
            .by_account
            .insert(key, amount.into());
    }
    let courses = FundCourses::new(&rows);
    assert_eq!(
        rows.each_ref()
            .map(|row| courses.view(row).distribution(&maps)),
        [
            Err(labels::UnavailableKind::Missing),
            Err(labels::UnavailableKind::Missing),
            Ok(400.0)
        ]
    );
    assert_eq!(courses.distributions(&rows, &maps), Some(dec!(2000)));
    assert_eq!(courses.distributions(&rows[..2], &maps), Some(dec!(1600)));
    assert_eq!(courses.distributions(&rows[2..], &maps), Some(dec!(400)));
    assert_eq!(courses.distributions(&rows[..1], &maps), None);
    assert_eq!(courses.distributions(&rows[1..], &maps), None);
}

fn rows() -> Vec<FundBalanceRow> {
    vec![
        saved_row("Aファンド", "特定", Some("受取型"), "100", "10"),
        saved_row("Bファンド", "NISA", Some("再投資型"), "300", "-5"),
        saved_row("Cインデックス", "旧NISA", None, "200", "30"),
    ]
}

#[test]
fn filter_by_text_matches_name_and_account() {
    let rows = rows();
    let search = AssetSearch {
        text: "インデックス".to_string(),
        ..Default::default()
    };
    assert_eq!(filter_fund_rows(&rows, &search).len(), 1);
    let search = AssetSearch {
        text: "nisa".to_string(),
        ..Default::default()
    };
    assert_eq!(filter_fund_rows(&rows, &search).len(), 2);
}

#[test]
fn filter_by_accounts_and_courses() {
    let rows = rows();
    let search = AssetSearch {
        accounts: vec!["NISA".to_string(), "旧NISA".to_string()],
        ..Default::default()
    };
    assert_eq!(filter_fund_rows(&rows, &search).len(), 2);

    let search = AssetSearch {
        courses: vec!["再投資型".to_string()],
        ..Default::default()
    };
    let filtered = filter_fund_rows(&rows, &search);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].fund_name, "Bファンド");

    // 組み合わせは AND
    let search = AssetSearch {
        accounts: vec!["旧NISA".to_string()],
        courses: vec!["再投資型".to_string()],
        ..Default::default()
    };
    assert_eq!(filter_fund_rows(&rows, &search), [] as [&FundBalanceRow; 0]);
}

#[test]
fn sort_by_market_value_desc_then_name() {
    let rows = rows();
    let views: Vec<FundView> = rows.iter().map(fund_view).collect();
    let order = sort_fund_views(&views, FundSortKey::MarketValue, SortOrder::Desc);
    let names: Vec<_> = order.iter().map(|&i| views[i].name.as_str()).collect();
    assert_eq!(names, ["Bファンド", "Cインデックス", "Aファンド"]);

    let order = sort_fund_views(&views, FundSortKey::MarketValue, SortOrder::Asc);
    let names: Vec<_> = order.iter().map(|&i| views[i].name.as_str()).collect();
    assert_eq!(names, ["Aファンド", "Cインデックス", "Bファンド"]);
}

#[test]
fn fund_accounts_and_courses_dedup() {
    let rows = vec![
        saved_row("A", "特定", Some("受取型"), "1", "0"),
        saved_row("B", "特定", None, "1", "0"),
        saved_row("C", "NISA", Some("受取型"), "1", "0"),
    ];
    assert_eq!(fund_accounts(&rows), ["特定", "NISA"]);
    assert_eq!(fund_courses(&rows), ["受取型"]);
}

fn saved_fund(
    name: &str,
    price_source: &str,
    nav_is_latest: bool,
    day_change: Option<i64>,
    price_as_of: &str,
    expected_nav_date: Option<&str>,
) -> FundBalanceRow {
    serde_json::from_value(serde_json::json!({
        "id": format!("fund-{name}"),
        "fund_name": name,
        "dividends_course": null,
        "account": "特定",
        "shares": 10000,
        "average_purchase_price": 10000,
        "total_purchase_amount": 1000,
        "base_price": 11000,
        "base_price_day_change": day_change,
        "base_price_month_change": null,
        "market_value": 1100,
        "profit_loss": 100,
        "profit_loss_rate": 10.0,
        "total_return": null,
        "price_as_of": price_as_of,
        "price_source": price_source,
        "nav_is_latest": nav_is_latest,
        "expected_nav_date": expected_nav_date,
        "created_at": "2026-10-17T00:00:00Z",
    }))
    .unwrap()
}

#[test]
fn legacy_csv_estimate_is_not_a_price_date() {
    let mut row = saved_fund("架空投信", "csv", false, None, "2026-10-17", None);
    assert_eq!(fund_view(&row).price_as_of, None);
    row.confirmed_price_as_of = Some("2026-10-10".into());
    assert_eq!(fund_view(&row).price_as_of.as_deref(), Some("2026-10-10"));
}

#[test]
fn view_day_change_is_hidden_when_nav_is_pending() {
    let row = saved_fund(
        "A",
        "csv",
        false,
        Some(50),
        "2026-10-10",
        Some("2026-10-17"),
    );
    let view = fund_view(&row);
    assert!(view.nav_pending());
    assert_eq!(view.view_day_change(), None);
    let title = view.day_change_title().unwrap();
    assert!(title.contains("更新待ち"));

    let latest = saved_fund("B", "api", true, Some(50), "2026-10-17", None);
    let view = fund_view(&latest);
    assert!(!view.nav_pending());
    assert_eq!(view.view_day_change(), Some(dec!(50)));
    let title = view.day_change_title().unwrap();
    assert!(title.contains("自動更新"));
    assert!(title.contains("10/17"));
}

#[test]
fn tab_totals_sum_stock_and_fund_and_wait_for_both() {
    assert_eq!(
        tab_totals(Some(36), Some(36)),
        [Some(72), Some(36), Some(36)]
    );
    assert_eq!(tab_totals(Some(0), Some(5)), [Some(5), Some(0), Some(5)]);
    assert_eq!(tab_totals(None, Some(5)), [None, None, Some(5)]);
    assert_eq!(tab_totals(Some(3), None), [None, Some(3), None]);
    assert_eq!(tab_totals(None, None), [None, None, None]);
}

#[test]
fn tab_label_shows_count_only_when_ready() {
    assert_eq!(AssetKind::All.tab_label(Some(72)), "すべて 72件");
    assert_eq!(
        AssetKind::Stock.tab_label(Some(0)),
        AssetKind::Stock.label()
    );
    assert_eq!(AssetKind::Fund.tab_label(None), "投資信託");
    for kind in AssetKind::ALL {
        assert_eq!(kind.tab_label(None), kind.label());
    }
}

#[test]
fn shared_price_hides_values_measured_at_csv_import() {
    for (source, expected) in [("csv", Some(dec!(1500))), ("api", None)] {
        let mut row = saved_fund("A", source, true, Some(50), "2026-10-17", None);
        row.base_price_month_change = Some(dec!(1500));
        row.total_return = Some(dec!(1500));
        let view = fund_view(&row);
        assert_eq!(view.base_price_month_change, expected);
        assert_eq!(view.total_return, expected);
    }
}

#[test]
fn profit_rate_is_calculated_from_unrounded_amounts() {
    let mut row = saved_fund("A", "api", true, None, "2026-10-17", None);
    row.total_purchase_amount = dec!(11010);
    row.market_value = dec!(11566);
    row.profit_loss = dec!(556);
    row.profit_loss_rate = Some(dec!(5.0500));
    let rate = fund_view(&row).profit_loss_rate;
    assert_eq!(format::format_signed_valuation_rate(rate, 1), "+5.0%");
}
