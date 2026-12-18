use super::all_tab::AllContent;
use super::fund_tab::FundContent;
use super::stock_tab::StockContent;
use crate::api::dto::AssetBalanceSummary;
use crate::features::asset_balance::csv::AssetBalanceRow;
use crate::features::asset_balance::fund::{AssetKind, AssetSearch, FundSortKey};
use crate::features::asset_balance::lookup::AssetBalanceLookupStore;
use crate::features::asset_balance::portfolio::{SortKey, SortOrder};
use crate::features::asset_balance::store::csv::ResolvedFundBalance;
use crate::features::dividend_per_share::DividendMaps;
use crate::session::Generation;
use crate::ui::asset_balance::AssetFilteredEmpty;
use crate::ui::labels;
use leptos::prelude::*;

/// 検索で全行が消えたときの文面。3タブで同じ文言を使う
const EMPTY_FILTERED_TITLE: &str = labels::NO_MATCH_TITLE;

/// 検索で全行が消えたときの表示。クリア操作は3タブで同じ
#[component]
pub(super) fn EmptyFilteredSearch(search: RwSignal<AssetSearch>) -> impl IntoView {
    view! {
        <AssetFilteredEmpty
            title=EMPTY_FILTERED_TITLE
            on_clear=move || {
                search.update(|search| *search = AssetSearch::default());
            }
        />
    }
}

