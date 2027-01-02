use super::{
    CompositionBasis, CompositionGroup, CompositionProduct, CompositionRow, CompositionSource,
    SortInput, SortKey, SortOrder, combine_missing_causes, composition_entries,
    composition_entries_with_causes, composition_legend_split, composition_percentages,
    composition_rows, composition_sources, donut, sort_holdings,
};
use crate::api::dto::FundPriceSource;
use crate::features::asset_balance;
use crate::features::asset_balance::fund::FundView;
use crate::features::asset_balance::holdings::{HoldingDividend, HoldingView};
use crate::features::asset_balance::model::ValuationInput;
use crate::ui::badge::AccountKind;
use crate::ui::composition::ChartColor;
use crate::ui::labels::UnavailableKind;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

fn sort_input(
    code: &str,
    market: Decimal,
    purchase: Decimal,
    annual: Option<f64>,
) -> SortInput<'static> {
    let dividend = Box::leak(Box::new(HoldingDividend {
        per_share: annual.map(|v| v / 100.0),
        annual,
        yield_value: annual.map(|v| v / asset_balance::dec_to_f64(&purchase) * 100.0),
        status: None,
        responded: true,
    }));
    SortInput {
        code: Box::leak(code.to_string().into_boxed_str()),
        valuation: ValuationInput {
            current_price: market,
            shares: dec!(1),
            total_purchase_amount: purchase,
        },
        dividend: &*dividend,
    }
}

#[test]
fn sort_holdings_orders_by_market_value_desc() {
    let inputs = vec![
        sort_input("9904", dec!(100), dec!(80), Some(10.0)),
        sort_input("9914", dec!(200), dec!(150), Some(20.0)),
        sort_input("9999", dec!(50), dec!(40), Some(5.0)),
    ];
    let order = sort_holdings(inputs, SortKey::MarketValue, SortOrder::Desc);
    assert_eq!(order, vec![1, 0, 2]);
}

#[test]
fn sort_holdings_keeps_code_order_when_fractional_values_are_equal() {
    let mut later = sort_input("9914", dec!(0.1), dec!(0.1), None);
    later.valuation.shares = dec!(3);
    let earlier = sort_input("9904", dec!(0.30), dec!(0.1), None);
    let unpriced = sort_input("9901", dec!(0), dec!(0.1), None);
    for order in [SortOrder::Desc, SortOrder::Asc] {
        for key in [SortKey::MarketValue, SortKey::ProfitLoss] {
            let inputs = vec![unpriced.clone(), later.clone(), earlier.clone()];
            assert_eq!(sort_holdings(inputs, key, order), vec![2, 1, 0]);
        }
    }
}

#[test]
fn sort_holdings_orders_by_profit_loss_asc() {
    let inputs = vec![
        sort_input("9904", dec!(100), dec!(80), Some(10.0)),
        sort_input("9914", dec!(200), dec!(150), Some(20.0)),
        sort_input("9999", dec!(50), dec!(40), Some(5.0)),
    ];
    let order = sort_holdings(inputs, SortKey::ProfitLoss, SortOrder::Asc);
    assert_eq!(order, vec![2, 0, 1]);
}

#[test]
fn sort_holdings_orders_by_dividend_desc() {
    let inputs = vec![
        sort_input("9904", dec!(100), dec!(80), Some(10.0)),
        sort_input("9914", dec!(200), dec!(150), Some(20.0)),
        sort_input("9999", dec!(50), dec!(40), Some(5.0)),
    ];
    let order = sort_holdings(inputs, SortKey::Dividend, SortOrder::Desc);
    assert_eq!(order, vec![1, 0, 2]);
}

#[test]
fn sort_holdings_orders_by_yield_asc() {
    let inputs = vec![
        sort_input("9904", dec!(100), dec!(80), Some(10.0)),
        sort_input("9914", dec!(200), dec!(150), Some(20.0)),
        sort_input("9999", dec!(50), dec!(40), Some(5.0)),
    ];
    let order = sort_holdings(inputs, SortKey::Yield, SortOrder::Asc);
    // 9904 と 9999 は利回り同値のためコード順
    assert_eq!(order, vec![0, 2, 1]);
}

#[test]
fn sort_holdings_places_uncomputable_at_end_regardless_of_order() {
    let inputs = vec![
        sort_input("9904", dec!(100), dec!(80), Some(10.0)),
        sort_input("9914", dec!(0), dec!(150), Some(20.0)),
        sort_input("9999", dec!(50), dec!(40), Some(5.0)),
    ];
    let desc = sort_holdings(inputs.clone(), SortKey::MarketValue, SortOrder::Desc);
    assert_eq!(desc, vec![0, 2, 1]);
    let asc = sort_holdings(inputs, SortKey::MarketValue, SortOrder::Asc);
    assert_eq!(asc, vec![2, 0, 1]);
}

