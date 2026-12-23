use super::fund_table::{FundHoldingsList, FundHoldingsTable};
use super::search_bar::{AssetSearchControls, ConditionKind};
use super::summary;
use super::tab_frame::AssetTabFrame;
use crate::features::asset_balance;
use crate::features::asset_balance::fund;
use crate::features::asset_balance::fund::{AssetSearch, FundBalanceRow, FundSortKey, FundView};
use crate::features::asset_balance::portfolio::SortOrder;
use crate::features::asset_balance::store::ResolvedFundBalance;
use crate::features::dividend_per_share::DividendMaps;
use leptos::prelude::*;

fn sorted_fund_views(views: &[FundView], key: FundSortKey, order: SortOrder) -> Vec<FundView> {
    asset_balance::model::apply_order(views, fund::sort_fund_views(views, key, order))
}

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
    let filtered = Memo::new(move |_| filtered_fund_views(&rows_for_filter, &search.get()));
    search_count.set((filtered.with_untracked(std::vec::Vec::len), total_count));
    Effect::new(move |_| {
        search_count.set((filtered.with(std::vec::Vec::len), total_count));
    });
    let all_rows = resolved.rows.clone();
    let fallback = resolved.fallback_totals.clone();
    let summary = Memo::new(move |_| {
        let search = search.get();
        let fallback = fallback.as_ref().filter(|_| search.is_empty());
        asset_balance::model::fund_summary(&fund::filter_fund_rows(&all_rows, &search), fallback)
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
        let purchase = summary.get().purchase;
        if filtering {
            let views = filtered.get();
            let maps = dividends.get();
            let distributions = summary::filtered_fund_distributions(
                views
                    .iter()
                    .map(|view| (view.name.as_str(), view.account.as_str())),
                &maps,
            );
            summary::fund_summary_tags(distributions, purchase)
        } else {
            summary::fund_summary_tags(dividends.get().fund_distributions.total, purchase)
        }
    });
    view! {
        <AssetTabFrame
            section_id="assetbalance-fund-list"
            empty=empty
            summary=summary
            tags=tags
            pending=pending
            table=move || {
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
            }
            list=move || {
                let views = filtered.get();
                let sorted = sorted_fund_views(&views, sort_key.get(), sort_order.get());
                view! { <FundHoldingsList views=sorted dividends=dividends /> }
            }
            search=search
            no_match=Signal::derive(move || filtered.with(std::vec::Vec::is_empty))
        >
            <AssetSearchControls
                search=search
                search_count=search_count
                conditions=&[ConditionKind::Account, ConditionKind::Course]
                account_options=account_options
                course_options=course_options
                sort_options=&FundSortKey::ALL
                key_label=FundSortKey::label
                key_value=FundSortKey::value
                key_from_value=FundSortKey::from_value
                sort_key=sort_key
                sort_order=sort_order
            />
        </AssetTabFrame>
    }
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
    use crate::testing::asset_balance;
    use rust_decimal_macros::dec;

    #[test]
    fn sorted_fund_views_keeps_table_and_list_order_same() {
        let rows = [
            asset_balance::fund_row("100", "10", None),
            asset_balance::fund_row("300", "-5", None),
        ];
        let views: Vec<_> = rows.iter().map(fund::fund_view).collect();
        let sorted = sorted_fund_views(&views, FundSortKey::MarketValue, SortOrder::Desc);
        assert_eq!(sorted[0].market_value, dec!(300));
        assert_eq!(sorted[1].market_value, dec!(100));
        let ascending = sorted_fund_views(&views, FundSortKey::MarketValue, SortOrder::Asc);
        assert_eq!(ascending[0].market_value, dec!(100));
    }
}
