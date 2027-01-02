mod donut;

use crate::app;
use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::fund;
use crate::features::asset_balance::fund::FundView;
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::holdings::HoldingView;
use crate::features::asset_balance::model;
use crate::features::asset_balance::model::{ValuationInput, ValuationTotals};
use crate::features::asset_balance::portfolio;
use crate::features::asset_balance::portfolio::{
    CompositionBasis, CompositionEntry, CompositionGroup, CompositionRow, CompositionSource,
    FundAccount,
};
use crate::features::asset_balance::store;
use crate::features::dividend_per_share::{self, DividendMaps};
use crate::session;
use crate::ui::amount::{Amount, CopyAmount, PnlPair};
use crate::ui::asset_balance::{AssetPageError, CompositionFrame};
use crate::ui::button::TabButton;
use crate::ui::disclosure::{DisclosureHint, DisclosureStyle, DisclosureToggle};
use crate::ui::empty_state::{CsvEmptyState, EmptyState};
use crate::ui::focus;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::labels::UnavailableKind;
use crate::ui::list_row::ListRow;
use crate::ui::page_frame::PageFrame;
use crate::ui::page_skeleton::SkeletonNote;
use crate::ui::segmented::Segmented;
use crate::ui::state::{ListLoadError, ListSkeleton, ListSkeletonVariant};
use crate::ui::underline_tabs::{self, SwipeArea, SwipeMotion, SwipeSlide};
use crate::urls;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const BASIS_OPTIONS: &[(&str, &str)] = &[
    ("market_value", labels::MARKET_VALUE),
    ("dividend", labels::ANNUAL_EXPECTED_DIVIDEND),
];

fn basis_cells(
    views: &[HoldingView],
    funds: &[FundView],
    basis: CompositionBasis,
    dividends: &DividendMaps,
) -> Vec<(Option<f64>, Option<labels::UnavailableKind>)> {
    let mut cells: Vec<_> = views
        .iter()
        .map(|view| match basis {
            CompositionBasis::MarketValue => {
                let value = model::holding_valuation(&ValuationInput::from(view))
                    .market_value
                    .as_ref()
                    .map(balance_format::dec_to_f64);
                (value, None)
            }
            CompositionBasis::Dividend => {
                let dividend = holdings::view_dividend(view, dividends);
                let cause = holdings::dividend_display_kind(&dividend);
                (dividend.annual, cause)
            }
        })
        .collect();
    match basis {
        CompositionBasis::MarketValue => cells.extend(funds.iter().map(|view| {
            (
                view.market_value.as_ref().map(balance_format::dec_to_f64),
                None,
            )
        })),
        CompositionBasis::Dividend => {
            let distributions = dividend_per_share::fund_distributions_by_holding(
                funds
                    .iter()
                    .map(|view| (view.name.as_str(), view.account.as_str())),
                dividends,
            );
            cells.extend(distributions.map(|amount| {
                let value = format::distribution_value(
                    amount.as_ref().map(balance_format::dec_to_f64),
                    dividends.responded,
                );
                (value.ok(), value.err())
            }));
        }
    }
    cells
}

/// 算出不可の区分の金額欄の表示。無配は無配と出し、取得中は取得中と出す
fn missing_primary_text(missing: Option<UnavailableKind>) -> String {
    missing
        .map_or(labels::MISSING, labels::unavailable_text)
        .to_string()
}

