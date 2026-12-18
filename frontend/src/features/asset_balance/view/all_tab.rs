use super::all_list::{AssetMergedList, AssetMergedTable};
use super::asset_columns::{self, UnifiedRow};
use super::main_content::EmptyFilteredSearch;
use super::search_bar::{AssetMobileSearchEntry, AssetSearchBar, ConditionKind};
use super::summary::{self, AssetSummaryBand};
use crate::api::dto::AssetBalanceSummary;
use crate::features::asset_balance;
use crate::features::asset_balance::csv::AssetBalanceRow;
use crate::features::asset_balance::format;
use crate::features::asset_balance::fund;
use crate::features::asset_balance::fund::{AssetSearch, FundSortKey};
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::lookup::AssetBalanceLookupStore;
use crate::features::asset_balance::model::ValuationInput;
use crate::features::asset_balance::portfolio::SortOrder;
use crate::features::asset_balance::search;
use crate::features::asset_balance::store;
use crate::features::asset_balance::store::csv::ResolvedFundBalance;
use crate::features::dividend_per_share::DividendMaps;
use crate::session::Generation;
use crate::ui::asset_balance::AssetEmptyPanel;
use crate::ui::labels;
use crate::ui::page_skeleton::{SkeletonSearch, SkeletonSummary};
use leptos::prelude::*;