#[test]
fn sort_holdings_breaks_ties_by_code() {
    let inputs = vec![
        sort_input("9904", dec!(100), dec!(80), Some(10.0)),
        sort_input("9914", dec!(100), dec!(80), Some(10.0)),
        sort_input("9999", dec!(100), dec!(80), Some(10.0)),
    ];
    let order = sort_holdings(inputs, SortKey::MarketValue, SortOrder::Desc);
    assert_eq!(order, vec![0, 1, 2]);
}

#[test]
fn composition_group_and_basis_labels_are_distinct() {
    let labels: Vec<&str> = CompositionGroup::ALL
        .iter()
        .map(|group| group.label())
        .collect();
    for (index, label) in labels.iter().enumerate() {
        assert_ne!(*label, "");
        assert!(
            !labels[..index].contains(label),
            "区分のラベルが重複している: {label}"
        );
    }
    assert_eq!(CompositionBasis::MarketValue.value(), "market_value");
    assert_eq!(CompositionBasis::Dividend.value(), "dividend");
    assert_ne!(
        CompositionBasis::MarketValue.label(),
        CompositionBasis::Dividend.label()
    );
}

fn composition_stock(
    code: &str,
    name: &str,
    account: Option<&str>,
    id: Option<&str>,
) -> HoldingView {
    HoldingView {
        id: id.map(str::to_string),
        code: code.to_string(),
        name: name.to_string(),
        account: account.map(str::to_string),
        shares: dec!(100),
        average_price: dec!(100),
        purchase: dec!(100),
        current_price: dec!(100),
        day_change: None,
        price_as_of: None,
    }
}

fn composition_fund(name: &str, account: &str, course: Option<&str>) -> FundView {
    FundView {
        id: Some(format!("fund-{name}")),
        name: name.to_string(),
        account: account.to_string(),
        course: course.map(str::to_string),
        multiple_balances: false,
        shares: dec!(10000),
        average_purchase_price: dec!(10000),
        purchase: dec!(100_000),
        base_price: Some(dec!(11000)),
        base_price_day_change: None,
        base_price_month_change: None,
        market_value: Some(dec!(110_000)),
        profit_loss: Some(dec!(10000)),
        profit_loss_rate: None,
        total_return: None,
        price_as_of: None,
        price_source: FundPriceSource::Csv,
        is_nav_latest: true,
        expected_nav_date: None,
    }
}

fn composition_source(
    name: &str,
    sub: &str,
    account: Option<&str>,
    product: CompositionProduct,
    href: Option<&str>,
) -> CompositionSource {
    CompositionSource {
        name: name.to_string(),
        sub: sub.to_string(),
        account: account.map(str::to_string),
        product,
        href: href.map(str::to_string),
        valuation: None,
    }
}

fn mixed_sources() -> (Vec<CompositionSource>, Vec<Option<f64>>) {
    let sources = vec![
        composition_source(
            "架空自動車",
            "9904",
            Some("特定"),
            CompositionProduct::Stock,
            Some("1"),
        ),
        composition_source(
            "架空自動車",
            "9904",
            Some("NISA"),
            CompositionProduct::Stock,
            Some("2"),
        ),
        composition_source(
            "架空電機",
            "9914",
            Some("特定"),
            CompositionProduct::Stock,
            Some("3"),
        ),
        composition_source(
            "ファンドA",
            "",
            Some("特定"),
            CompositionProduct::Fund,
            Some("4"),
        ),
        composition_source(
            "ファンドB",
            "",
            Some("NISA"),
            CompositionProduct::Fund,
            Some("5"),
        ),
    ];
    let basis = vec![Some(300.0), Some(100.0), Some(200.0), Some(400.0), None];
    (sources, basis)
}

#[test]
fn composition_sources_map_stock_and_fund_rows() {
    let views = vec![composition_stock(
        "9904",
        "架空自動車",
        Some("特定"),
        Some("1"),
    )];
    let funds = vec![composition_fund("ファンドA", "特定", Some("再投資型"))];
    let sources = composition_sources(&views, &funds);
    assert_eq!(sources.len(), 2);
    assert_eq!(sources[0].sub, "9904");
    assert_eq!(sources[0].href.as_deref(), Some("/search?code=9904"));
    assert_eq!(sources[1].sub, "再投資型");
    assert_eq!(
        sources[1].href.as_deref(),
        Some("/assetbalance/funds/fund-ファンドA")
    );
}