#[component]
pub fn AssetBalanceCompositionPage() -> impl IntoView {
    let session = session::use_session();
    let state = super::use_asset_balance_state(session, store::BalancePage::Assets);
    let dividends = state.holdings.dividends;
    let reload = move || {
        state.reload_stocks(session);
        state.reload_funds(session);
    };
    view! {
        <PageFrame title=labels::COMPOSITION back=true>
            <div class="flex flex-1 flex-col">
                {move || {
                    state.refresh_error()
                        .map(|message| {
                            view! { <AssetPageError message=message /> }
                        })
                }}
                {move || {
                    let generation = session.generation.get();
                    let list_error = state.holdings.balances.with(|slot| store::list_error(generation, slot));
                    let fund_error = state.holdings.funds.with(|slot| store::list_error(generation, slot));
                    let view = state.holdings
                        .balances
                        .with(|slot| store::resolve_asset_balance(generation, slot));
                    let fund_resolved = state.holdings
                        .funds
                        .with(|slot| store::resolve_fund_balance(generation, slot));
                    if let Some(message) = list_error.or(fund_error) {
                        return view! { <ListLoadError message=message on_retry=reload /> }
                            .into_any();
                    }
                    match (view, fund_resolved) {
                        (None, _) | (_, None) => view! { <ListSkeleton variant=ListSkeletonVariant::Cards /> }.into_any(),
                        (Some(view), Some(fund_data)) => {
                            let views = store::all_portfolio_views(&view.rows);
                            let fund_views: Vec<FundView> = fund_data
                                .rows
                                .iter()
                                .map(fund::fund_view)
                                .collect();
                            let market_sources = portfolio::market_sources(&view.rows, &fund_data.rows, &views, &fund_views);
                            view! {
                                <CompositionContent
                                    market_sources
                                    views=views
                                    funds=fund_views
                                    dividends=dividends
                                />
                            }
                                .into_any()
                        }
                    }
                }}
            </div>
        </PageFrame>
    }
}

fn rate_text(row: &CompositionRow) -> String {
    if row.computable {
        format::format_composition_rate(row.display_percentage)
    } else if row.missing == Some(UnavailableKind::Pending) {
        labels::unavailable_text(UnavailableKind::Pending).to_string()
    } else {
        labels::MISSING.to_string()
    }
}

#[derive(Default, Serialize, Deserialize)]
struct SavedAccounts {
    expanded: HashSet<(String, String)>,
    focused_href: Option<String>,
}

impl SavedAccounts {
    fn save(&self) {
        if let Ok(state) = serde_json::to_string(self) {
            app::save_list_state(state);
        }
    }
}

/// 構成比。国内株式と投資信託の両方を区分に入れる
#[component]
fn CompositionContent(
    market_sources: Vec<CompositionSource>,
    views: Vec<HoldingView>,
    funds: Vec<FundView>,
    dividends: RwSignal<DividendMaps>,
) -> impl IntoView {
    let (initial_group, initial_basis) = self::selection_in_url(&app::current_location());
    let saved = StoredValue::new(
        app::list_state()
            .and_then(|state| serde_json::from_str::<SavedAccounts>(&state).ok())
            .unwrap_or_default(),
    );
    let group = RwSignal::new(initial_group);
    let basis = RwSignal::new(initial_basis);
    Effect::watch(
        move || (group.get().value(), basis.get().value()),
        |(group, basis), _, _| {
            app::replace_url(&format!(
                "/assetbalance/composition?group={group}&basis={basis}"
            ));
        },
        false,
    );
    let (motion, current, on_select) = underline_tabs::tab_swipe(
        &CompositionGroup::ALL,
        group.into(),
        Callback::new(move |next| group.set(next)),
        move || basis.get(),
    );
    let empty = views.is_empty() && funds.is_empty();
    let dividend_funds = portfolio::dividend_funds(&funds);
    let cells = Memo::new(move |_| {
        let basis = basis.get();
        let funds = match basis {
            CompositionBasis::MarketValue => &funds,
            CompositionBasis::Dividend => &dividend_funds,
        };
        let sources = match basis {
            CompositionBasis::MarketValue => market_sources.clone(),
            CompositionBasis::Dividend => portfolio::composition_sources(&views, funds),
        };
        let (values, causes) = dividends
            .with(|maps| self::basis_cells(&views, funds, basis, maps))
            .into_iter()
            .unzip::<_, _, Vec<_>, Vec<_>>();
        (sources, values, causes)
    });
    let tabs: Children = Box::new(move || {
        view! {
            <div class="comp-content">
                <GroupTabs group current motion on_select />
                {(!empty).then(|| view! {
                    <div class="comp-basis-row">
                        <Segmented
                            options=BASIS_OPTIONS
                            value=Signal::derive(move || basis.get().value().to_string())
                            on_change=move |value| basis.set(self::basis_of(&value))
                            aria_label=labels::COMPOSITION_BASIS_LABEL
                            testid="comp-basis"
                        />
                    </div>
                })}
            </div>
        }
        .into_any()
    });
    view! {
        <CompositionFrame>
            <div class="page-bleed">
                <SwipeArea testid="asset-composition-stage" count=CompositionGroup::ALL.len()
                    current on_select motion tabs tabs_on_desktop=true>
                    {CompositionGroup::ALL.into_iter().enumerate().map(|(index, group)| view! {
                        <SwipeSlide index current motion>
                            <div class:comp-content=!empty>
                                {move || {
                                    if empty {
                                        return view! { <CsvEmptyState title=labels::ASSET_EMPTY_TITLE /> }.into_any();
                                    }
                                    let (entries, pending) = cells.with(|(sources, values, causes)| {
                                        (portfolio::composition_entries_with_causes(sources, group, values, causes),
                                         causes.contains(&Some(UnavailableKind::Pending)))
                                    });
                                    view! { <CompositionResult entries group basis=basis.get() pending saved /> }.into_any()
                                }}
                            </div>
                        </SwipeSlide>
                    }).collect_view()}
                </SwipeArea>
            </div>
        </CompositionFrame>
    }
}