#[allow(clippy::needless_pass_by_value)]
#[component]
pub(crate) fn AssetBalanceMainContent(
    stock_rows: Vec<AssetBalanceRow>,
    fallback_totals: Option<AssetBalanceSummary>,
    fund_resolved: ResolvedFundBalance,
    search: RwSignal<AssetSearch>,
    search_count: RwSignal<(usize, usize)>,
    sort_key: RwSignal<SortKey>,
    sort_order: RwSignal<SortOrder>,
    fund_sort_key: RwSignal<FundSortKey>,
    fund_sort_order: RwSignal<SortOrder>,
    kind: RwSignal<AssetKind>,
    dividends: RwSignal<DividendMaps>,
    lookup: RwSignal<AssetBalanceLookupStore>,
    generation: Generation,
) -> impl IntoView {
    view! {
        {move || match kind.get() {
            AssetKind::Stock => {
                view! {
                    <StockContent
                        rows=stock_rows.clone()
                        fallback_totals=fallback_totals.clone()
                        search=search
                        search_count=search_count
                        sort_key=sort_key
                        sort_order=sort_order
                        dividends=dividends
                        lookup=lookup
                        generation=generation
                    />
                }
                    .into_any()
            }
            AssetKind::Fund => {
                view! {
                    <FundContent
                        resolved=fund_resolved.clone()
                        search=search
                        search_count=search_count
                        sort_key=fund_sort_key
                        sort_order=fund_sort_order
                        dividends=dividends
                    />
                }
                    .into_any()
            }
            AssetKind::All => {
                view! {
                    <AllContent
                        stock_rows=stock_rows.clone()
                        stock_fallback=fallback_totals.clone()
                        fund_resolved=fund_resolved.clone()
                        search=search
                        search_count=search_count
                        sort_key=fund_sort_key
                        sort_order=fund_sort_order
                        dividends=dividends
                        lookup=lookup
                        generation=generation
                    />
                }
                    .into_any()
            }
        }}
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::asset_balance::fund::{self, FundBalanceRow};
    use crate::features::asset_balance::holdings::{self, HoldingView};
    use crate::features::asset_balance::view::{asset_columns, summary};
    use crate::features::dividend_per_share::DividendMaps;

    fn fund_row_for(name: &str) -> FundBalanceRow {
        let mut row = fund_row("100", "10", None);
        row.fund_name = name.to_string();
        row
    }

    fn fund_row(market: &str, profit: &str, day_change: Option<i64>) -> FundBalanceRow {
        serde_json::from_value(serde_json::json!({
            "id": format!("fund-{market}-{profit}"),
            "fund_name": format!("ファンド{market}"),
            "dividends_course": null,
            "account": "特定",
            "shares": 10000,
            "average_purchase_price": 10000,
            "total_purchase_amount": 1000,
            "base_price": 11000,
            "base_price_day_change": day_change,
            "base_price_month_change": null,
            "market_value": market.parse::<rust_decimal::Decimal>().unwrap(),
            "profit_loss": profit.parse::<rust_decimal::Decimal>().unwrap(),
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
    fn stock_band_matches_table_total_without_funds() {
        let owner = Owner::new();
        owner.with(|| {
            let mut first = crate::testing::asset_balance::balance_row(9904);
            first.shares = rust_decimal_macros::dec!(100);
            first.total_purchase_amount = rust_decimal_macros::dec!(10000);
            let mut second = crate::testing::asset_balance::balance_row(9914);
            second.shares = rust_decimal_macros::dec!(200);
            second.total_purchase_amount = rust_decimal_macros::dec!(40000);
            let rows = [first, second];
            let views: Vec<HoldingView> = rows.iter().map(holdings::holding_view).collect();
            let mut maps = DividendMaps::default();
            maps.per_share.insert("9904".to_string(), 50.0);
            maps.fund_distributions = rust_decimal::Decimal::from(7000);
            maps.responded = true;
            let table_total: f64 = views
                .iter()
                .filter_map(|view| {
                    holdings::holding_dividend(&view.code, view.shares, view.average_price, &maps)
                        .annual
                })
                .sum();
            let (_, tags) = summary::stock_summary_values(&views, None, &maps);
            let band_total = tags
                .iter()
                .find(|tag| tag.label == crate::ui::labels::ANNUAL_EXPECTED_DIVIDEND)
                .expect("年間予想配当の札があるはず");
            assert_eq!(
                band_total.value,
                crate::features::asset_balance::format::format_amount(table_total)
            );
            assert_eq!(table_total, 5000.0);
            let yield_tag = tags
                .iter()
                .find(|tag| tag.label == crate::ui::labels::ACQUISITION_YIELD)
                .expect("利回りの札があるはず");
            assert_eq!(
                yield_tag.value,
                crate::ui::format::format_percentage_value(5000.0 / 50000.0 * 100.0)
            );
        });
    }

    #[test]
    fn stock_band_shows_no_dividend_only_as_no_dividend() {
        let owner = Owner::new();
        owner.with(|| {
            let first = crate::testing::asset_balance::balance_row(9904);
            let second = crate::testing::asset_balance::balance_row(9914);
            let rows = [first, second];
            let views: Vec<HoldingView> = rows.iter().map(holdings::holding_view).collect();
            let mut maps = DividendMaps {
                responded: true,
                ..DividendMaps::default()
            };
            maps.status.insert("9904".to_string(), "zero".to_string());
            maps.status.insert("9914".to_string(), "zero".to_string());
            let (_, tags) = summary::stock_summary_values(&views, None, &maps);
            for tag in &tags {
                assert_eq!(tag.value, crate::ui::labels::NO_DIVIDEND);
            }
            assert!(summary::is_stock_views_no_dividend_only(&views, &maps));
        });
    }

    #[test]
    fn stock_band_keeps_missing_when_dividend_unavailable() {
        let owner = Owner::new();
        owner.with(|| {
            let first = crate::testing::asset_balance::balance_row(9904);
            let rows = [first];
            let views: Vec<HoldingView> = rows.iter().map(holdings::holding_view).collect();
            let maps = DividendMaps {
                responded: true,
                ..DividendMaps::default()
            };
            let (_, tags) = summary::stock_summary_values(&views, None, &maps);
            assert!(
                tags.iter()
                    .any(|tag| tag.value == crate::ui::labels::MISSING)
            );
            assert!(!summary::is_stock_views_no_dividend_only(&views, &maps));
        });
    }

    #[test]
    fn all_band_shows_no_dividend_only_for_stock_only_rows() {
        let no_dividend =
            summary::all_summary_tags(None, rust_decimal::Decimal::ZERO, 50000.0, true);
        assert!(
            no_dividend
                .iter()
                .filter(
                    |tag| tag.label == crate::ui::labels::ANNUAL_EXPECTED_DIVIDEND
                        || tag.label == crate::ui::labels::ACQUISITION_YIELD
                )
                .all(|tag| tag.value == crate::ui::labels::NO_DIVIDEND)
        );
        let missing = summary::all_summary_tags(None, rust_decimal::Decimal::ZERO, 50000.0, false);
        assert!(
            missing
                .iter()
                .any(|tag| tag.value == crate::ui::labels::MISSING)
        );
    }

    #[test]
    fn fund_and_all_bands_use_matching_ranges() {
        let fund_total = rust_decimal::Decimal::from(7000);
        let fund_purchase = 20000.0;
        let fund_tags = summary::fund_summary_tags(fund_total, fund_purchase);
        let fund_annual = fund_tags
            .iter()
            .find(|tag| tag.label == crate::ui::labels::ANNUAL_EXPECTED_DIVIDEND)
            .expect("投信の年間予想があるはず");
        assert_eq!(
            fund_annual.value,
            crate::features::asset_balance::format::format_amount(7000.0)
        );
        let fund_yield = fund_tags
            .iter()
            .find(|tag| tag.label == crate::ui::labels::ACQUISITION_YIELD)
            .expect("投信の利回りがあるはず");
        assert_eq!(
            fund_yield.value,
            crate::ui::format::format_percentage_value(7000.0 / fund_purchase * 100.0)
        );
        let all_tags = summary::all_summary_tags(Some(5000.0), fund_total, 70000.0, false);
        let all_annual = all_tags
            .iter()
            .find(|tag| tag.label == crate::ui::labels::ANNUAL_EXPECTED_DIVIDEND)
            .expect("すべての年間予想があるはず");
        assert_eq!(
            all_annual.value,
            crate::features::asset_balance::format::format_amount(12000.0)
        );
        let all_yield = all_tags
            .iter()
            .find(|tag| tag.label == crate::ui::labels::ACQUISITION_YIELD)
            .expect("すべての利回りがあるはず");
        assert_eq!(
            all_yield.value,
            crate::ui::format::format_percentage_value(12000.0 / 70000.0 * 100.0)
        );
        let empty_fund = summary::fund_summary_tags(rust_decimal::Decimal::ZERO, fund_purchase);
        assert!(
            empty_fund
                .iter()
                .any(|tag| tag.value == crate::ui::labels::MISSING)
        );
        let empty_all =
            summary::all_summary_tags(None, rust_decimal::Decimal::ZERO, fund_purchase, false);
        assert!(
            empty_all
                .iter()
                .any(|tag| tag.value == crate::ui::labels::MISSING)
        );
    }

    #[test]
    fn fund_row_annuals_sum_to_band_total() {
        let maps = DividendMaps {
            fund_distributions: rust_decimal::Decimal::from(7000),
            fund_by_name: std::collections::HashMap::from([
                (
                    "架空ファンドA".to_string(),
                    rust_decimal::Decimal::from(5000),
                ),
                (
                    "架空ファンドB".to_string(),
                    rust_decimal::Decimal::from(2000),
                ),
            ]),
            responded: true,
            ..DividendMaps::default()
        };
        let rows = ["架空ファンドA", "架空ファンドB", "架空ファンドC"]
            .iter()
            .map(|name| fund::fund_view(&fund_row_for(name)))
            .collect::<Vec<_>>();
        let table_total: f64 = rows
            .iter()
            .filter_map(|view| {
                crate::features::dividend_per_share::fund_distribution_for(&view.name, &maps)
            })
            .sum();
        assert_eq!(table_total, 7000.0);
        let purchase: f64 = rows.iter().map(|view| view.purchase).sum();
        let tags = summary::fund_summary_tags(maps.fund_distributions, purchase);
        let band = tags
            .iter()
            .find(|tag| tag.label == crate::ui::labels::ANNUAL_EXPECTED_DIVIDEND)
            .expect("投信の年間予想があるはず");
        assert_eq!(
            band.value,
            crate::features::asset_balance::format::format_amount(table_total)
        );
        let all_tags =
            summary::all_summary_tags(Some(5000.0), maps.fund_distributions, purchase, false);
        let all_band = all_tags
            .iter()
            .find(|tag| tag.label == crate::ui::labels::ANNUAL_EXPECTED_DIVIDEND)
            .expect("すべての年間予想があるはず");
        assert_eq!(
            all_band.value,
            crate::features::asset_balance::format::format_amount(12000.0)
        );
    }

    #[test]
    fn filtered_stock_summary_matches_filtered_rows() {
        let owner = Owner::new();
        owner.with(|| {
            let mut first = crate::testing::asset_balance::balance_row(9904);
            first.shares = rust_decimal_macros::dec!(100);
            first.total_purchase_amount = rust_decimal_macros::dec!(10000);
            first.current_price = rust_decimal_macros::dec!(100);
            let mut second = crate::testing::asset_balance::balance_row(9914);
            second.shares = rust_decimal_macros::dec!(200);
            second.total_purchase_amount = rust_decimal_macros::dec!(40000);
            second.current_price = rust_decimal_macros::dec!(200);
            let rows = [first, second];
            let views: Vec<HoldingView> = rows.iter().map(holdings::holding_view).collect();
            let maps = DividendMaps::default();
            let (full_values, _) = summary::stock_summary_values(&views, None, &maps);
            let (filtered_values, _) = summary::stock_summary_values(&views[..1], None, &maps);
            assert_ne!(full_values.market, filtered_values.market);
            assert_eq!(filtered_values.market, Some(100.0 * 100.0));
            let purchase: f64 = views[..1].iter().map(|view| view.purchase).sum();
            assert_eq!(purchase, 10000.0);
        });
    }

    #[test]
    fn filtered_fund_summary_ignores_fallback() {
        let rows = [fund_row("100", "10", None), fund_row("300", "-5", None)];
        let views: Vec<_> = rows.iter().map(fund::fund_view).collect();
        let fallback = crate::api::dto::FundBalanceSummary {
            total_market_value: rust_decimal::Decimal::from(9999),
            total_purchase_amount: rust_decimal::Decimal::from(9999),
            total_daily_change: rust_decimal::Decimal::ZERO,
            latest_nav_count: 0,
            ..Default::default()
        };
        let (full_market, _, _, _) =
            crate::features::asset_balance::model::fund_summary(&views, Some(&fallback));
        assert_eq!(full_market, 9999.0);
        let (filtered_market, filtered_purchase, _, _) =
            crate::features::asset_balance::model::fund_summary(&views[..1], None);
        assert_eq!(filtered_market, 100.0);
        assert_eq!(filtered_purchase, 1000.0);
    }

    #[test]
    fn filtered_fund_distributions_sums_only_filtered_views() {
        let maps = DividendMaps {
            fund_by_name: std::collections::HashMap::from([
                (
                    "架空ファンドA".to_string(),
                    rust_decimal::Decimal::from(5000),
                ),
                (
                    "架空ファンドB".to_string(),
                    rust_decimal::Decimal::from(2000),
                ),
            ]),
            ..DividendMaps::default()
        };
        let views = ["架空ファンドA", "架空ファンドB"]
            .iter()
            .map(|name| fund::fund_view(&fund_row_for(name)))
            .collect::<Vec<_>>();
        let full = summary::filtered_fund_distributions(&views, &maps);
        assert_eq!(full, rust_decimal::Decimal::from(7000));
        let filtered = summary::filtered_fund_distributions(&views[..1], &maps);
        assert_eq!(filtered, rust_decimal::Decimal::from(5000));
        let empty = summary::filtered_fund_distributions(&[], &maps);
        assert_eq!(empty, rust_decimal::Decimal::ZERO);
    }

    #[test]
    fn filtered_fund_distributions_counts_same_name_once() {
        let maps = DividendMaps {
            fund_by_name: std::collections::HashMap::from([(
                "架空ファンドA".to_string(),
                rust_decimal::Decimal::from(5000),
            )]),
            ..DividendMaps::default()
        };
        let views = ["架空ファンドA", "架空ファンドA"]
            .iter()
            .map(|name| fund::fund_view(&fund_row_for(name)))
            .collect::<Vec<_>>();
        assert_eq!(
            summary::filtered_fund_distributions(&views, &maps),
            rust_decimal::Decimal::from(5000)
        );
        assert_eq!(
            summary::filtered_unified_fund_distributions(
                ["架空ファンドA".to_string(), "架空ファンドA".to_string()],
                &maps
            ),
            rust_decimal::Decimal::from(5000)
        );
    }

    #[test]
    fn summarize_unified_rows_matches_visible_totals() {
        let rows = [
            asset_columns::UnifiedRow {
                name: "stock-a".to_string(),
                kind: labels::DOMESTIC_STOCK,
                sub: String::new(),
                code: None,
                account: None,
                course: None,
                quantity: String::new(),
                day_change: None,
                day_change_total: Some(100.0),
                price_as_of: None,
                date_outlier: false,
                nav_pending: false,
                day_change_title: None,
                market: Some(1000.0),
                profit: Some(100.0),
                rate: None,
                href: None,
                dividend: None,
                fund_annual: None,
                current_price: None,
                average_price: None,
                purchase: Some(900.0),
            },
            asset_columns::UnifiedRow {
                name: "fund-a".to_string(),
                kind: labels::MUTUAL_FUND,
                sub: String::new(),
                code: None,
                account: None,
                course: None,
                quantity: String::new(),
                day_change: None,
                day_change_total: Some(50.0),
                price_as_of: None,
                date_outlier: false,
                nav_pending: false,
                day_change_title: None,
                market: Some(2000.0),
                profit: Some(200.0),
                rate: None,
                href: None,
                dividend: None,
                fund_annual: Some(300.0),
                current_price: None,
                average_price: None,
                purchase: Some(1800.0),
            },
        ];
        let summarized = summary::summarize_unified_rows(&rows);
        assert_eq!(summarized.market, Some(3000.0));
        assert_eq!(summarized.profit, Some(300.0));
        assert_eq!(summarized.purchase, Some(2700.0));
        assert_eq!(summarized.daily_change, Some(150.0));
        assert!(!summarized.pending);
        let empty = summary::summarize_unified_rows(&[]);
        assert_eq!(empty.market, None);
        assert_eq!(empty.purchase, Some(0.0));
    }
}