#[test]
fn composition_sources_keep_fixed_sub_per_product() {
    let views = vec![composition_stock(
        "9936",
        "架空食品",
        Some("特定"),
        Some("1"),
    )];
    let funds = vec![
        composition_fund("ファンドA", "特定", Some("再投資型")),
        composition_fund("ファンドB", "特定", None),
    ];
    let sources = composition_sources(&views, &funds);
    assert_eq!(sources[0].sub, "9936");
    assert_eq!(sources[1].sub, "再投資型");
    assert_eq!(sources[2].sub, crate::ui::labels::MISSING);
    assert_ne!(sources[2].sub, "");
}

#[test]
fn composition_amounts_use_integer_yen_like_other_totals() {
    let total = crate::features::asset_balance::format_valuation_amount(Some(dec!(51_387_875.56)));
    assert!(!total.contains('.'));
    assert!(total.contains("51,387,876"));
    let row = crate::features::asset_balance::format_row_valuation_amount(Some(dec!(12_345.67)));
    assert!(!row.contains('.'));
}

#[test]
fn composition_profit_matches_filtered_totals_and_the_whole_portfolio() {
    use crate::features::asset_balance::{fund, model, search, store};
    use crate::testing::asset_balance as fixtures;

    let stock = |code, account: &str, price| {
        let mut row = fixtures::balance_row(code);
        row.account = Some(account.try_into().unwrap());
        row.current_price = price;
        row.total_purchase_amount = dec!(250000.49);
        row
    };
    let stocks = [
        stock(9901, "特定・一般", dec!(2501)),
        stock(9902, "特定・一般", dec!(2501)),
        stock(9903, "一般", dec!(0)),
        stock(9904, "特定", dec!(2500)),
        stock(9905, "旧NISA", dec!(0)),
    ];
    let fund = |account: &str, market, profit| {
        let mut row = fixtures::fund_row(market, profit, None);
        row.account = account.try_into().unwrap();
        row.fund_name = "架空の複数口座投信".into();
        row
    };
    let mut missing = fund("特定・一般", "0", "-1000");
    missing.base_price = Decimal::ZERO;
    let funds = [
        fund("特定・一般", "1100", "100"),
        fund("一般", "800", "-200"),
        missing,
    ];
    let sources = super::market_sources(
        &stocks,
        &funds,
        &store::all_portfolio_views(&stocks),
        &funds.iter().map(fund::fund_view).collect::<Vec<_>>(),
    );
    let basis = sources
        .iter()
        .map(|source| {
            source
                .valuation
                .unwrap()
                .market
                .as_ref()
                .map(asset_balance::dec_to_f64)
        })
        .collect::<Vec<_>>();
    let filtered = |accounts| {
        let search = fund::AssetSearch {
            accounts,
            ..Default::default()
        };
        model::stock_summary(&search::filter_asset_balances(&stocks, &search), None).combine(
            model::fund_summary(&fund::filter_fund_rows(&funds, &search), None),
        )
    };
    let overall = filtered(vec![]);
    let accounts = composition_entries(&sources, CompositionGroup::Account, &basis);
    let products = composition_entries(&sources, CompositionGroup::Product, &basis);
    for entries in [&accounts, &products] {
        let sum = entries
            .iter()
            .map(|entry| entry.valuation.unwrap())
            .reduce(model::ValuationTotals::combine)
            .unwrap();
        assert_eq!(sum.profit, overall.profit);
        assert_eq!(sum.profit_rate(), overall.profit_rate());
    }
    for entry in &accounts {
        let expected = filtered(vec![entry.name.clone()]);
        let actual = entry.valuation.unwrap();
        assert_eq!(actual.profit, expected.profit);
        assert_eq!(actual.profit_rate(), expected.profit_rate());
    }
    let profit = |name| {
        accounts
            .iter()
            .find(|entry| entry.name == name)
            .unwrap()
            .valuation
            .unwrap()
            .profit
    };
    assert_eq!(profit("特定・一般"), Some(dec!(300)));
    assert_eq!(profit("一般"), Some(dec!(-200)));
    assert_eq!(profit("特定"), Some(Decimal::ZERO));
    assert_eq!(profit("旧NISA"), None);
    assert_eq!(products[0].valuation.unwrap().profit, Some(dec!(200)));
    assert_eq!(products[1].valuation.unwrap().profit, Some(dec!(-100)));
    assert!(
        composition_entries(&sources, CompositionGroup::Holding, &basis)
            .iter()
            .all(|entry| entry.valuation.is_none())
    );
}

#[test]
fn composition_entries_group_by_product_type_not_by_code() {
    let (sources, basis) = mixed_sources();
    let product = composition_entries(&sources, CompositionGroup::Product, &basis);
    assert_eq!(product.len(), 2);
    assert_eq!(product[0].name, "国内株式");
    assert_eq!(product[0].value, Some(600.0));
    assert_eq!(product[0].holdings, 3);
    assert_eq!(product[1].name, "投資信託");
    assert_eq!(product[1].value, Some(400.0));
    assert_eq!(product[1].holdings, 2);
}