fn basis_of(value: &str) -> CompositionBasis {
    if value == CompositionBasis::Dividend.value() {
        CompositionBasis::Dividend
    } else {
        CompositionBasis::MarketValue
    }
}

fn selection_in_url(url: &str) -> (CompositionGroup, CompositionBasis) {
    let group = urls::tab_query_value(url, "group");
    let group = CompositionGroup::ALL
        .into_iter()
        .find(|item| Some(item.value()) == group.as_deref())
        .unwrap_or(CompositionGroup::Holding);
    let basis = urls::tab_query_value(url, "basis").unwrap_or_default();
    (group, self::basis_of(&basis))
}

fn group_tab_id(group: CompositionGroup) -> String {
    format!("comp-tab-{}", group.value())
}

#[component]
fn GroupTabs(
    group: RwSignal<CompositionGroup>,
    current: Signal<usize>,
    motion: SwipeMotion,
    on_select: Callback<usize>,
) -> impl IntoView {
    let list = NodeRef::<leptos::html::Div>::new();
    Effect::new(move || {
        if motion.dragging.get()
            && let Some(list) = list.get()
        {
            underline_tabs::place_ink(&list, current.get(), motion.progress.get());
        }
    });
    let on_keydown = move |event: web_sys::KeyboardEvent| {
        if let Some(next) = underline_tabs::next_tab_index(
            CompositionGroup::ALL.len(),
            current.get_untracked(),
            &event.key(),
        ) {
            event.prevent_default();
            on_select.run(next);
            underline_tabs::focus_tab_by_id(&self::group_tab_id(CompositionGroup::ALL[next]));
        }
    };
    view! {
        <div class="comp-tab-row">
            <div
                class="page-tab-list"
                role="tablist"
                aria-label=labels::COMPOSITION_GROUP_LABEL
                data-testid="asset-composition-tabs"
                data-swiping=move || motion.dragging.get().to_string()
                node_ref=list
            >
                {CompositionGroup::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(index, item)| {
                        view! {
                            <TabButton
                                id=self::group_tab_id(item)
                                selected=move || group.get() == item
                                testid=self::group_tab_id(item)
                                on_click=move |_| on_select.run(index)
                                on_keydown=on_keydown
                            >
                                {item.label()}
                            </TabButton>
                        }
                    })
                    .collect_view()}
                <span class="tab-swipe-ink" data-on=move || motion.dragging.get().to_string()></span>
            </div>
        </div>
    }
}

