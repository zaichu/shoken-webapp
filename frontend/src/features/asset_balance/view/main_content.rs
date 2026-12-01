use super::all_list::{AssetMergedList, AssetMergedTable};
use super::asset_columns::{self, UnifiedRow};
use super::asset_table::AssetHoldingsTable;
use super::fund_table::{FundHoldingsList, FundHoldingsTable};
use super::holdings_list::HoldingsList;
use super::search_bar::{AssetMobileSearchEntry, AssetSearchBar, ConditionKind};
use super::summary::{self, AssetSummaryBand};
use crate::api::dto::{AssetBalanceSummary, FundBalanceSummary};
use crate::features::asset_balance;
use crate::features::asset_balance::csv::AssetBalanceRow;
use crate::features::asset_balance::format;
use crate::features::asset_balance::fund;
use crate::features::asset_balance::fund::{
    AssetKind, AssetSearch, FundBalanceRow, FundSortKey, FundView,
};
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::holdings::HoldingView;
use crate::features::asset_balance::lookup::AssetBalanceLookupStore;
use crate::features::asset_balance::model::ValuationInput;
use crate::features::asset_balance::portfolio;
use crate::features::asset_balance::portfolio::{SortInput, SortKey, SortOrder};
use crate::features::asset_balance::search;
use crate::features::asset_balance::store;
use crate::features::asset_balance::store::csv::ResolvedFundBalance;
use crate::features::dividend_per_share::DividendMaps;
use crate::session::Generation;
use crate::ui::asset_balance::{AssetEmptyPanel, AssetFilteredEmpty};
use crate::ui::badge;
use crate::ui::labels;
use crate::ui::page_skeleton::{SkeletonSearch, SkeletonSummary};
use leptos::prelude::*;

fn sorted_views(
    views: &[HoldingView],
    dividends: &DividendMaps,
    key: SortKey,
    order: SortOrder,
) -> Vec<usize> {
    let dividends_vec: Vec<_> = views
        .iter()
        .map(|view| {
            holdings::holding_dividend(&view.code, view.shares, view.average_price, dividends)
        })
        .collect();
    let inputs: Vec<_> = views
        .iter()
        .zip(dividends_vec.iter())
        .map(|(view, dividend)| SortInput {
            code: view.code.as_str(),
            valuation: view.into(),
            dividend,
        })
        .collect();
    portfolio::sort_holdings(inputs, key, order)
}

/// 並べ替え結果の添字を行データに適用する。PC/モバイルの両表示で同じ順序を使う
fn apply_order<T: Clone>(views: &[T], order: Vec<usize>) -> Vec<T> {
    order
        .into_iter()
        .map(|index| views[index].clone())
        .collect()
}

/// 株式行を並べ替えた結果。PC表とモバイル一覧で共有する
fn sorted_stock_views(
    views: &[HoldingView],
    dividends: &DividendMaps,
    key: SortKey,
    order: SortOrder,
) -> Vec<HoldingView> {
    apply_order(views, sorted_views(views, dividends, key, order))
}

/// 投信行を並べ替えた結果。PC表とモバイル一覧で共有する
fn sorted_fund_views(views: &[FundView], key: FundSortKey, order: SortOrder) -> Vec<FundView> {
    apply_order(views, fund::sort_fund_views(views, key, order))
}

/// 損益率。取得総額が0のときは出さない
fn profit_rate(profit: f64, purchase: f64) -> Option<f64> {
    (purchase != 0.0).then_some(profit / purchase * 100.0)
}

/// 株と投信の前日比を合算する。片方だけあるときはある方を使う
fn combined_daily(stock: Option<f64>, fund: Option<f64>) -> Option<f64> {
    match (stock, fund) {
        (Some(stock), Some(fund)) => Some(stock + fund),
        (stock, fund) => stock.or(fund),
    }
}

/// 投信の集計値。API集計があるときはそれを使い、無ければ行から求める
fn fund_summary(
    views: &[FundView],
    fallback: Option<&FundBalanceSummary>,
) -> (f64, f64, f64, Option<f64>) {
    let totals = fund::fund_totals(views);
    fallback.map_or_else(
        || {
            (
                totals.market,
                totals.purchase,
                totals.profit,
                totals.has_daily_change.then_some(totals.daily_change),
            )
        },
        |summary| {
            (
                crate::features::asset_balance::dec_to_f64(&summary.total_market_value),
                crate::features::asset_balance::dec_to_f64(&summary.total_purchase_amount),
                crate::features::asset_balance::dec_to_f64(&summary.total_market_value)
                    - crate::features::asset_balance::dec_to_f64(&summary.total_purchase_amount),
                (summary.latest_nav_count > 0).then(|| {
                    crate::features::asset_balance::dec_to_f64(&summary.total_daily_change)
                }),
            )
        },
    )
}