#[test]
fn composition_groups_share_the_same_total_and_amounts() {
    let (sources, basis) = mixed_sources();
    let mut totals = Vec::new();
    for group in CompositionGroup::ALL {
        let entries = composition_entries(&sources, group, &basis);
        let (total, _) =
            composition_percentages(&entries.iter().map(|entry| entry.value).collect::<Vec<_>>());
        totals.push(total);
    }
    assert_eq!(totals, vec![1000.0, 1000.0, 1000.0]);

    let product = composition_entries(&sources, CompositionGroup::Product, &basis);
    let stock_total: f64 = basis[..3].iter().map(|value| value.unwrap_or(0.0)).sum();
    assert_eq!(
        product
            .iter()
            .find(|entry| entry.name == "国内株式")
            .and_then(|entry| entry.value),
        Some(stock_total)
    );
    let account = composition_entries(&sources, CompositionGroup::Account, &basis);
    let tokutei_total: f64 = [basis[0], basis[2], basis[3]]
        .iter()
        .map(|value| value.unwrap_or(0.0))
        .sum();
    assert_eq!(
        account
            .iter()
            .find(|entry| entry.name == "特定")
            .and_then(|entry| entry.value),
        Some(tokutei_total)
    );
}

#[test]
fn composition_entries_merge_accounts_for_holding_and_holdings_for_account() {
    let (sources, _) = mixed_sources();
    let basis = vec![
        Some(300.0),
        Some(100.0),
        Some(200.0),
        Some(400.0),
        Some(50.0),
    ];

    let holding = composition_entries(&sources, CompositionGroup::Holding, &basis);
    assert_eq!(holding.len(), 4);
    let car = holding
        .iter()
        .find(|entry| entry.name == "架空自動車")
        .unwrap();
    assert_eq!(car.sub, "9904");
    assert_eq!(car.value, Some(400.0));
    assert_eq!(car.holdings, 2);

    let account = composition_entries(&sources, CompositionGroup::Account, &basis);
    assert_eq!(account.len(), 2);
    assert_eq!(account[0].name, "特定");
    assert_eq!(account[0].value, Some(900.0));
    assert_eq!(account[0].holdings, 3);
    assert_eq!(account[1].name, "NISA");
}

#[test]
fn dividend_sources_merge_courses_before_assigning_account_links() {
    let mut funds = [
        composition_fund("架空Ａ", "特定", Some("受取型")),
        composition_fund("架空A", "特定", Some("再投資型")),
        composition_fund("架空A", "NISA", Some("受取型")),
        composition_fund("架空B", "特定", Some("再投資型")),
    ];
    let sources = composition_sources(&[], &super::dividend_funds(&funds));
    funds.reverse();
    assert_eq!(
        sources,
        composition_sources(&[], &super::dividend_funds(&funds))
    );
    assert_eq!(sources.len(), 3);
    assert_eq!(sources[0].name, sources[1].name);
    assert!(sources[0].href.is_some());
    assert!(sources[1].href.is_none());
    assert_eq!(sources[2], composition_sources(&[], &funds[..1])[0]);
    let entries = composition_entries(
        &sources,
        CompositionGroup::Holding,
        &[Some(400.0), Some(1600.0), Some(1000.0)],
    );
    let merged = super::merge_dividend_courses(entries);
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0].value, Some(2000.0));
    assert_eq!(merged[0].fund_accounts.len(), 2);
    assert!(merged[0].href.is_none());
}

#[test]
fn merging_courses_keeps_rounding_of_other_holdings() {
    let mut funds = vec![
        composition_fund("架空A", "NISA", Some("受取型")),
        composition_fund("架空A", "特定", Some("再投資型")),
    ];
    funds.extend((0..28).map(|i| composition_fund(&format!("架空B{i}"), "特定", Some("受取型"))));
    funds.push(composition_fund("架空C", "特定", None));
    funds.push(composition_fund("架空D", "特定", None));
    let mut amounts = vec![Some(1280.0); 30];
    amounts.extend([Some(1600.0), Some(1000.0)]);
    let entries = composition_entries(
        &composition_sources(&[], &funds),
        CompositionGroup::Holding,
        &amounts,
    );
    let merged = super::merge_dividend_courses(entries.clone());
    for entry in entries.iter().filter(|entry| entry.name != "架空A") {
        assert!(merged.contains(entry));
    }
    assert!(
        (merged
            .iter()
            .map(|entry| entry.display_percentage)
            .sum::<f64>()
            - 100.0)
            .abs()
            < 1e-9
    );
}