#[component]
fn CompositionResult(
    entries: Vec<CompositionEntry>,
    pending: bool,
    group: CompositionGroup,
    basis: CompositionBasis,
    saved: StoredValue<SavedAccounts>,
) -> impl IntoView {
    let entries = if group == CompositionGroup::Holding && basis == CompositionBasis::Dividend {
        portfolio::merge_dividend_courses(entries)
    } else {
        entries
    };
    let values: Vec<Option<f64>> = entries.iter().map(|entry| entry.value).collect();
    let (total, percentages) = portfolio::composition_percentages(&values);
    let rows = portfolio::composition_rows(group, &entries, &percentages);
    let amount = format::f64_to_decimal(total).filter(|_| values.iter().any(Option::is_some));
    let (yen, text) = match basis {
        CompositionBasis::MarketValue => (amount, balance_format::format_valuation_amount(amount)),
        CompositionBasis::Dividend => (
            amount.filter(|_| !pending),
            format::forecast_text(amount, pending),
        ),
    };
    let center = match group {
        CompositionGroup::Holding => labels::composition_total(rows.len()),
        CompositionGroup::Product => labels::composition_kinds(rows.len()),
        CompositionGroup::Account => labels::composition_accounts(rows.len()),
    };
    view! {
        <SkeletonNote note=labels::composition_basis_note(basis.label())>
            <CopyAmount label=basis.label() yen text=text.clone() />
        </SkeletonNote>
        {if total <= 0.0 && !pending {
            view! { <EmptyState title=labels::COMPOSITION_UNAVAILABLE /> }.into_any()
        } else {
            view! {
                <div class="comp-body">
                    <donut::CompositionDonut rows=rows.clone() center />
                    <ul class="asset-compact-list comp-list" data-testid="asset-composition-list">
                        {rows
                            .into_iter()
                            .zip(entries)
                            .enumerate()
                            .map(|(index, (row, entry))| view! {
                                <CompositionListItem row index group basis accounts=entry.fund_accounts valuation=entry.valuation saved />
                            })
                            .collect_view()}
                    </ul>
                </div>
            }
                .into_any()
        }}
    }
}

fn row_amount(
    basis: CompositionBasis,
    group: CompositionGroup,
    value: Option<f64>,
    missing: Option<UnavailableKind>,
) -> impl IntoView {
    value
        .filter(|_| missing != Some(UnavailableKind::NoDividend))
        .map_or_else(
            || self::missing_primary_text(missing).into_any(),
            |value| {
                let text = match (basis, group) {
                    (CompositionBasis::Dividend, CompositionGroup::Holding) => {
                        format::format_whole_yen(value)
                    }
                    (CompositionBasis::Dividend, _) => {
                        format::format_rounded_total(format::f64_to_decimal(value))
                    }
                    (CompositionBasis::MarketValue, CompositionGroup::Holding) => {
                        balance_format::format_row_valuation_amount(format::f64_to_decimal(value))
                    }
                    (CompositionBasis::MarketValue, _) => {
                        balance_format::format_valuation_amount(format::f64_to_decimal(value))
                    }
                };
                view! { <Amount text /> }.into_any()
            },
        )
}

