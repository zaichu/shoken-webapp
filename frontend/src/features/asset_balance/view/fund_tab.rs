use super::fund_table::{FundHoldingsList, FundHoldingsTable};
use super::main_content::EmptyFilteredSearch;
use super::search_bar::{AssetMobileSearchEntry, AssetSearchBar, ConditionKind};
use super::summary::{self, AssetSummaryBand};
use crate::features::asset_balance;
use crate::features::asset_balance::fund;
use crate::features::asset_balance::fund::{AssetSearch, FundBalanceRow, FundSortKey, FundView};
use crate::features::asset_balance::portfolio::SortOrder;
use crate::features::asset_balance::store::csv::ResolvedFundBalance;
use crate::features::dividend_per_share::DividendMaps;
use crate::ui::asset_balance::AssetEmptyPanel;
use crate::ui::labels;
use crate::ui::page_skeleton::{SkeletonSearch, SkeletonSummary};
use leptos::prelude::*;

fn sorted_fund_views(views: &[FundView], key: FundSortKey, order: SortOrder) -> Vec<FundView> {
    asset_balance::model::apply_order(views, fund::sort_fund_views(views, key, order))
}

#[allow(clippy::needless_pass_by_value)]
#[component]
pub(super) fn FundContent(
    resolved: ResolvedFundBalance,
    search: RwSignal<AssetSearch>,
    search_count: RwSignal<(usize, usize)>,
    sort_key: RwSignal<FundSortKey>,
    sort_order: RwSignal<SortOrder>,
    dividends: RwSignal<DividendMaps>,
) -> impl IntoView {
    let total_count = resolved.rows.len();
    let account_rows = resolved.rows.clone();
    let account_options = Memo::new(move |_| fund::fund_accounts(&account_rows));
    let course_rows = resolved.rows.clone();
    let course_options = Memo::new(move |_| fund::fund_courses(&course_rows));
    let rows_for_filter = resolved.rows.clone();
    let initial = filtered_fund_views(&rows_for_filter, &search.get_untracked());
    search_count.set((initial.len(), total_count));
    let filtered = RwSignal::new(initial);
    Effect::new(move |_| {
        let next = filtered_fund_views(&rows_for_filter, &search.get());
        search_count.set((next.len(), total_count));
        filtered.set(next);
    });
    let all_views: Vec<_> = resolved.rows.iter().map(fund::fund_view).collect();
    let fallback = resolved.fallback_totals.clone();
    let summary = Memo::new(move |_| {
        let filtering = !search.with(AssetSearch::is_empty);
        if filtering {
            let views = filtered.get();
            let (market, purchase, profit, daily) =
                asset_balance::model::fund_summary(&views, None);
            (
                market,
                purchase,
                profit,
                daily,
                asset_balance::model::profit_rate(profit, purchase),
            )
        } else {
            let (market, purchase, profit, daily) =
                asset_balance::model::fund_summary(&all_views, fallback.as_ref());
            (
                market,
                purchase,
                profit,
                daily,
                asset_balance::model::profit_rate(profit, purchase),
            )
        }
    });
    let empty = total_count == 0;
    let pending = Memo::new(move |_| {
        let filtering = !search.with(AssetSearch::is_empty);
        if filtering {
            asset_balance::valuation_has_pending(
                false,
                filtered.with(|views| views.iter().any(FundView::nav_pending)),
            )
        } else {
            asset_balance::valuation_has_pending(false, summary::fund_has_pending(&resolved))
        }
    });
    let tags = Memo::new(move |_| {
        let filtering = !search.with(AssetSearch::is_empty);
        if filtering {
            let views = filtered.get();
            let maps = dividends.get();
            let purchase: f64 = views.iter().map(|view| view.purchase).sum();
            let distributions = summary::filtered_fund_distributions(
                views.iter().map(|view| view.name.clone()),
                &maps,
            );
            summary::fund_summary_tags(distributions, purchase)
        } else {
            let (_, purchase, _, _, _) = summary.get();
            summary::fund_summary_tags(dividends.get().fund_distributions, purchase)
        }
    });
    view! {
        {empty.then(|| view! { <AssetEmptyPanel /> }.into_any())}
        <section id="assetbalance-fund-list">
            {move || {
                (!empty).then(|| {
                    let current_tags = tags.get();
                    let (market, purchase, profit, daily, profit_rate) = summary.get();
                    view! {
                        <SkeletonSummary>
                            <AssetSummaryBand
                                market=Some(market)
                                profit=Some(profit)
                                profit_rate=profit_rate
                                daily_change=daily
                                tags=current_tags
                                purchase=Some(purchase)
                                show_pending=pending.get()
                            />
                        </SkeletonSummary>
                    }
                })
            }}
            {(!empty).then(|| view! {
                <>
            <SkeletonSearch>
                <AssetSearchBar
                    search=search
                    search_count=search_count
                    placeholder=labels::search_placeholder(labels::ASSET_SEARCH_TARGET)
                    conditions=&[ConditionKind::Account, ConditionKind::Course]
                    account_options=account_options
                    course_options=course_options
                />
                <AssetMobileSearchEntry
                    search=search
                    search_count=search_count
                    placeholder=labels::search_placeholder(labels::ASSET_SEARCH_TARGET)
                    conditions=&[ConditionKind::Account, ConditionKind::Course]
                    account_options=account_options
                    course_options=course_options
                    sort_options=&FundSortKey::ALL
                    key_label=|key: FundSortKey| key.label()
                    key_value=|key: FundSortKey| key.value()
                    key_from_value=|value: &str| FundSortKey::from_value(value)
                    sort_key=sort_key
                    sort_order=sort_order
                    composition=true
                />
            </SkeletonSearch>
            <div class="asset-list-surface">
                <div class="hidden lg:block print:block">
                    {move || {
                        let views = filtered.get();
                        let sorted = sorted_fund_views(&views, sort_key.get(), sort_order.get());
                        view! {
                            <FundHoldingsTable
                                views=sorted
                                dividends=dividends
                                sort_key=sort_key
                                sort_order=sort_order
                            />
                        }
                    }}
                </div>
                <div class="lg:hidden print:hidden">
                    {move || {
                        let views = filtered.get();
                        let sorted = sorted_fund_views(&views, sort_key.get(), sort_order.get());
                        view! { <FundHoldingsList views=sorted dividends=dividends /> }
                    }}
                </div>
            </div>
            {move || {
                (filtered.with(std::vec::Vec::is_empty) && total_count > 0).then(|| {
                    view! { <EmptyFilteredSearch search=search /> }
                })
            }}
                </>
            })}
        </section>
    }
    .into_any()
}

fn filtered_fund_views(rows: &[FundBalanceRow], search: &AssetSearch) -> Vec<FundView> {
    fund::filter_fund_rows(rows, search)
        .into_iter()
        .map(fund::fund_view)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::asset_balance::portfolio::SortOrder;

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
    fn sorted_fund_views_keeps_table_and_list_order_same() {
        let rows = [fund_row("100", "10", None), fund_row("300", "-5", None)];
        let views: Vec<_> = rows.iter().map(fund::fund_view).collect();
        let sorted = sorted_fund_views(&views, FundSortKey::MarketValue, SortOrder::Desc);
        assert_eq!(sorted[0].market_value, 300.0);
        assert_eq!(sorted[1].market_value, 100.0);
        let ascending = sorted_fund_views(&views, FundSortKey::MarketValue, SortOrder::Asc);
        assert_eq!(ascending[0].market_value, 100.0);
    }
}