#[test]
fn composition_entries_separate_fund_courses_and_link_only_to_a_shared_page() {
    let fund = |sub, account, href| {
        composition_source(
            "ファンドA",
            sub,
            Some(account),
            CompositionProduct::Fund,
            Some(href),
        )
    };
    let stock = |account| {
        composition_source(
            "架空自動車",
            "9904",
            Some(account),
            CompositionProduct::Stock,
            Some("/search?code=9904"),
        )
    };
    let sources = [
        fund("再投資型", "特定", "/funds/1"),
        fund("再投資型", "NISA", "/funds/2"),
        fund("受取型", "特定", "/funds/3"),
        stock("特定"),
        stock("NISA"),
    ];
    let basis = [Some(300.0), Some(200.0), Some(50.0), Some(20.0), Some(10.0)];
    let entries = composition_entries(&sources, CompositionGroup::Holding, &basis);
    let summary: Vec<_> = entries
        .iter()
        .map(|entry| (entry.sub.as_str(), entry.value, entry.href.as_deref()))
        .collect();
    assert_eq!(
        summary,
        [
            ("再投資型", Some(500.0), None),
            ("受取型", Some(50.0), Some("/funds/3")),
            ("9904", Some(30.0), Some("/search?code=9904")),
        ]
    );
}

#[test]
fn composition_entries_put_zero_and_uncomputable_last() {
    let sources = vec![
        composition_source(
            "A",
            "9904",
            Some("特定"),
            CompositionProduct::Stock,
            Some("1"),
        ),
        composition_source(
            "B",
            "9914",
            Some("特定"),
            CompositionProduct::Stock,
            Some("2"),
        ),
        composition_source(
            "C",
            "9920",
            Some("特定"),
            CompositionProduct::Stock,
            Some("3"),
        ),
    ];
    let entries = composition_entries(
        &sources,
        CompositionGroup::Holding,
        &[Some(100.0), Some(0.0), None],
    );
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].name, "A");
    assert_eq!(entries[1].value, Some(0.0));
    assert_eq!(entries[2].value, None);
}

#[test]
fn composition_percentages_distinguish_zero_from_missing_unless_total_is_zero() {
    let (total, percentages) = composition_percentages(&[Some(150.0), Some(50.0), Some(0.0), None]);
    assert_eq!(total, 200.0);
    assert_eq!(percentages.len(), 4);
    assert!(percentages[0].is_some_and(|value| (value - 75.0).abs() < 1e-9));
    assert!(percentages[1].is_some_and(|value| (value - 25.0).abs() < 1e-9));
    assert_eq!(percentages[2], Some(0.0));
    assert_eq!(percentages[3], None);

    let (total, percentages) = composition_percentages(&[Some(0.0), None]);
    assert_eq!(total, 0.0);
    assert_eq!(percentages, vec![None, None]);
}

fn composition_stock_sources() -> (Vec<CompositionSource>, Vec<Option<f64>>) {
    let sources = vec![
        composition_source(
            "A",
            "9904",
            Some("特定"),
            CompositionProduct::Stock,
            Some("1"),
        ),
        composition_source(
            "B",
            "9914",
            Some("特定"),
            CompositionProduct::Stock,
            Some("2"),
        ),
        composition_source(
            "C",
            "9920",
            Some("特定"),
            CompositionProduct::Stock,
            Some("3"),
        ),
        composition_source(
            "D",
            "9930",
            Some("特定"),
            CompositionProduct::Stock,
            Some("4"),
        ),
        composition_source(
            "E",
            "9940",
            Some("特定"),
            CompositionProduct::Stock,
            Some("5"),
        ),
    ];
    let basis = vec![Some(50.0), Some(30.0), Some(9.0), Some(8.9), Some(2.1)];
    (sources, basis)
}

#[test]
fn composition_rows_keep_every_entry_without_other() {
    let (sources, basis) = composition_stock_sources();
    let entries = composition_entries(&sources, CompositionGroup::Holding, &basis);
    let (_, percentages) =
        composition_percentages(&entries.iter().map(|entry| entry.value).collect::<Vec<_>>());
    let rows = composition_rows(CompositionGroup::Holding, &entries, &percentages);
    assert_eq!(rows.len(), 5);
    assert!(!rows.iter().any(|row| row.name.contains("その他")));
    assert_eq!(rows[0].name, "A");
    assert!(rows[0].computable);
    assert_eq!(rows[4].name, "E");
    assert!(rows[4].computable);
}