#[component]
fn CompositionListItem(
    row: CompositionRow,
    index: usize,
    group: CompositionGroup,
    basis: CompositionBasis,
    accounts: Vec<FundAccount>,
    valuation: Option<ValuationTotals>,
    saved: StoredValue<SavedAccounts>,
) -> impl IntoView {
    let amount = self::row_amount(basis, group, row.value, row.missing);
    let rate = self::rate_text(&row);
    let rate = if row.computable {
        view! { <Amount text=rate /> }.into_any()
    } else {
        rate.into_any()
    };
    let fill = row.color.class();
    let disclosure = (accounts.len() > 1).then(|| {
        let key = (row.name.clone(), row.sub.clone());
        let expanded = RwSignal::new(saved.with_value(|state| state.expanded.contains(&key)));
        let toggle = move || {
            expanded.update(bool::toggle);
            saved.update_value(|state| {
                if expanded.get_untracked() {
                    state.expanded.insert(key.clone());
                } else {
                    state.expanded.remove(&key);
                }
                state.save();
            });
        };
        (expanded, toggle)
    });
    let meta = match (&disclosure, valuation) {
        (Some((expanded, _)), _) => view! {
            <span class="comp-account-meta">
                <span>{row.sub}{labels::TAG_SEPARATOR}{labels::composition_accounts(accounts.len())}</span>
                <DisclosureHint expanded=*expanded />
            </span>
        }.into_any(),
        (None, Some(total)) => view! {
            <span class="whitespace-nowrap">
                {(!row.sub.is_empty()).then(|| view! { {row.sub}{labels::STOCK_META_SEPARATOR} })}
                {labels::VALUATION_PROFIT_LOSS}" "
                <PnlPair yen=total.profit
                    amount=balance_format::format_signed_valuation_amount(total.profit)
                    rate=total.profit_rate().map_or_default(|rate| balance_format::format_signed_valuation_rate(Some(rate), 1))
                />
            </span>
        }.into_any(),
        (None, None) => row.sub.into_any(),
    };
    let link_label = row.name.clone();
    let body = view! {
        <ListRow name=row.name primary=amount meta secondary=rate />
        <div class="comp-bar" aria-hidden="true">
            <span
                class=format!("comp-bar-fill {fill}")
                style:width=format!("{}%", row.percentage.min(100.0))
            />
        </div>
    };
    view! {
        <li class="list-row-item" data-testid="comp-row">
            {match (disclosure, row.href) {
                (Some((expanded, toggle)), _) => {
                    let id = format!("comp-accounts-{index}");
                    view! {
                        <DisclosureToggle style=DisclosureStyle::ListRow expanded controls=id.clone()
                            on_toggle=toggle>
                            {body}
                        </DisclosureToggle>
                        <div id=id hidden=move || !expanded.get() class="bg-surface">
                            {accounts.into_iter().map(|account| self::account_link(account, basis, saved)).collect_view()}
                        </div>
                    }.into_any()
                }
                (_, Some(href)) if valuation.is_some() => view! {
                    <div class="list-row-action relative">
                        <a href=href aria-label=link_label class="absolute inset-0"></a>
                        {body}
                    </div>
                }.into_any(),
                (_, Some(href)) => view! { <a href=href class="list-row-action">{body}</a> }.into_any(),
                _ => view! { <div class="list-row-action-static">{body}</div> }.into_any(),
            }}
        </li>
    }
}

fn account_link(
    account: FundAccount,
    basis: CompositionBasis,
    saved: StoredValue<SavedAccounts>,
) -> impl IntoView {
    let link = NodeRef::<leptos::html::A>::new();
    let href = account.href.clone();
    if href.is_some() && saved.with_value(|state| state.focused_href == href) {
        link.on_load(move |link| {
            focus::focus_without_scroll(&link);
            saved.update_value(|state| {
                state.focused_href = None;
                state.save();
            });
        });
    }
    let remember = move |_| {
        saved.update_value(|state| {
            state.focused_href.clone_from(&href);
            state.save();
        });
    };
    view! {
        <a href=account.href class="comp-account-link" node_ref=link on:click=remember>
            <crate::ui::badge::AccountBadge label=account.account />
            {self::row_amount(basis, CompositionGroup::Holding, account.value, account.missing)}
        </a>
    }
}

#[cfg(test)]
mod tests {
    use super::{basis_cells, missing_primary_text, rate_text};
    use crate::features::asset_balance::fund::{FundCourses, FundView};
    use crate::features::asset_balance::holdings::HoldingView;
    use crate::features::asset_balance::portfolio::CompositionBasis;
    use crate::features::asset_balance::view::{asset_columns, summary};
    use crate::features::asset_balance::{model, portfolio};
    use crate::features::dividend_per_share;
    use crate::features::dividend_per_share::DividendMaps;
    use crate::testing::asset_balance;
    use crate::ui::labels::UnavailableKind;
    use rust_decimal::Decimal;
    use rust_decimal_macros::dec;
    use std::collections::HashMap;

    fn holding(code: &str, current_price: Decimal) -> HoldingView {
        HoldingView {
            id: None,
            code: code.to_string(),
            name: "架空銘柄".to_string(),
            account: Some("特定".to_string()),
            shares: dec!(100),
            average_price: dec!(1000),
            purchase: dec!(100_000),
            current_price,
            day_change: None,
            price_as_of: Some("2026-10-20".to_string()),
        }
    }