/// 検索で全行が消えたときの文面。3タブで同じ文言を使う
const EMPTY_FILTERED_TITLE: &str = labels::NO_MATCH_TITLE;

/// 検索で全行が消えたときの表示。クリア操作は3タブで同じ
#[component]
fn EmptyFilteredSearch(search: RwSignal<AssetSearch>) -> impl IntoView {
    view! {
        <AssetFilteredEmpty
            title=EMPTY_FILTERED_TITLE
            on_clear=move || {
                search.update(|search| *search = AssetSearch::default());
            }
        />
    }
}

#[component]
fn StockContent(
    rows: Vec<AssetBalanceRow>,
    fallback_totals: Option<AssetBalanceSummary>,
    search: RwSignal<AssetSearch>,
    search_count: RwSignal<(usize, usize)>,
    sort_key: RwSignal<SortKey>,
    sort_order: RwSignal<SortOrder>,
    dividends: RwSignal<DividendMaps>,
    lookup: RwSignal<AssetBalanceLookupStore>,
    generation: Generation,
) -> impl IntoView {
    let total_count = rows.len();
    let empty = rows.is_empty();
    let option_rows = rows.clone();
    // 全保有分の変換は検索語に依存させない。検索入力では絞り込みだけ再計算する
    let rows_for_all = rows.clone();
    let all_views =
        Memo::new(move |_| store::all_portfolio_views(&rows_for_all, lookup, generation));
    let rows_for_filtered = rows.clone();
    let filtered_views = Memo::new(move |_| {
        store::filtered_portfolio_views(&rows_for_filtered, &search.get(), lookup, generation)
    });
    search_count.set((filtered_views.get_untracked().len(), total_count));
    Effect::new(move |_| {
        search_count.set((filtered_views.with(std::vec::Vec::len), total_count));
    });
    // 見出しの基準日と同じ代表を表の日付出し分けにも使う(絞り込み前の全行で決める)
    let date_rep = {
        let dates = summary::stock_price_dates(&rows);
        format::price_date_representative(dates.into_iter()).map(str::to_string)
    };
    let account_options = Memo::new(move |_| search::stock_accounts(&option_rows));
    let course_options = Memo::new(|_| Vec::<String>::new());
    let summary_fallback = fallback_totals.clone();
    let summary = Memo::new(move |_| {
        let filtering = !search.with(AssetSearch::is_empty);
        if filtering {
            let (values, tags) = filtered_views
                .with(|views| summary::stock_summary_values(views, None, &dividends.get()));
            let purchase = filtered_views.with(|views| {
                let total: f64 = views.iter().map(|view| view.purchase).sum();
                Some(total)
            });
            (values, tags, purchase)
        } else {
            let (values, tags) = all_views.with(|views| {
                summary::stock_summary_values(views, summary_fallback.as_ref(), &dividends.get())
            });
            let purchase = summary_fallback
                .as_ref()
                .map(|summary| {
                    crate::features::asset_balance::dec_to_f64(&summary.total_purchase_amount)
                })
                .or_else(|| {
                    all_views.with(|views| {
                        let total: f64 = views.iter().map(|view| view.purchase).sum();
                        Some(total)
                    })
                });
            (values, tags, purchase)
        }
    });
    let pending = Memo::new(move |_| {
        let filtering = !search.with(AssetSearch::is_empty);
        if filtering {
            filtered_views.with(|views| {
                asset_balance::valuation_has_pending(
                    views.iter().any(|view| view.current_price <= 0.0),
                    false,
                )
            })
        } else {
            asset_balance::valuation_has_pending(
                summary::stock_pending_from_parts(&rows, fallback_totals.as_ref()),
                false,
            )
        }
    });
    view! {
        {empty.then(|| view! { <AssetEmptyPanel /> }.into_any())}
        <section id="assetbalance-stock-list">
            {move || {
                (!empty).then(|| {
                    let (values, tags, purchase) = summary.get();
                    view! {
                        <SkeletonSummary>
                            <AssetSummaryBand
                                market=values.market
                                profit=values.profit
                                profit_rate=values.profit_rate
                                daily_change=values.daily_change
                                tags=tags
                                purchase=purchase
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
                    sort_options=&SortKey::ALL
                    key_label=|key: SortKey| key.label()
                    key_value=|key: SortKey| key.value()
                    key_from_value=|value: &str| SortKey::from_value(value)
                    sort_key=sort_key
                    sort_order=sort_order
                    composition=true
                />
            </SkeletonSearch>
            <div class="asset-list-surface">
                <div class="hidden lg:block print:block">
                    {move || {
                        let views = filtered_views.get();
                        let sorted = sorted_stock_views(
                            &views,
                            &dividends.get(),
                            sort_key.get(),
                            sort_order.get(),
                        );
                        view! {
                            <AssetHoldingsTable
                                views=sorted
                                price_date_rep=date_rep.clone()
                                dividends=dividends
                                sort_key=sort_key
                                sort_order=sort_order
                            />
                        }
                    }}
                </div>
                <div class="lg:hidden print:hidden">
                    {move || {
                        let views = filtered_views.get();
                        let sorted = sorted_stock_views(
                            &views,
                            &dividends.get(),
                            sort_key.get(),
                            sort_order.get(),
                        );
                        view! { <HoldingsList views=sorted dividends=dividends /> }
                    }}
                </div>
            </div>
            {move || {
                (!empty && filtered_views.with(std::vec::Vec::is_empty)).then(|| {
                    view! { <EmptyFilteredSearch search=search /> }
                })
            }}
                </>
            })}
        </section>
    }
    .into_any()
}

#[component]
fn FundContent(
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
            let (market, purchase, profit, daily) = fund_summary(&views, None);
            (
                market,
                purchase,
                profit,
                daily,
                profit_rate(profit, purchase),
            )
        } else {
            let (market, purchase, profit, daily) = fund_summary(&all_views, fallback.as_ref());
            (
                market,
                purchase,
                profit,
                daily,
                profit_rate(profit, purchase),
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
            let distributions = summary::filtered_fund_distributions(&views, &maps);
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

/// 株と投信で表記が違う口座を選択肢の表示名で1つにまとめる
fn all_account_options<'a>(accounts: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for account in accounts {
        let display = badge::account_display_name(account).to_string();
        if !out.iter().any(|item| item == &display) {
            out.push(display);
        }
    }
    out
}

/// 表記違いの口座も選択肢の表示名で比べる
fn all_account_matches(account: Option<&str>, selected: &[String]) -> bool {
    account.is_some_and(|account| {
        let display = badge::account_display_name(account);
        selected.iter().any(|item| item == display)
    })
}

#[component]
fn AllContent(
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
            .filter(|row| all_account_matches(row.account.as_deref(), &search.accounts))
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
        fund_summary(&fund_views, fund_resolved.fallback_totals.as_ref());
    let stock_profit_full = stock_market_full - stock_purchase_full;
    let market_full = stock_market_full + fund_market_full;
    let purchase_full = stock_purchase_full + fund_purchase_full;
    let profit_full = stock_profit_full + fund_profit_full;
    let daily_full = combined_daily(stock_daily_full, fund_daily_full);
    let profit_rate_full = profit_rate(profit_full, purchase_full);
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
        all_account_options(accounts.iter().map(String::as_str))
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
                        let sorted = apply_order(&rows, order);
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
    fn apply_order_maps_sorted_index_to_rows() {
        let rows = vec!["a", "b", "c"];
        assert_eq!(apply_order(&rows, vec![2, 0]), vec!["c", "a"]);
        let empty: Vec<String> = Vec::new();
        assert!(apply_order(&empty, Vec::new()).is_empty());
    }

    #[test]
    fn all_account_options_merges_stock_and_fund_spellings() {
        assert_eq!(
            all_account_options(["特定", "特定口座", "NISA", "NISA口座"]),
            ["特定".to_string(), "NISA".to_string()]
        );
        assert!(all_account_options([]).is_empty());
    }

    #[test]
    fn all_account_matches_uses_display_name() {
        let selected = ["特定".to_string()];
        assert!(all_account_matches(Some("特定"), &selected));
        assert!(all_account_matches(Some("特定口座"), &selected));
        assert!(!all_account_matches(Some("NISA"), &selected));
        assert!(!all_account_matches(None, &selected));
        assert!(!all_account_matches(Some("特定"), &[]));
    }

    #[test]
    fn profit_rate_returns_none_when_purchase_is_zero() {
        assert_eq!(profit_rate(100.0, 1000.0), Some(10.0));
        assert_eq!(profit_rate(-50.0, 1000.0), Some(-5.0));
        assert_eq!(profit_rate(100.0, 0.0), None);
    }

    #[test]
    fn combined_daily_prefers_sum_then_either_side() {
        assert_eq!(combined_daily(Some(10.0), Some(20.0)), Some(30.0));
        assert_eq!(combined_daily(Some(10.0), None), Some(10.0));
        assert_eq!(combined_daily(None, Some(20.0)), Some(20.0));
        assert_eq!(combined_daily(None, None), None);
    }

    #[test]
    fn fund_summary_uses_rows_when_no_fallback() {
        let rows = [fund_row("100", "10", None), fund_row("300", "-5", None)];
        let views: Vec<_> = rows.iter().map(fund::fund_view).collect();
        let (market, purchase, profit, daily) = fund_summary(&views, None);
        assert_eq!(market, 400.0);
        assert_eq!(purchase, 2000.0);
        assert_eq!(profit, 5.0);
        assert_eq!(daily, None);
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
        let (full_market, _, _, _) = fund_summary(&views, Some(&fallback));
        assert_eq!(full_market, 9999.0);
        let (filtered_market, filtered_purchase, _, _) = fund_summary(&views[..1], None);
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
