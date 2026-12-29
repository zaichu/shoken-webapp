use super::all_list::{AssetMergedList, AssetMergedTable, MergedDialog};
use super::asset_columns::{self, UnifiedRow};
use super::search_bar::{AssetSearchControls, ListSort};
use super::summary::{self, DividendForecast};
use super::tab_frame::AssetTabFrame;
use super::total;
use crate::api::dto::AssetBalanceSummary;
use crate::features::asset_balance;
use crate::features::asset_balance::AssetKind;
use crate::features::asset_balance::csv::AssetBalanceRow;
use crate::features::asset_balance::fund;
use crate::features::asset_balance::fund::{AssetSearch, FundBalanceRow, FundSortKey};
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::model;
use crate::features::asset_balance::portfolio::SortOrder;
use crate::features::asset_balance::search;
use crate::features::asset_balance::store::ResolvedFundBalance;
use crate::features::dividend_per_share::DividendMaps;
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
) -> MatchedRows {
    // 口座は表示名で絞る(表記違いを同じ選択肢にまとめる)。コースは語彙が違うため落とす
    let scoped = fund::text_only_search(search);
    let account_matches = |account: Option<&str>| {
        search.accounts.is_empty()
            || asset_balance::search::all_account_matches(account, &search.accounts)
    };
    let stocks = search::filter_asset_balances(stock_rows, &scoped)
        .into_iter()
        .filter(|row| account_matches(row.account.as_ref().map(Account::as_str)))
        .cloned()
        .collect();
    let funds = fund::filter_fund_rows(fund_rows, &scoped)
        .into_iter()
        .filter(|row| account_matches(Some(row.account.as_str())))
        .cloned()
        .collect();
    MatchedRows { stocks, funds }
}

fn unified_rows(
    matched: &MatchedRows,
    courses: &fund::FundCourses,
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
            .map(|row| asset_columns::unified_from_fund(&courses.view(row), dividends)),
    );
    rows
}

fn matched_has_pending(matched: &MatchedRows) -> bool {
    asset_balance::valuation_has_pending(
        matched
            .stocks
            .iter()
            .any(|row| shared::price::available(row.current_price).is_none()),
        matched.funds.iter().any(|row| !row.nav_is_latest),
    )
}