    fn fund(name: &str) -> FundView {
        FundView {
            id: Some(format!("fund-{name}")),
            name: name.to_string(),
            account: "特定".to_string(),
            course: None,
            multiple_balances: false,
            shares: dec!(10000),
            average_purchase_price: dec!(10000),
            purchase: dec!(100_000),
            base_price: Some(dec!(11000)),
            base_price_day_change: None,
            base_price_month_change: None,
            market_value: Some(dec!(110_000)),
            profit_loss: Some(dec!(10000)),
            profit_loss_rate: None,
            total_return: None,
            price_as_of: Some("2026-10-20".to_string()),
            price_source: crate::api::dto::FundPriceSource::Api,
            is_nav_latest: true,
            expected_nav_date: None,
        }
    }

    fn maps_with(per_share: &[(&str, f64)], status: &[(&str, &str)]) -> DividendMaps {
        DividendMaps {
            per_share: per_share
                .iter()
                .map(|(code, value)| ((*code).to_string(), *value))
                .collect::<HashMap<_, _>>(),
            status: status
                .iter()
                .map(|(code, value)| ((*code).to_string(), (*value).to_string()))
                .collect::<HashMap<_, _>>(),
            responded: true,
            ..DividendMaps::default()
        }
    }

    #[test]
    fn unpriced_course_is_excluded_only_from_valuation() {
        let mut priced = asset_balance::fund_row("1200", "200", None);
        priced.dividends_course = Some("受取型".into());
        let mut missing = asset_balance::fund_row("0", "-1000", None);
        missing.fund_name.clone_from(&priced.fund_name);
        missing.dividends_course = Some("再投資型".into());
        missing.base_price = Decimal::ZERO;
        let rows = [missing, priced];
        let courses = FundCourses::new(&rows);
        let views = courses.views(&rows);
        let mut maps = maps_with(&[("1234", 2.4)], &[]);
        let key = dividend_per_share::fund_distribution_key(&views[0].name, "特定").unwrap();
        maps.fund_distributions.by_account.insert(key, dec!(160));

        let row = asset_columns::unified_from_fund(&views[0], &maps);
        let asset_columns::HoldingSource::Fund(view, annual) = row.source else {
            unreachable!()
        };
        assert_eq!(
            (view.base_price, row.market, row.profit),
            (None, None, None)
        );
        assert_eq!(annual, Err(UnavailableKind::Missing));
        assert!(matches!(
            asset_columns::unified_from_fund(&views[1], &maps).source,
            asset_columns::HoldingSource::Fund(_, Err(UnavailableKind::Missing))
        ));
        let totals = model::fund_summary(&[&rows[0], &rows[1]], None);
        assert_eq!(totals.market, Some(dec!(1200)));
        assert_eq!(totals.profit, Some(dec!(200)));
        assert_eq!(totals.profit_rate(), Some(20.0));
        let amount = courses.distributions(&rows, &maps).unwrap();
        assert_eq!(amount, dec!(160));
        assert_eq!(
            summary::fund_forecast(amount, totals.purchase),
            summary::DividendForecast::new(Some(160.0), Some(8.0))
        );
        assert_eq!(courses.distributions(&rows[1..], &maps), None);

        let market = basis_cells(&[], &views, CompositionBasis::MarketValue, &maps);
        assert_eq!(market, [(None, None), (Some(1200.0), None)]);
        let funds = portfolio::dividend_funds(&views);
        let stocks = [holding("1234", dec!(1000))];
        let cells = basis_cells(&stocks, &funds, CompositionBasis::Dividend, &maps);
        let values = cells.iter().map(|cell| cell.0).collect::<Vec<_>>();
        assert_eq!(values, [Some(240.0), Some(160.0)]);
        assert_eq!(
            portfolio::composition_percentages(&values),
            (400.0, vec![Some(60.0), Some(40.0)])
        );
    }

