use super::asset_table::AssetHoldingsTable;
use super::holdings_list::HoldingsList;
use super::search_bar::{AssetSearchControls, ConditionKind};
use super::summary;
use super::tab_frame::AssetTabFrame;
use crate::api::dto::AssetBalanceSummary;
use crate::features::asset_balance;
use crate::features::asset_balance::csv::AssetBalanceRow;
use crate::features::asset_balance::format;
use crate::features::asset_balance::fund::AssetSearch;
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::holdings::HoldingView;
use crate::features::asset_balance::lookup::AssetBalanceLookupStore;
use crate::features::asset_balance::model;
use crate::features::asset_balance::portfolio;
use crate::features::asset_balance::portfolio::{SortInput, SortKey, SortOrder};
use crate::features::asset_balance::search;
use crate::features::asset_balance::store;
use crate::features::dividend_per_share::DividendMaps;
use crate::session::Generation;
use leptos::prelude::*;
use rust_decimal::Decimal;

fn sorted_views(
    views: &[HoldingView],
    dividends: &DividendMaps,
    key: SortKey,
    order: SortOrder,
) -> Vec<usize> {
    let dividends_vec: Vec<_> = views
        .iter()
        .map(|view| {
            holdings::holding_dividend(
                &view.code,
                format::dec_to_f64(&view.shares),
                format::dec_to_f64(&view.average_price),
                dividends,
            )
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
    let date_rep = summary::stock_price_date_rep(&rows);
    let account_options = Memo::new(move |_| search::stock_accounts(&option_rows));
    let course_options = Memo::new(|_| Vec::<String>::new());
    let rows_for_summary = rows.clone();
    let summary_fallback = fallback_totals.clone();
    let summary = Memo::new(move |_| {
        let search = search.get();
        let fallback = summary_fallback.as_ref().filter(|_| search.is_empty());
        let targets = search::filter_asset_balances(&rows_for_summary, &search);
        model::stock_summary(&store::resolved_rows(targets, lookup, generation), fallback)
    });
    let tags = Memo::new(move |_| {
        let views = if search.with(AssetSearch::is_empty) {
            all_views
        } else {
            filtered_views
        };
        views.with(|views| summary::stock_summary_tags(views, &dividends.get()))
    });
    let pending = Memo::new(move |_| {
        let filtering = !search.with(AssetSearch::is_empty);
        if filtering {
            filtered_views.with(|views| {
                asset_balance::valuation_has_pending(
                    views.iter().any(|view| view.current_price <= Decimal::ZERO),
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
    let sorted_rows = move || {
        sorted_stock_views(
            &filtered_views.get(),
            &dividends.get(),
            sort_key.get(),
            sort_order.get(),
        )
    };
    view! {
        <AssetTabFrame
            section_id="assetbalance-stock-list"
            empty=empty
            summary=summary
            tags=tags
            pending=pending
            table=move || {
                let sorted = sorted_rows();
                view! {
                    <AssetHoldingsTable
                        views=sorted
                        price_date_rep=date_rep.clone()
                        dividends=dividends
                        sort_key=sort_key
                        sort_order=sort_order
                    />
                }
            }
            list=move || {
                let sorted = sorted_rows();
                view! { <HoldingsList views=sorted dividends=dividends /> }
            }
            search=search
            no_match=Signal::derive(move || filtered_views.with(std::vec::Vec::is_empty))
        >
            <AssetSearchControls
                search=search
                search_count=search_count
                conditions=&[ConditionKind::Account]
                account_options=account_options
                course_options=course_options
                sort_options=&SortKey::ALL
                key_label=SortKey::label
                key_value=SortKey::value
                key_from_value=SortKey::from_value
                sort_key=sort_key
                sort_order=sort_order
            />
        </AssetTabFrame>
    }
}
