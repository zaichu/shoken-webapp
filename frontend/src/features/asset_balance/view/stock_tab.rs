use super::asset_columns;
use super::asset_table::AssetHoldingsTable;
use super::holdings_list::HoldingsList;
use super::search_bar::{AssetSearchControls, ListSort};
use super::summary;
use super::tab_frame::AssetTabFrame;
use super::total;
use crate::api::dto::AssetBalanceSummary;
use crate::features::asset_balance;
use crate::features::asset_balance::AssetKind;
use crate::features::asset_balance::csv::AssetBalanceRow;
use crate::features::asset_balance::fund::AssetSearch;
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::holdings::{HoldingRow, HoldingView};
use crate::features::asset_balance::model;
use crate::features::asset_balance::portfolio;
use crate::features::asset_balance::portfolio::{SortInput, SortKey, SortOrder};
use crate::features::asset_balance::search;
use crate::features::dividend_per_share::DividendMaps;
use crate::ui::detail_dialog::DetailDialog;
use leptos::prelude::*;

fn holding_rows(views: &[HoldingView], dividends: &DividendMaps) -> Vec<HoldingRow> {
    views
        .iter()
        .map(|view| HoldingRow {
            view: view.clone(),
            dividend: holdings::view_dividend(view, dividends),
        })
        .collect()
}

/// 並べ替えた株式行。PC表とモバイル一覧で共有する
fn sorted_rows(
    views: &[HoldingView],
    dividends: &DividendMaps,
    key: SortKey,
    order: SortOrder,
) -> Vec<HoldingRow> {
    let rows = holding_rows(views, dividends);
    let order = portfolio::sort_holdings(
        rows.iter().map(|row| SortInput {
            code: row.view.code.as_str(),
            valuation: (&row.view).into(),
            dividend: &row.dividend,
        }),
        key,
        order,
    );
    model::apply_order(&rows, order)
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
) -> impl IntoView {
    let total_count = rows.len();
    let empty = rows.is_empty();
    let option_rows = rows.clone();
    let rows_for_filtered = rows.clone();
    let matched = Memo::new(move |_| {
        search.with(|search| {
            search::filter_asset_balances(&rows_for_filtered, search)
                .into_iter()
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let filtered_views = Memo::new(move |_| {
        matched.with(|rows| rows.iter().map(holdings::holding_view).collect::<Vec<_>>())
    });
    search_count.set((filtered_views.with_untracked(Vec::len), total_count));
    Effect::new(move |_| {
        search_count.set((filtered_views.with(std::vec::Vec::len), total_count));
    });
    // 見出しの基準日と同じ代表を表の日付出し分けにも使う(絞り込み前の全行で決める)
    let all_views = rows.iter().map(holdings::holding_view).collect::<Vec<_>>();
    let all = Memo::new(move |_| dividends.with(|maps| holding_rows(&all_views, maps)));
    let date_rep = summary::stock_price_date_rep(&rows);
    let account_options = Memo::new(move |_| search::stock_accounts(&option_rows));
    let summary_fallback = fallback_totals.clone();
    let summary = Memo::new(move |_| {
        let fallback = summary_fallback
            .as_ref()
            .filter(|_| search.with(AssetSearch::is_empty));
        matched.with(|rows| model::stock_summary(&rows.iter().collect::<Vec<_>>(), fallback))
    });
    let forecast = Memo::new(move |_| {
        filtered_views.with(|views| dividends.with(|maps| summary::stock_forecast(views, maps)))
    });
    let pending = Memo::new(move |_| {
        let filtering = !search.with(AssetSearch::is_empty);
        if filtering {
            filtered_views.with(|views| {
                asset_balance::valuation_has_pending(
                    views
                        .iter()
                        .any(|view| shared::price::available(view.current_price).is_none()),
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
    let sorted = Memo::new(move |_| {
        filtered_views.with(|views| {
            dividends.with(|maps| sorted_rows(views, maps, sort_key.get(), sort_order.get()))
        })
    });
    let selected = RwSignal::new(None::<HoldingView>);
    let total = total::filtered_total(
        move || filtered_views.with(Vec::len),
        summary,
        forecast,
        pending,
    );
    view! {
        <AssetTabFrame
            section_id="assetbalance-stock-list"
            empty=empty
            total=total
            table=move || {
                view! {
                    <AssetHoldingsTable
                        rows=sorted
                        all
                        selected
                        price_date_rep=date_rep.clone()
                        sort_key=sort_key
                        sort_order=sort_order
                    />
                }
            }
            list=move || {
                let rows = sorted.get();
                view! { <HoldingsList rows=rows selected /> }
            }
            search=search
            no_match=Signal::derive(move || filtered_views.with(std::vec::Vec::is_empty))
        >
            <AssetSearchControls
                search=search
                search_count=search_count
                account_options=account_options
                sort=ListSort { kind: AssetKind::Stock, options: &SortKey::ALL, key: sort_key, order: sort_order }
            />
        </AssetTabFrame>
        <HoldingDialog selected dividends />
    }
}

#[component]
fn HoldingDialog(
    selected: RwSignal<Option<HoldingView>>,
    dividends: RwSignal<DividendMaps>,
) -> impl IntoView {
    move || {
        selected.get().map(|view| {
            let dividend = dividends.with(|maps| holdings::view_dividend(&view, maps));
            let row = HoldingRow { view, dividend };
            let (left, right) = asset_columns::holding_detail_cells(&row);
            view! {
                <DetailDialog
                    name=row.view.name
                    code=row.view.code
                    account=crate::ui::format::account_or_unassigned(row.view.account.as_deref()).to_owned()
                    left=left
                    right=right
                    on_close=move || selected.set(None)
                    testid="asset-holding-dialog"
                />
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::asset_balance;
    use rust_decimal::Decimal;

    #[test]
    fn sorted_rows_follow_the_dividend_estimate() {
        let views = [9904, 9914].map(|code| {
            let mut row = asset_balance::balance_row(code);
            row.shares = Decimal::ONE_HUNDRED;
            holdings::holding_view(&row)
        });
        let sorted = |maps: &DividendMaps| {
            super::sorted_rows(&views, maps, SortKey::Dividend, SortOrder::Desc)
                .into_iter()
                .map(|row| (row.view.code, row.dividend.annual))
                .collect::<Vec<_>>()
        };
        let mut maps = DividendMaps {
            responded: true,
            ..Default::default()
        };
        maps.per_share.insert("9904".to_string(), 10.0);
        assert_eq!(
            sorted(&maps),
            [
                ("9904".to_string(), Some(1000.0)),
                ("9914".to_string(), None)
            ]
        );
        maps.per_share.insert("9914".to_string(), 20.0);
        assert_eq!(
            sorted(&maps),
            [
                ("9914".to_string(), Some(2000.0)),
                ("9904".to_string(), Some(1000.0))
            ]
        );
    }
}