#[test]
fn composition_rows_keep_uncomputable_as_their_own_row_at_the_end() {
    let sources = vec![
        composition_source(
            "A",
            "9904",
            Some("特定"),
            CompositionProduct::Stock,
            Some("1"),
        ),
        composition_source(
            "B",
            "9914",
            Some("特定"),
            CompositionProduct::Stock,
            Some("2"),
        ),
    ];
    let entries = composition_entries(&sources, CompositionGroup::Holding, &[Some(100.0), None]);
    let (_, percentages) =
        composition_percentages(&entries.iter().map(|entry| entry.value).collect::<Vec<_>>());
    let rows = composition_rows(CompositionGroup::Holding, &entries, &percentages);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].name, "A");
    assert!(rows[0].computable);
    assert_eq!(rows[1].name, "B");
    assert!(!rows[1].computable);
    assert_eq!(rows[1].value, None);
}

#[test]
fn composition_legend_takes_top_five_in_ratio_order_without_gaps() {
    let (sources, basis) = composition_stock_sources();
    let entries = composition_entries(&sources, CompositionGroup::Holding, &basis);
    let (visible, others) = composition_legend_split(entries.len());
    assert_eq!((visible, others), (5, 0));
    let names: Vec<&str> = entries
        .iter()
        .take(visible)
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(names, vec!["A", "B", "C", "D", "E"]);
}

#[test]
fn composition_legend_groups_the_sixth_and_later_into_others() {
    let sources: Vec<CompositionSource> = (0..7)
        .map(|i| {
            composition_source(
                &format!("銘柄{i:02}"),
                &format!("99{i:02}"),
                Some("特定"),
                CompositionProduct::Stock,
                None,
            )
        })
        .collect();
    let basis: Vec<Option<f64>> = vec![
        Some(40.0),
        Some(20.0),
        Some(15.0),
        Some(10.0),
        Some(8.0),
        Some(4.0),
        Some(3.0),
    ];
    let entries = composition_entries(&sources, CompositionGroup::Holding, &basis);
    assert_eq!(entries.len(), 7);
    let (visible, others) = composition_legend_split(entries.len());
    assert_eq!((visible, others), (5, 2));
    let names: Vec<&str> = entries
        .iter()
        .take(visible)
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(
        names,
        vec!["銘柄00", "銘柄01", "銘柄02", "銘柄03", "銘柄04"]
    );
}

#[test]
fn composition_legend_shows_all_when_five_or_fewer() {
    assert_eq!(composition_legend_split(2), (2, 0));
    assert_eq!(composition_legend_split(5), (5, 0));
    assert_eq!(composition_legend_split(0), (0, 0));
    let (sources, basis) = mixed_sources();
    let product = composition_entries(&sources, CompositionGroup::Product, &basis);
    let (visible, others) = composition_legend_split(product.len());
    assert_eq!(product.len(), 2);
    assert_eq!((visible, others), (2, 0));
}

#[test]
fn composition_legend_keeps_ratio_order_for_uncomputable_last() {
    let sources = vec![
        composition_source(
            "A",
            "9904",
            Some("特定"),
            CompositionProduct::Stock,
            Some("1"),
        ),
        composition_source(
            "B",
            "9914",
            Some("特定"),
            CompositionProduct::Stock,
            Some("2"),
        ),
    ];
    let entries = composition_entries(&sources, CompositionGroup::Holding, &[Some(100.0), None]);
    let (visible, others) = composition_legend_split(entries.len());
    assert_eq!((visible, others), (2, 0));
    assert_eq!(entries[0].name, "A");
    assert_eq!(entries[1].value, None);
}

#[test]
fn holdings_in_the_legend_have_distinct_colors_and_neighbors_never_match() {
    let sources: Vec<_> = (0..8)
        .map(|index| {
            composition_source(
                &format!("銘柄{index}"),
                &format!("990{index}"),
                Some("特定"),
                CompositionProduct::Stock,
                Some("1"),
            )
        })
        .collect();
    let basis: Vec<_> = (0..8).map(|index| Some(100.0 - f64::from(index))).collect();
    let entries = composition_entries(&sources, CompositionGroup::Holding, &basis);
    let (_, percentages) =
        composition_percentages(&entries.iter().map(|entry| entry.value).collect::<Vec<_>>());
    let colors: Vec<_> = composition_rows(CompositionGroup::Holding, &entries, &percentages)
        .iter()
        .map(|row| row.color)
        .collect();
    let top = &colors[..5];
    assert!(
        top.iter()
            .enumerate()
            .all(|(i, color)| !top[..i].contains(color))
    );
    assert!(colors.windows(2).all(|pair| pair[0] != pair[1]));
    assert!(colors[5..].iter().all(|color| !top.contains(color)));
    assert_eq!(colors[5], colors[7]);
}