    #[test]
    fn renamed_fund_distribution_is_counted_once_in_composition() {
        let current = "架空成長投信(青空)";
        let mut old = asset_balance::fund_row("1200", "200", None);
        old.current_fund_name = Some(current.into());
        let mut new = asset_balance::fund_row("1500", "500", None);
        new.fund_name = current.into();
        let balances = [old, new];
        let rows = FundCourses::new(&balances).views(&balances);
        let mut maps = maps_with(&[], &[]);
        let key = dividend_per_share::fund_distribution_key(current, &rows[0].account).unwrap();
        maps.fund_distributions.by_account.insert(key, dec!(400));
        let funds = portfolio::dividend_funds(&rows);
        assert_eq!(funds.len(), 1);
        assert_eq!(funds[0].name, current);
        assert_eq!(
            basis_cells(&[], &funds, CompositionBasis::Dividend, &maps),
            [(Some(400.0), None)]
        );
    }

    #[test]
    fn zero_distribution_is_a_record_and_missing_is_not() {
        let funds = [fund("架空A"), fund("架空B")];
        let mut maps = maps_with(&[], &[]);
        let key =
            dividend_per_share::fund_distribution_key(&funds[0].name, &funds[0].account).unwrap();
        maps.fund_distributions
            .by_account
            .insert(key, Decimal::ZERO);
        let cells = basis_cells(&[], &funds, CompositionBasis::Dividend, &maps);
        assert_eq!(
            cells,
            [(Some(0.0), None), (None, Some(UnavailableKind::Missing))]
        );
        assert_eq!(funds[0].distribution(&maps), Ok(0.0));
        assert_eq!(funds[1].distribution(&maps), Err(UnavailableKind::Missing));
    }

    #[test]
    fn dividend_basis_counts_matching_distributions_once_across_courses_and_accounts() {
        let mut funds = [
            fund("架空投信"),
            fund("架空投信"),
            fund("架空投信"),
            fund("架空投信"),
        ];
        funds[0].course = Some("再投資型".into());
        funds[1].course = Some("受取型".into());
        funds[2].account = "一般".into();
        funds[3].account = "旧NISA".into();
        let mut maps = DividendMaps {
            responded: true,
            ..DividendMaps::default()
        };
        for (account, amount) in [("特定・一般", 1500), ("一般", 500), ("NISA", 3000)] {
            let key = dividend_per_share::fund_distribution_key("架空投信", account).unwrap();
            maps.fund_distributions
                .by_account
                .insert(key, amount.into());
        }
        let cells = basis_cells(&[], &funds, CompositionBasis::Dividend, &maps);
        assert_eq!(cells.iter().filter_map(|cell| cell.0).sum::<f64>(), 2000.0);
        assert_eq!(cells[3], (None, Some(UnavailableKind::Missing)));
    }

    #[test]
    fn dividend_basis_distinguishes_fund_and_stock_reasons() {
        let views = vec![
            holding("9904", dec!(2600)),
            holding("9914", dec!(2600)),
            holding("9920", dec!(2600)),
            holding("9921", dec!(2600)),
            holding("9922", dec!(2600)),
        ];
        let funds = vec![fund("A")];
        // 9904 は値あり、9914 は取得失敗、9920 は取得中、9921 は無配
        let maps = DividendMaps {
            per_share: [("9904".to_string(), 90.0), ("9921".to_string(), 0.0)]
                .into_iter()
                .collect(),
            status: [
                ("9914".to_string(), "error".to_string()),
                ("9920".to_string(), "pending".to_string()),
                ("9921".to_string(), "zero".to_string()),
                ("9922".to_string(), "unknown".to_string()),
            ]
            .into_iter()
            .collect(),
            responded: true,
            ..DividendMaps::default()
        };
        let cells = basis_cells(&views, &funds, CompositionBasis::Dividend, &maps);
        assert_eq!(cells.len(), 6);
        assert!(cells[0].0.is_some());
        assert_eq!(cells[0].1, None);
        assert_eq!(cells[1], (None, Some(UnavailableKind::Unavailable)));
        assert_eq!(cells[2], (None, Some(UnavailableKind::Pending)));
        assert_eq!(cells[3], (Some(0.0), Some(UnavailableKind::NoDividend)));
        assert_eq!(cells[4], (None, Some(UnavailableKind::Missing)));
        assert_eq!(cells[5], (None, Some(UnavailableKind::Missing)));
        assert_eq!(
            missing_primary_text(Some(UnavailableKind::NoDividend)),
            "無配"
        );
        assert_eq!(
            missing_primary_text(Some(UnavailableKind::OutOfScope)),
            crate::ui::labels::MISSING
        );
    }

