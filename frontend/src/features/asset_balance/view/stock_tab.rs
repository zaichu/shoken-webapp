use super::asset_table::AssetHoldingsTable;
use super::holdings_list::HoldingsList;
use super::main_content::EmptyFilteredSearch;
use super::search_bar::{AssetMobileSearchEntry, AssetSearchBar, ConditionKind};
use super::summary::{self, AssetSummaryBand};
use crate::api::dto::AssetBalanceSummary;
use crate::features::asset_balance;
use crate::features::asset_balance::csv::AssetBalanceRow;
use crate::features::asset_balance::format;
use crate::features::asset_balance::fund::AssetSearch;
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::holdings::HoldingView;
use crate::features::asset_balance::lookup::AssetBalanceLookupStore;
use crate::features::asset_balance::portfolio;
use crate::features::asset_balance::portfolio::{SortInput, SortKey, SortOrder};
use crate::features::asset_balance::search;
use crate::features::asset_balance::store;
use crate::features::dividend_per_share::DividendMaps;
use crate::session::Generation;
use crate::ui::asset_balance::AssetEmptyPanel;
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

/// 株式行を並べ替えた結果。PC表とモバイル一覧で共有する
fn sorted_stock_views(
    views: &[HoldingView],
    dividends: &DividendMaps,
    key: SortKey,
    order: SortOrder,
) -> Vec<HoldingView> {
    asset_balance::model::apply_order(views, sorted_views(views, dividends, key, order))
}

#[allow(clippy::needless_pass_by_value)]
#[component]
pub(super) fn StockContent(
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