#[test]
fn composition_uses_the_account_kind_even_when_amounts_change_order() {
    let sources = ["新NISA", "架空口座"].map(|account| {
        composition_source(
            "架空株式",
            "9901",
            Some(account),
            CompositionProduct::Stock,
            Some("1"),
        )
    });
    for basis in [[Some(1.0), Some(2.0)], [Some(2.0), Some(1.0)]] {
        let entries = composition_entries(&sources, CompositionGroup::Account, &basis);
        let (_, percentages) =
            composition_percentages(&entries.iter().map(|entry| entry.value).collect::<Vec<_>>());
        let rows = composition_rows(CompositionGroup::Account, &entries, &percentages);
        assert_eq!(rows.len(), 2);
        for (row, slice) in rows.iter().zip(donut::donut_slices(&rows)) {
            let kind = if row.name == "NISA" {
                AccountKind::Nisa
            } else {
                AccountKind::Unknown
            };
            assert_eq!(row.color, ChartColor::Account(kind));
            assert_eq!(slice.color, row.color);
        }
    }
}

#[test]
fn sort_holdings_allows_other_keys_while_dividend_pending() {
    let mut pending = sort_input("0001", dec!(100), dec!(80), None);
    let pending_dividend = Box::leak(Box::new(HoldingDividend {
        per_share: None,
        annual: None,
        yield_value: None,
        status: Some("pending".to_string()),
        responded: true,
    }));
    pending.dividend = &*pending_dividend;
    let inputs = vec![
        pending,
        sort_input("9904", dec!(200), dec!(150), Some(20.0)),
        sort_input("9999", dec!(50), dec!(40), Some(5.0)),
    ];
    let order = sort_holdings(inputs, SortKey::MarketValue, SortOrder::Desc);
    assert_eq!(order, vec![1, 0, 2]);
}

#[test]
fn combine_missing_causes_prefers_out_of_scope_only_then_pending() {
    use UnavailableKind::{NoDividend, OutOfScope, Pending, Unavailable};
    assert_eq!(
        combine_missing_causes(&[OutOfScope, OutOfScope]),
        OutOfScope
    );
    assert_eq!(
        combine_missing_causes(&[OutOfScope, Unavailable]),
        Unavailable
    );
    assert_eq!(combine_missing_causes(&[Pending, OutOfScope]), Pending);
    assert_eq!(
        combine_missing_causes(&[NoDividend, NoDividend]),
        NoDividend
    );
    assert_eq!(
        combine_missing_causes(&[NoDividend, Unavailable]),
        Unavailable
    );
}

#[test]
fn entries_with_causes_keep_reasons_for_each_holding() {
    use UnavailableKind::{NoDividend, OutOfScope, Unavailable};
    let (sources, _) = mixed_sources();
    let basis = vec![Some(300.0), None, None, None, None];
    let causes = vec![
        None,
        Some(Unavailable),
        Some(NoDividend),
        Some(OutOfScope),
        Some(Unavailable),
    ];
    let entries =
        composition_entries_with_causes(&sources, CompositionGroup::Holding, &basis, &causes);
    assert_eq!(entries.len(), 4);
    assert_eq!(entries[0].value, Some(300.0));
    assert_eq!(entries[0].missing, None);
    assert_eq!(entries[1].value, None);
    assert_eq!(entries[1].missing, Some(NoDividend));
    assert_eq!(entries[2].name, "ファンドA");
    assert_eq!(entries[2].value, None);
    assert_eq!(entries[2].missing, Some(OutOfScope));
    assert_eq!(entries[3].name, "ファンドB");
    assert_eq!(entries[3].value, None);
    assert_eq!(entries[3].missing, Some(Unavailable));
}

#[test]
fn grouped_dividends_wait_for_pending_members_before_showing_zero() {
    use CompositionProduct::{Fund, Stock};
    use UnavailableKind::{NoDividend, Pending};
    let sources = [
        composition_source("架空自動車", "9904", Some("特定"), Stock, None),
        composition_source("架空電機", "9914", Some("特定"), Stock, None),
        composition_source("ファンドB", "", Some("NISA"), Fund, None),
    ];
    for group in [CompositionGroup::Product, CompositionGroup::Account] {
        for known in [0.0, 50.0] {
            let cause = (known == 0.0).then_some(NoDividend);
            let entries = composition_entries_with_causes(
                &sources,
                group,
                &[Some(known), None, Some(300.0)],
                &[cause, Some(Pending), None],
            );
            let (total, rates) = composition_percentages(
                &entries.iter().map(|entry| entry.value).collect::<Vec<_>>(),
            );
            assert_eq!(total, 300.0);
            assert_eq!(entries[1].value, None);
            assert_eq!(entries[1].missing, Some(Pending));
            assert_eq!(rates[1], None);
        }
        let entries = composition_entries_with_causes(
            &sources,
            group,
            &[Some(0.0), Some(0.0), Some(300.0)],
            &[Some(NoDividend), Some(NoDividend), None],
        );
        let (_, rates) =
            composition_percentages(&entries.iter().map(|entry| entry.value).collect::<Vec<_>>());
        assert_eq!(entries[1].value, Some(0.0));
        assert_eq!(entries[1].missing, None);
        assert_eq!(rates[1], Some(0.0));
    }
}