    #[test]
    fn no_dividend_rate_requires_a_positive_total() {
        use crate::ui::{format, labels};

        let views = [holding("9904", dec!(1000)), holding("9914", dec!(1000))];
        let sources = portfolio::composition_sources(&views, &[]);
        let group = portfolio::CompositionGroup::Holding;
        for (maps, expected) in [
            (
                maps_with(&[], &[("9904", "zero"), ("9914", "pending")]),
                labels::MISSING.to_string(),
            ),
            (
                maps_with(&[("9914", 10.0)], &[("9904", "zero"), ("9914", "ok")]),
                format::format_composition_rate(0.0),
            ),
        ] {
            let (values, causes): (Vec<_>, Vec<_>) =
                basis_cells(&views, &[], CompositionBasis::Dividend, &maps)
                    .into_iter()
                    .unzip();
            let entries =
                portfolio::composition_entries_with_causes(&sources, group, &values, &causes);
            let amounts = entries.iter().map(|entry| entry.value).collect::<Vec<_>>();
            let (_, rates) = portfolio::composition_percentages(&amounts);
            let rows = portfolio::composition_rows(group, &entries, &rates);
            let row = rows.iter().find(|row| row.sub == "9904").unwrap();
            assert_eq!(missing_primary_text(row.missing), labels::NO_DIVIDEND);
            assert_eq!(rate_text(row), expected);
        }
    }

    #[test]
    fn stock_yen_rounding_matches_list_search_and_composition() {
        let views = [("9911", dec!(3)), ("9912", dec!(5))].map(|(code, shares)| {
            let mut view = holding(code, dec!(100.5));
            view.shares = shares;
            view.purchase = shares * dec!(100);
            view.day_change = Some(dec!(10));
            view
        });
        let maps = DividendMaps::default();
        let groups = crate::features::asset_balance::group_holdings_by_code(&views);
        for (view, group) in views.iter().zip(groups) {
            let row = asset_columns::unified_from_stock(view, &maps);
            let lookup = group.valuation();
            assert_eq!(row.rate, lookup.profit_loss.rate);
            let market = if view.code == "9911" {
                dec!(302)
            } else {
                dec!(503)
            };
            assert_eq!(
                row.rate,
                model::profit_rate(market - view.purchase, view.purchase)
            );
            let daily = asset_columns::unified_day_change_rate(&row);
            assert_eq!(
                daily,
                crate::ui::summary::daily_rate(Some(market), Some(dec!(10) * view.shares))
            );
        }
        let cells = basis_cells(&views, &[], CompositionBasis::MarketValue, &maps);
        let values = cells.iter().map(|cell| cell.0).collect::<Vec<_>>();
        let (total, rates) = portfolio::composition_percentages(&values);
        assert_eq!(total, 805.0);
        assert_eq!(rates, model::chart_percentages(&[302.0, 503.0]));
    }

    #[test]
    fn market_basis_skips_unpriced_holdings() {
        let views = vec![holding("9904", dec!(2600)), holding("9914", dec!(0))];
        let mut missing = fund("未公表");
        missing.base_price = None;
        missing.market_value = None;
        let cells = basis_cells(
            &views,
            &[missing],
            CompositionBasis::MarketValue,
            &maps_with(&[], &[]),
        );
        assert!(cells[0].0.is_some());
        assert_eq!(cells[0].1, None);
        assert_eq!(cells[1], (None, None));
        assert_eq!(cells[2], (None, None));
    }

    #[test]
    fn dividend_basis_shows_pending_before_first_response() {
        let views = vec![holding("9904", dec!(2600))];
        let funds = vec![fund("A")];
        let cells = basis_cells(
            &views,
            &funds,
            CompositionBasis::Dividend,
            &DividendMaps::default(),
        );
        assert_eq!(cells[0], (None, Some(UnavailableKind::Pending)));
        assert_eq!(cells[1], (None, Some(UnavailableKind::Pending)));
    }
}