fn matched_forecast(
    matched: &MatchedRows,
    courses: &fund::FundCourses,
    dividends: &DividendMaps,
    purchase: Decimal,
) -> DividendForecast {
    let Some(distributions) = courses.distributions(&matched.funds, dividends) else {
        return DividendForecast::new(None, None);
    };
    let views: Vec<_> = matched.stocks.iter().map(holdings::holding_view).collect();
    let stock_total = summary::stock_kpi(&views, dividends).total_annual_dividends;
    let no_dividend = stock_total.is_none()
        && distributions == Decimal::ZERO
        && matched.funds.is_empty()
        && summary::is_stock_views_no_dividend_only(&views, dividends);
    let unknown_purchase: Decimal = views
        .iter()
        .filter(|view| !dividends.per_share.contains_key(&view.code))
        .map(|view| view.purchase)
        .sum();
    summary::all_forecast(
        stock_total,
        distributions,
        purchase - unknown_purchase,
        no_dividend,
    )
}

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
) -> impl IntoView {
    let total_count = stock_rows.len() + fund_resolved.rows.len();
    let empty = total_count == 0;
    // 株の見出しと同じ代表を行の日付出し分けに使う(絞り込み前の全行)。
    // 投信の行は日付を出さない(基準日は title にだけ入れる)
    let stock_date_rep = summary::stock_price_date_rep(&stock_rows);
    let stock_rows_for_options = stock_rows.clone();
    let fund_rows_for_options = fund_resolved.rows.clone();
    let account_options = Memo::new(move |_| {
        let mut accounts = search::stock_accounts(&stock_rows_for_options);
        accounts.extend(fund::fund_accounts(&fund_rows_for_options));
        asset_balance::search::all_account_options(accounts.iter().map(String::as_str))
    });
    let stock_rows_for_match = stock_rows.clone();
    let fund_rows_for_match = fund_resolved.rows.clone();
    let courses = StoredValue::new(fund::FundCourses::new(&fund_rows_for_match));
    let matched = Memo::new(move |_| {
        self::matching_rows(&stock_rows_for_match, &fund_rows_for_match, &search.get())
    });
    let filtered = Memo::new(move |_| {
        dividends.with(|maps| {
            courses.with_value(|courses| {
                matched
                    .with(|matched| unified_rows(matched, courses, maps, stock_date_rep.as_deref()))
            })
        })
    });
    let sorted = Memo::new(move |_| {
        filtered.with(|rows| {
            let order = asset_columns::sort_unified(rows, sort_key.get(), sort_order.get());
            model::apply_order(rows, order)
        })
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
                &matched.stocks.iter().collect::<Vec<_>>(),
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
            matched.with(matched_has_pending)
        }
    });
    let forecast = Memo::new(move |_| {
        let purchase = summary.get().purchase;
        courses.with_value(|courses| {
            dividends.with(|maps| {
                matched.with(|matched| self::matched_forecast(matched, courses, maps, purchase))
            })
        })
    });
    let selected = RwSignal::new(None);
    let mobile = RwSignal::new(None);
    let total = total::filtered_total(move || filtered.with(Vec::len), summary, forecast, pending);
    view! {
        <AssetTabFrame
            section_id="assetbalance-all-list"
            empty=empty
            total=total
            table=move || {
                view! { <AssetMergedTable selected rows=sorted sort_key=sort_key sort_order=sort_order /> }
            }
            list=move || {
                let rows = sorted.get();
                view! { <AssetMergedList rows=rows selected=mobile /> }
            }
            search=search
            no_match=Signal::derive(move || filtered.with(std::vec::Vec::is_empty))
        >
            <AssetSearchControls
                search=search
                search_count=search_count
                account_options=account_options
                sort=ListSort { kind: AssetKind::All, options: &FundSortKey::MERGED, key: sort_key, order: sort_order }
            />
        </AssetTabFrame>
        <MergedDialog rows=sorted selected mobile />
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::asset_balance;
    use rust_decimal_macros::dec;

    #[test]
    fn all_yield_keeps_funds_and_zero_dividends_but_excludes_unknown_stocks() {
        let stocks = [9901, 9902, 9903].map(|code| {
            let mut row = asset_balance::balance_row(code);
            row.shares = dec!(200);
            row.total_purchase_amount = dec!(240000);
            row
        });
        let mut fund = asset_balance::fund_row("100", "10", None);
        fund.total_purchase_amount = dec!(120000);
        let matched = MatchedRows {
            stocks: stocks.into(),
            funds: vec![fund],
        };
        let courses = fund::FundCourses::new(&matched.funds);
        let maps = DividendMaps {
            per_share: [("9901".into(), 60.0), ("9902".into(), 0.0)].into(),
            responded: true,
            ..DividendMaps::default()
        };
        let forecast = matched_forecast(&matched, &courses, &maps, dec!(840000));
        assert_eq!(
            forecast.yield_text,
            crate::ui::format::format_percentage_value(2.0)
        );
    }

    #[test]
    fn matching_rows_filters_stocks_and_funds() {
        let mut specific = asset_balance::balance_row(9904);
        specific.account = Some("特定".parse().unwrap());
        let without_account = asset_balance::balance_row(9914);
        let stocks = [specific, without_account];
        let mut nisa = asset_balance::fund_row("300", "-5", None);
        nisa.account = "NISA".parse().unwrap();
        let funds = [asset_balance::fund_row("100", "10", None), nisa];
        let matched = |search: &AssetSearch| super::matching_rows(&stocks, &funds, search);

        let all = matched(&AssetSearch::default());
        assert_eq!((all.stocks.len(), all.funds.len()), (2, 2));

        let by_account = matched(&AssetSearch {
            accounts: vec!["特定".to_string()],
            ..Default::default()
        });
        assert_eq!(by_account.stocks.len(), 1);
        assert_eq!(by_account.stocks[0], stocks[0]);
        assert_eq!(by_account.funds.len(), 1);
        assert_eq!(by_account.funds[0].market_value, dec!(100));

        let by_text = matched(&AssetSearch {
            text: "ファンド300".to_string(),
            ..Default::default()
        });
        assert_eq!(by_text.stocks.len(), 0);
        assert_eq!(by_text.funds.len(), 1);
    }
}