#[allow(clippy::needless_pass_by_value)]
#[component]
pub(super) fn AllContent(
    stock_rows: Vec<AssetBalanceRow>,
    stock_fallback: Option<AssetBalanceSummary>,
    fund_resolved: ResolvedFundBalance,
    search: RwSignal<AssetSearch>,
    search_count: RwSignal<(usize, usize)>,
    sort_key: RwSignal<FundSortKey>,
    sort_order: RwSignal<SortOrder>,
    dividends: RwSignal<DividendMaps>,
    lookup: RwSignal<AssetBalanceLookupStore>,
    generation: Generation,
) -> impl IntoView {
    let stock_total = stock_rows.len();
    let fund_total = fund_resolved.rows.len();
    let total_count = stock_total + fund_total;
    let stock_rows_for_search = stock_rows.clone();
    let fund_rows_for_search = fund_resolved.rows.clone();
    // 株の見出しと同じ代表を行の日付出し分けに使う(絞り込み前の全行)。
    // 投信の行は日付を出さない(基準日は title にだけ入れる)
    let stock_date_rep = {
        let dates = summary::stock_price_dates(&stock_rows_for_search);
        format::price_date_representative(dates.into_iter()).map(str::to_string)
    };
    let stock_rows_for_options = stock_rows_for_search.clone();
    let fund_rows_for_options = fund_rows_for_search.clone();
    let stock_rows_for_filter = stock_rows_for_search.clone();
    let fund_rows_for_filter = fund_rows_for_search.clone();
    let build_rows = move |search: &AssetSearch| -> Vec<UnifiedRow> {
        // 口座は表示名で絞る(表記違いを同じ選択肢にまとめる)。コースは語彙が違うため落とす
        let scoped = fund::text_only_search(search);
        let views =
            store::filtered_portfolio_views(&stock_rows_for_filter, &scoped, lookup, generation);
        let dividend_maps = dividends.get();
        let mut rows: Vec<UnifiedRow> = views
            .iter()
            .map(|view| asset_columns::unified_from_stock(view, &dividend_maps))
            .collect();
        asset_columns::mark_stock_date_outliers(&mut rows, stock_date_rep.as_deref());
        let fund_rows: Vec<UnifiedRow> = fund::filter_fund_rows(&fund_rows_for_filter, &scoped)
            .into_iter()
            .map(fund::fund_view)
            .map(|view| {
                let maps = dividends.get();
                asset_columns::unified_from_fund(&view, &maps)
            })
            .collect();
        rows.extend(fund_rows);
        if search.accounts.is_empty() {
            return rows;
        }
        rows.into_iter()
            .filter(|row| {
                asset_balance::search::all_account_matches(row.account.as_deref(), &search.accounts)
            })
            .collect()
    };
    let initial = build_rows(&search.get_untracked());
    search_count.set((initial.len(), total_count));
    let filtered = RwSignal::new(initial);
    Effect::new(move |_| {
        let next = build_rows(&search.get());
        search_count.set((next.len(), total_count));
        filtered.set(next);
    });
    let stock_all_views = store::all_portfolio_views(&stock_rows, lookup, generation);
    let stock_inputs: Vec<ValuationInput> =
        stock_all_views.iter().map(ValuationInput::from).collect();
    let stock_valuation = crate::features::asset_balance::model::portfolio_valuation(&stock_inputs);
    let stock_rows_purchase: f64 = stock_inputs.iter().map(|i| i.total_purchase_amount).sum();
    let stock_market_full = stock_fallback.as_ref().map_or_else(
        || stock_valuation.market_value.unwrap_or(0.0),
        |summary| crate::features::asset_balance::dec_to_f64(&summary.total_market_value),
    );
    let stock_purchase_full = stock_fallback
        .as_ref()
        .map_or(stock_rows_purchase, |summary| {
            crate::features::asset_balance::dec_to_f64(&summary.total_purchase_amount)
        });
    let stock_daily_full = stock_fallback
        .as_ref()
        .map(|summary| crate::features::asset_balance::dec_to_f64(&summary.total_daily_change))
        .or_else(|| holdings::stock_daily_change_total(&stock_all_views));
    let fund_rows = fund_resolved.rows.clone();
    let fund_views: Vec<_> = fund_rows.iter().map(fund::fund_view).collect();
    let (fund_market_full, fund_purchase_full, fund_profit_full, fund_daily_full) =
        asset_balance::model::fund_summary(&fund_views, fund_resolved.fallback_totals.as_ref());
    let stock_profit_full = stock_market_full - stock_purchase_full;
    let market_full = stock_market_full + fund_market_full;
    let purchase_full = stock_purchase_full + fund_purchase_full;
    let profit_full = stock_profit_full + fund_profit_full;
    let daily_full = asset_balance::model::combined_daily(stock_daily_full, fund_daily_full);
    let profit_rate_full = asset_balance::model::profit_rate(profit_full, purchase_full);
    let pending_full = asset_balance::valuation_has_pending(
        summary::stock_pending_from_parts(&stock_rows, stock_fallback.as_ref()),
        summary::fund_has_pending(&fund_resolved),
    );
    let kpi_holdings_full: Vec<crate::features::asset_balance::model::KpiHolding> = stock_all_views
        .iter()
        .map(|view| crate::features::asset_balance::model::KpiHolding {
            security_code: view.code.clone(),
            shares: view.shares,
            total_purchase_amount: view.purchase,
        })
        .collect();
    let empty = total_count == 0;
    let account_options = Memo::new(move |_| {
        let mut accounts = search::stock_accounts(&stock_rows_for_options);
        accounts.extend(fund::fund_accounts(&fund_rows_for_options));
        asset_balance::search::all_account_options(accounts.iter().map(String::as_str))
    });
    let course_options = Memo::new(|_| Vec::<String>::new());
    let summary = Memo::new(move |_| {
        let filtering = !search.with(AssetSearch::is_empty);
        if !filtering {
            return (
                Some(market_full),
                Some(profit_full),
                profit_rate_full,
                daily_full,
                Some(purchase_full),
                pending_full,
            );
        }
        let summarized = summary::summarize_unified_rows(&filtered.get());
        (
            summarized.market,
            summarized.profit,
            summarized.profit_rate,
            summarized.daily_change,
            summarized.purchase,
            summarized.pending,
        )
    });
    let tags = Memo::new(move |_| {
        let filtering = !search.with(AssetSearch::is_empty);
        if !filtering {
            let stock_kpi = crate::features::asset_balance::model::calculate_portfolio_kpi(
                &kpi_holdings_full,
                &dividends.get().per_share,
            );
            let maps = dividends.get();
            let no_dividend = stock_kpi.total_annual_dividends.is_none()
                && maps.fund_distributions == rust_decimal::Decimal::ZERO
                && fund_views.is_empty()
                && summary::is_stock_views_no_dividend_only(&stock_all_views, &maps);
            return summary::all_summary_tags(
                stock_kpi.total_annual_dividends,
                dividends.get().fund_distributions,
                purchase_full,
                no_dividend,
            );
        }
        let rows = filtered.get();
        let mut stock_annual = 0.0;
        let mut purchase_sum = 0.0;
        let mut fund_names = Vec::new();
        for row in &rows {
            if let Some(purchase) = row.purchase {
                purchase_sum += purchase;
            }
            if let Some(annual) = row.dividend.as_ref().and_then(|dividend| dividend.annual) {
                stock_annual += annual;
            }
            if row.fund_annual.is_some() {
                fund_names.push(row.name.clone());
            }
        }
        let maps = dividends.get();
        let fund_annual = summary::filtered_unified_fund_distributions(fund_names, &maps);
        let stock_total = (stock_annual != 0.0).then_some(stock_annual);
        let no_dividend = stock_total.is_none()
            && fund_annual == rust_decimal::Decimal::ZERO
            && summary::is_unified_rows_no_dividend_only(&rows, &maps);
        summary::all_summary_tags(stock_total, fund_annual, purchase_sum, no_dividend)
    });
    view! {
        {empty.then(|| view! { <AssetEmptyPanel /> }.into_any())}
        <section id="assetbalance-all-list">
            {move || {
                (!empty).then(|| {
                    let current_tags = tags.get();
                    let (market, profit, profit_rate, daily, purchase, pending) = summary.get();
                    view! {
                        <SkeletonSummary>
                            <AssetSummaryBand
                                market=market
                                profit=profit
                                profit_rate=profit_rate
                                daily_change=daily
                                tags=current_tags
                                purchase=purchase
                                show_pending=pending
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
                    conditions=&[ConditionKind::Account]
                    account_options=account_options
                    course_options=course_options
                />
                <AssetMobileSearchEntry
                    search=search
                    search_count=search_count
                    placeholder=labels::search_placeholder(labels::ASSET_SEARCH_TARGET)
                    conditions=&[ConditionKind::Account]
                    account_options=account_options
                    course_options=course_options
                    sort_options=&FundSortKey::MERGED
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
                        let rows = filtered.get();
                        view! {
                            <AssetMergedTable
                                rows=rows
                                sort_key=sort_key
                                sort_order=sort_order
                            />
                        }
                    }}
                </div>
                <div class="lg:hidden print:hidden">
                    {move || {
                        let rows = filtered.get();
                        let order = asset_columns::sort_unified(&rows, sort_key.get(), sort_order.get());
                        let sorted = asset_balance::model::apply_order(&rows, order);
                        view! { <AssetMergedList rows=sorted /> }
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
