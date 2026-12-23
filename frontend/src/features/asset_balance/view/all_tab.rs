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
use crate::features::asset_balance::fund::{AssetSearch, FundBalanceRow, FundSortKey};
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::lookup::AssetBalanceLookupStore;
use crate::features::asset_balance::model;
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
use rust_decimal::Decimal;
use shared::value::Account;

#[derive(Clone, Debug, PartialEq)]
struct MatchedRows {
    stocks: Vec<AssetBalanceRow>,
    funds: Vec<FundBalanceRow>,
}

/// 絞り込みに合う行。一覧と合計がずれないよう、どちらもこの行から作る
fn matching_rows(
    stock_rows: &[AssetBalanceRow],
    fund_rows: &[FundBalanceRow],
    search: &AssetSearch,
    lookup: RwSignal<AssetBalanceLookupStore>,
    generation: Generation,
) -> MatchedRows {
    // 口座は表示名で絞る(表記違いを同じ選択肢にまとめる)。コースは語彙が違うため落とす
    let scoped = fund::text_only_search(search);
    let account_matches = |account: Option<&str>| {
        search.accounts.is_empty()
            || asset_balance::search::all_account_matches(account, &search.accounts)
    };
    let mut stocks = store::resolved_rows(
        search::filter_asset_balances(stock_rows, &scoped),
        lookup,
        generation,
    );
    stocks.retain(|row| account_matches(row.account.as_ref().map(Account::as_str)));
    let funds = fund::filter_fund_rows(fund_rows, &scoped)
        .into_iter()
        .filter(|row| account_matches(Some(row.account.as_str())))
        .cloned()
        .collect();
    MatchedRows { stocks, funds }
}

fn unified_rows(
    matched: &MatchedRows,
    dividends: &DividendMaps,
    stock_date_rep: Option<&str>,
) -> Vec<UnifiedRow> {
    let mut rows: Vec<UnifiedRow> = matched
        .stocks
        .iter()
        .map(|row| asset_columns::unified_from_stock(&holdings::holding_view(row), dividends))
        .collect();
    asset_columns::mark_stock_date_outliers(&mut rows, stock_date_rep);
    rows.extend(
        matched
            .funds
            .iter()
            .map(|row| asset_columns::unified_from_fund(&fund::fund_view(row), dividends)),
    );
    rows
}