#[test]
fn entries_with_causes_combine_account_members() {
    use UnavailableKind::{NoDividend, OutOfScope, Unavailable};
    let (sources, basis) = mixed_sources();
    // 特定: 株式(値あり)・株式(欠測)・投信(対象外) → 値があるので理由なし
    let causes = vec![
        None,
        Some(Unavailable),
        Some(NoDividend),
        Some(OutOfScope),
        Some(OutOfScope),
    ];
    let account =
        composition_entries_with_causes(&sources, CompositionGroup::Account, &basis, &causes);
    let tokutei = account.iter().find(|entry| entry.name == "特定").unwrap();
    assert!(tokutei.value.is_some());
    assert_eq!(tokutei.missing, None);

    // 全行が算出不可のときだけ理由が付く。対象外だけなら対象外、混ざれば欠測
    let no_values = vec![None, None, None, None, None];
    let all_out = vec![
        Some(OutOfScope),
        Some(OutOfScope),
        Some(OutOfScope),
        Some(OutOfScope),
        Some(OutOfScope),
    ];
    let entries =
        composition_entries_with_causes(&sources, CompositionGroup::Account, &no_values, &all_out);
    assert!(entries.iter().all(|entry| entry.value.is_none()));
    // 2口座とも対象外だけの集まりになる
    assert!(
        entries
            .iter()
            .all(|entry| entry.missing == Some(OutOfScope))
    );
    let mixed = vec![
        Some(Unavailable),
        Some(OutOfScope),
        Some(NoDividend),
        Some(OutOfScope),
        Some(OutOfScope),
    ];
    let entries =
        composition_entries_with_causes(&sources, CompositionGroup::Account, &no_values, &mixed);
    // 特定は欠測と無配と対象外の混ざりのため欠測、NISA は対象外だけのため対象外
    assert_eq!(
        entries
            .iter()
            .find(|entry| entry.name == "特定")
            .and_then(|entry| entry.missing),
        Some(Unavailable)
    );
    assert_eq!(
        entries
            .iter()
            .find(|entry| entry.name == "NISA")
            .and_then(|entry| entry.missing),
        Some(OutOfScope)
    );
}

fn donut_row(percentage: f64) -> CompositionRow {
    CompositionRow {
        name: "架空銘柄".to_string(),
        sub: String::new(),
        value: (percentage > 0.0).then_some(percentage),
        missing: None,
        percentage,
        display_percentage: percentage,
        computable: percentage > 0.0,
        color: ChartColor::Holding(0),
        holdings: 1,
        href: None,
    }
}

#[test]
fn donut_slices_follow_each_other_and_skip_rows_without_a_share() {
    let slices = donut::donut_slices(&[donut_row(60.0), donut_row(0.0), donut_row(40.0)]);
    let ranges: Vec<_> = slices
        .iter()
        .map(|slice| (slice.start, slice.percentage))
        .collect();
    assert_eq!(ranges, [(0.0, 60.0), (60.0, 40.0)]);
}

#[test]
fn donut_gaps_separate_wide_slices_only() {
    let gaps = |percentages: &[f64]| {
        let rows: Vec<_> = percentages.iter().copied().map(donut_row).collect();
        donut::donut_gaps(&donut::donut_slices(&rows)).len()
    };
    assert_eq!(gaps(&[60.0, 40.0]), 2);
    assert_eq!(gaps(&[60.0, 40.0, 0.0]), 2);
    assert_eq!(gaps(&[60.0, 39.5, 0.5]), 1);
    assert_eq!(gaps(&[60.0, 38.0, 1.0, 1.0]), 1);
    assert_eq!(gaps(&[100.0]), 0);
    assert_eq!(gaps(&[100.0, 0.0]), 0);
    assert_eq!(gaps(&[]), 0);
}

#[test]
fn donut_runs_clockwise_from_the_top() {
    let slices = donut::donut_slices(&[donut_row(25.0), donut_row(75.0)]);
    let gaps = donut::donut_gaps(&slices);
    let (top, right) = (gaps[0], gaps[1]);
    assert!((top.inner.0 - donut::CENTER).abs() < 1e-9);
    assert!(top.outer.1 < top.inner.1 && top.inner.1 < donut::CENTER);
    assert!((right.inner.1 - donut::CENTER).abs() < 1e-9);
    assert!(right.outer.0 > right.inner.0 && right.inner.0 > donut::CENTER);
}