#[component]
#[expect(
    clippy::too_many_lines,
    reason = "splitting the function is handled separately"
)]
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
    let total_count = stock_rows.len() + fund_resolved.rows.len();
    let empty = total_count == 0;
    // 株の見出しと同じ代表を行の日付出し分けに使う(絞り込み前の全行)。
    // 投信の行は日付を出さない(基準日は title にだけ入れる)
    let stock_date_rep = {
        let dates = summary::stock_price_dates(&stock_rows);
        format::price_date_representative(dates.into_iter()).map(str::to_string)
    };
    let stock_rows_for_options = stock_rows.clone();
    let fund_rows_for_options = fund_resolved.rows.clone();
    let account_options = Memo::new(move |_| {
        let mut accounts = search::stock_accounts(&stock_rows_for_options);
        accounts.extend(fund::fund_accounts(&fund_rows_for_options));
        asset_balance::search::all_account_options(accounts.iter().map(String::as_str))
    });
    let course_options = Memo::new(|_| Vec::<String>::new());
    let stock_rows_for_match = stock_rows.clone();
    let fund_rows_for_match = fund_resolved.rows.clone();
    let matched = Memo::new(move |_| {
        matching_rows(
            &stock_rows_for_match,
            &fund_rows_for_match,
            &search.get(),
            lookup,
            generation,
        )
    });
    let filtered = Memo::new(move |_| {
        let maps = dividends.get();
        matched.with(|matched| unified_rows(matched, &maps, stock_date_rep.as_deref()))
    });
    search_count.set((filtered.with_untracked(std::vec::Vec::len), total_count));
    Effect::new(move |_| {
        search_count.set((filtered.with(std::vec::Vec::len), total_count));
    });
    let stock_totals = stock_fallback.clone();
    let fund_totals = fund_resolved.fallback_totals.clone();
    let summary = Memo::new(move |_| {
        let unfiltered = search.with(AssetSearch::is_empty);
        matched.with(|matched| {
            model::stock_summary(
                &matched.stocks,
                stock_totals.as_ref().filter(|_| unfiltered),
            )
            .combine(model::fund_summary(
                &matched.funds.iter().collect::<Vec<_>>(),
                fund_totals.as_ref().filter(|_| unfiltered),
            ))
        })
    });
    let pending = Memo::new(move |_| {
        if search.with(AssetSearch::is_empty) {
            asset_balance::valuation_has_pending(
                summary::stock_pending_from_parts(&stock_rows, stock_fallback.as_ref()),
                summary::fund_has_pending(&fund_resolved),
            )
        } else {
            matched.with(|matched| {
                asset_balance::valuation_has_pending(
                    matched
                        .stocks
                        .iter()
                        .any(|row| row.current_price <= Decimal::ZERO),
                    matched.funds.iter().any(|row| !row.nav_is_latest),
                )
            })
        }
    });
    let tags = Memo::new(move |_| {
        let maps = dividends.get();
        let purchase = format::dec_to_f64(&summary.get().purchase);
        let unfiltered = search.with(AssetSearch::is_empty);
        matched.with(|matched| {
            let distributions = if unfiltered {
                maps.fund_distributions
            } else {
                summary::filtered_fund_distributions(
                    matched.funds.iter().map(|row| row.fund_name.clone()),
                    &maps,
                )
            };
            let views: Vec<_> = matched.stocks.iter().map(holdings::holding_view).collect();
            let stock_total = summary::stock_kpi(&views, &maps).total_annual_dividends;
            let no_dividend = stock_total.is_none()
                && distributions == Decimal::ZERO
                && matched.funds.is_empty()
                && summary::is_stock_views_no_dividend_only(&views, &maps);
            summary::all_summary_tags(stock_total, distributions, purchase, no_dividend)
        })
    });
    view! {
        {empty.then(|| view! { <AssetEmptyPanel /> }.into_any())}
        <section id="assetbalance-all-list">
            {move || {
                (!empty).then(|| {
                    let current_tags = tags.get();
                    let totals = summary.get();
                    let show_pending = pending.get();
                    view! {
                        <SkeletonSummary>
                            <AssetSummaryBand
                                market=totals.market.as_ref().map(format::dec_to_f64)
                                profit=totals.profit.as_ref().map(format::dec_to_f64)
                                profit_rate=totals.profit_rate()
                                daily_change=totals.daily_change.as_ref().map(format::dec_to_f64)
                                tags=current_tags
                                purchase=Some(format::dec_to_f64(&totals.purchase))
                                show_pending=show_pending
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::asset_balance;
    use rust_decimal_macros::dec;

    #[test]
    fn matching_rows_filters_stocks_and_funds_and_uses_refreshed_rows() {
        Owner::new().with(|| {
            let generation = Generation::new(1);
            let mut specific = asset_balance::balance_row(9904);
            specific.account = Some("特定".parse().unwrap());
            let without_account = asset_balance::balance_row(9914);
            let mut refreshed = specific.clone();
            refreshed.current_price = dec!(3000);
            let lookup = RwSignal::new(AssetBalanceLookupStore::new());
            lookup.update(|store| store.seed(generation, &[refreshed]));
            let stocks = [specific, without_account];
            let mut nisa = asset_balance::fund_row("300", "-5", None);
            nisa.account = "NISA".parse().unwrap();
            let funds = [asset_balance::fund_row("100", "10", None), nisa];
            let matched =
                |search: &AssetSearch| matching_rows(&stocks, &funds, search, lookup, generation);

            let all = matched(&AssetSearch::default());
            assert_eq!((all.stocks.len(), all.funds.len()), (2, 2));

            let by_account = matched(&AssetSearch {
                accounts: vec!["特定".to_string()],
                ..Default::default()
            });
            assert_eq!(by_account.stocks.len(), 1);
            assert_eq!(by_account.stocks[0].current_price, dec!(3000));
            assert_eq!(by_account.funds.len(), 1);
            assert_eq!(by_account.funds[0].market_value, dec!(100));

            let by_text = matched(&AssetSearch {
                text: "ファンド300".to_string(),
                ..Default::default()
            });
            assert_eq!(by_text.stocks.len(), 0);
            assert_eq!(by_text.funds.len(), 1);
        });
    }
}
