mod all_list;
mod all_tab;
mod asset_columns;
mod asset_table;
mod composition_page;
mod day_change;
mod detail_row;
mod fund_detail_page;
mod fund_tab;
mod fund_table;
mod holding_detail_page;
mod holdings_list;
mod kind_tabs;
mod main_content;
mod search_bar;
mod sort_header;
mod stock_tab;
mod summary;
mod tab_frame;
mod total;

#[cfg(test)]
#[path = "view/tests/suite.rs"]
mod tests;

pub use composition_page::AssetBalanceCompositionPage;
pub(crate) use detail_row::{DetailRow, detail_hint};
pub use fund_detail_page::AssetFundHoldingPage;
pub(crate) use holding_detail_page::AssetBalanceHoldingPage;
pub(crate) use kind_tabs::AssetKindTabs;
pub(crate) use search_bar::{AssetSearchControls, ListSort};
pub(crate) use sort_header::column_header;

use crate::features::asset_balance::fund;
use crate::features::asset_balance::fund::{AssetKind, AssetSearch, FundSortKey};
use crate::features::asset_balance::portfolio::{SortKey, SortOrder, SortTarget};
use crate::features::asset_balance::store;
use crate::features::asset_balance::store::{
    BalanceKind, BalancePage, BalanceSlot, DataOps, Holdings, LoadedRows, LoadedSlotValue,
};
use crate::features::dividend_per_share::DividendMaps;
use crate::session;
use crate::session::{Generation, SessionStore};
use crate::ui::asset_balance::{
    AssetWorkspaceError, AssetWorkspacePartialError, AssetWorkspaceWarning,
};
use crate::ui::labels;
use crate::ui::page_frame::PageFrame;
use crate::ui::page_skeleton::SkeletonTabs;
use crate::ui::state::{ListLoadError, ListSkeleton, ListSkeletonVariant};
use crate::ui::underline_tabs::{self, SwipeArea, SwipeSlide};
use leptos::prelude::*;
use main_content::AssetBalanceMainContent;

/// タブごとの表示に要るもの。指で引いた先の面も同じ値で描く
#[derive(Clone, Copy)]
struct KindContent {
    session: SessionStore,
    state: AssetBalanceState,
    counts: [RwSignal<(usize, usize)>; 3],
    kinds: [RwSignal<AssetKind>; 3],
    merged_selection: all_list::MergedSelection,
}

impl KindContent {
    fn new(session: SessionStore, state: &AssetBalanceState) -> Self {
        Self {
            session,
            state: *state,
            merged_selection: RwSignal::new(None),
            counts: std::array::from_fn(|_| RwSignal::new((0usize, 0usize))),
            kinds: std::array::from_fn(|index| RwSignal::new(AssetKind::ALL[index])),
        }
    }

    fn render(self, kind: AssetKind) -> AnyView {
        let generation = self.session.generation.get();
        let state = self.state;
        let list_error = state
            .holdings
            .balances
            .with(|slot| store::list_error(generation, slot));
        let fund_error = state
            .holdings
            .funds
            .with(|slot| store::list_error(generation, slot));
        if let Some(message) = list_error.or(fund_error) {
            let session = self.session;
            let reload = move || {
                state.reload_stocks(session);
                state.reload_funds(session);
            };
            return view! { <ListLoadError message=message on_retry=reload /> }.into_any();
        }
        let resolved = state
            .holdings
            .balances
            .with(|slot| store::resolve_asset_balance(generation, slot));
        let resolved_fund = state
            .holdings
            .funds
            .with(|slot| store::resolve_fund_balance(generation, slot));
        let index = AssetKind::ALL
            .iter()
            .position(|item| *item == kind)
            .unwrap_or(0);
        match (resolved, resolved_fund) {
            (None, _) | (_, None) => {
                view! { <ListSkeleton variant=ListSkeletonVariant::Cards /> }.into_any()
            }
            (Some(resolved), Some(resolved_fund)) => view! {
                <AssetBalanceMainContent
                    merged_selection=self.merged_selection
                    stock_rows=resolved.rows
                    fallback_totals=resolved.fallback_totals
                    fund_resolved=resolved_fund
                    search=state.search
                    search_count=self.counts[index]
                    sort_key=state.sort_key
                    sort_order=state.sort_order
                    all_sort_key=state.all_sort_key
                    all_sort_order=state.all_sort_order
                    fund_sort_key=state.fund_sort_key
                    fund_sort_order=state.fund_sort_order
                    kind=self.kinds[index]
                    dividends=state.holdings.dividends
                />
            }
            .into_any(),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct AssetBalanceState {
    holdings: Holdings,
    search: RwSignal<AssetSearch>,
    sort_key: RwSignal<SortKey>,
    sort_order: RwSignal<SortOrder>,
    all_sort_key: RwSignal<FundSortKey>,
    all_sort_order: RwSignal<SortOrder>,
    fund_sort_key: RwSignal<FundSortKey>,
    fund_sort_order: RwSignal<SortOrder>,
    pub(crate) kind: RwSignal<AssetKind>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedView {
    search: AssetSearch,
    stock: (SortKey, SortOrder),
    all: (FundSortKey, SortOrder),
    fund: (FundSortKey, SortOrder),
}

impl AssetBalanceState {
    fn track_view(self) {
        if let Some(saved) = crate::app::restore_list_view::<SavedView>() {
            self.search.set(saved.search);
            self.sort_key.set(saved.stock.0);
            self.sort_order.set(saved.stock.1);
            self.all_sort_key.set(saved.all.0);
            self.all_sort_order.set(saved.all.1);
            self.fund_sort_key.set(saved.fund.0);
            self.fund_sort_order.set(saved.fund.1);
        }
        crate::app::track_list_view(move || SavedView {
            search: self.search.get(),
            stock: (self.sort_key.get(), self.sort_order.get()),
            all: (self.all_sort_key.get(), self.all_sort_order.get()),
            fund: (self.fund_sort_key.get(), self.fund_sort_order.get()),
        });
    }

    pub(crate) const fn balances(&self) -> RwSignal<BalanceSlot> {
        self.holdings.balances
    }

    pub(crate) const fn dividends(&self) -> RwSignal<DividendMaps> {
        self.holdings.dividends
    }

    pub(crate) fn refresh_error(&self) -> Option<String> {
        self.holdings.data_ops.with(DataOps::refresh_error)
    }

    /// 国内株式の一覧を空にしてから読み込む
    pub(crate) fn reload_stocks(&self, session: SessionStore) {
        if session.user.get_untracked().is_some() {
            self.holdings.balances.set(None);
        }
    }

    /// 投資信託の一覧を空にしてから読み込む
    fn reload_funds(&self, session: SessionStore) {
        if session.user.get_untracked().is_some() {
            self.holdings.funds.set(None);
        }
    }
}

pub(crate) fn use_asset_balance_state(
    session: SessionStore,
    page: BalancePage,
) -> AssetBalanceState {
    let states = use_context::<crate::app::PageStates>().unwrap_or_default();
    let holdings = crate::app::page_state(states.holdings, Holdings::default);
    let first = states.asset_balance.with_untracked(Option::is_none);
    let state = crate::app::page_state(states.asset_balance, || {
        self::build_asset_balance_state(session, holdings)
    });
    holdings.on_visit(session, if first { BalancePage::Assets } else { page });
    state
}

fn build_asset_balance_state(session: SessionStore, holdings: Holdings) -> AssetBalanceState {
    let search = RwSignal::new(AssetSearch::default());
    let reset_search = search;
    let configured_sort = crate::settings::try_use_settings().asset_sort;
    let sort_key = RwSignal::new(SortKey::MarketValue);
    let sort_order = RwSignal::new(SortOrder::Desc);
    let all_sort_key = RwSignal::new(FundSortKey::MarketValue);
    let all_sort_order = RwSignal::new(SortOrder::Desc);
    let fund_sort_key = RwSignal::new(FundSortKey::MarketValue);
    let fund_sort_order = RwSignal::new(SortOrder::Desc);
    let apply_sort = move |sort: crate::settings::AssetSort| {
        sort_key.set(sort.key);
        sort_order.set(sort.order);
        let common_key = match sort.key {
            SortKey::MarketValue => FundSortKey::MarketValue,
            SortKey::ProfitLoss => FundSortKey::ProfitLoss,
            SortKey::Dividend | SortKey::Yield => return,
        };
        all_sort_key.set(common_key);
        all_sort_order.set(sort.order);
        fund_sort_key.set(common_key);
        fund_sort_order.set(sort.order);
    };
    apply_sort(configured_sort.get_untracked());
    Effect::watch(
        move || configured_sort.get(),
        move |sort, _, _| apply_sort(*sort),
        false,
    );
    let kind = RwSignal::new(AssetKind::All);
    let state = AssetBalanceState {
        holdings,
        search,
        sort_key,
        sort_order,
        all_sort_key,
        all_sort_order,
        fund_sort_key,
        fund_sort_order,
        kind,
    };
    Effect::new(move |_| {
        if session.user.get().is_none() {
            reset_search.set(AssetSearch::default());
            all_sort_key.set(FundSortKey::MarketValue);
            all_sort_order.set(SortOrder::Desc);
            fund_sort_key.set(FundSortKey::MarketValue);
            fund_sort_order.set(SortOrder::Desc);
            apply_sort(configured_sort.get_untracked());
        }
    });
    state
}

fn current_list<T, S>(
    slot: &LoadedSlotValue<T, S>,
    generation: Generation,
) -> Option<&LoadedRows<T, S>> {
    slot.as_ref()
        .filter(|(cached, _)| *cached == generation)
        .and_then(|(_, result)| result.as_ref().ok())
}

fn select_kind(state: AssetBalanceState, kind: AssetKind) {
    if state.kind.get_untracked() == kind {
        return;
    }
    state.search.update(|search| {
        if kind != AssetKind::Fund {
            search.courses.clear();
        }
    });
    state.kind.set(kind);
}

/// 本文の上に出す知らせ。それぞれ別々に更新する
#[component]
fn AssetWorkspaceNotices(session: SessionStore, state: AssetBalanceState) -> impl IntoView {
    view! {
        {move || {
            state.refresh_error()
                .map(|message| {
                    view! { <AssetWorkspaceError message=message /> }
                })
        }}
        {move || {
            state.holdings
                .data_ops
                .with(|ops| ops.dividend_failed)
                .then(|| {
                    view! { <AssetWorkspacePartialError /> }
                })
        }}
        {move || {
            let generation = session.generation.get();
            state.holdings
                .balances
                .with(|slot| store::resolve_asset_balance(generation, slot))
                .and_then(|view| view.warning)
                .map(|message| {
                    view! {
                        <AssetWorkspaceWarning message=message testid="truncated-list-warning" />
                    }
                })
        }}
        {move || {
            let generation = session.generation.get();
            state.holdings
                .funds
                .with(|slot| store::resolve_fund_balance(generation, slot))
                .and_then(|view| view.warning)
                .map(|message| {
                    view! {
                        <AssetWorkspaceWarning message=message testid="fund-truncated-list-warning" />
                    }
                })
        }}
    }
}

fn available_accounts(
    holdings: Holdings,
    kind: AssetKind,
    generation: Generation,
) -> Option<Vec<String>> {
    let ops = holdings.data_ops.read();
    let mut accounts = Vec::new();
    if kind != AssetKind::Fund {
        if ops.is_fetching(BalanceKind::Stock) {
            return None;
        }
        let stocks = holdings.balances.read();
        accounts.extend(super::search::stock_accounts(
            &current_list(&stocks, generation)?.rows,
        ));
    }
    if kind != AssetKind::Stock {
        if ops.is_fetching(BalanceKind::Fund) {
            return None;
        }
        let funds = holdings.funds.read();
        accounts.extend(fund::fund_accounts(&current_list(&funds, generation)?.rows));
    }
    Some(accounts)
}

fn track_accounts(state: AssetBalanceState, session: SessionStore) {
    Effect::new(move |_| {
        let kind = state.kind.get();
        let generation = session.generation.get();
        if let Some(options) = available_accounts(state.holdings, kind, generation) {
            crate::ui::search_controls::retain_accounts(
                state.search,
                |s| &mut s.accounts,
                &options,
            );
        }
    });
}

#[component]
pub fn AssetBalancePage() -> impl IntoView {
    let session = session::use_session();
    let state = self::use_asset_balance_state(session, BalancePage::Assets);
    let holdings = state.holdings;
    select_kind(state, AssetKind::url_kind().unwrap_or_default());
    state.track_view();
    track_accounts(state, session);
    let busy = move || {
        !session.loaded.get()
            || holdings.data_ops.with(|ops| !ops.inflight.is_empty())
            || (session.user.get().is_some()
                && !holdings
                    .balances
                    .with(|slot| store::has_current_balances(slot, session.generation.get())))
    };
    let tab_counts = Memo::new(move |_| {
        let generation = session.generation.get();
        let stock = holdings
            .balances
            .with(|slot| current_list(slot, generation).map(|list| list.total));
        let fund = holdings
            .funds
            .with(|slot| current_list(slot, generation).map(|list| list.total));
        fund::tab_totals(stock, fund)
    });
    let pick = Callback::new(move |kind: AssetKind| {
        select_kind(state, kind);
        crate::app::replace_url(&crate::urls::asset_balance_tab_href(kind.value()));
    });
    let (motion, current_tab, on_select) =
        underline_tabs::tab_swipe(&AssetKind::ALL, state.kind.into(), pick, move || {
            let sort = match state.kind.get() {
                AssetKind::Stock => (state.sort_key.get().value(), state.sort_order.get()),
                AssetKind::Fund => (
                    state.fund_sort_key.get().value(),
                    state.fund_sort_order.get(),
                ),
                AssetKind::All => (state.all_sort_key.get().value(), state.all_sort_order.get()),
            };
            (state.search.get(), sort)
        });
    let content = KindContent::new(session, &state);
    // 帯は面の外に1つだけ置く(全タブで同じ部品・同じ押せる高さ)
    let tabs: Children = Box::new(move || {
        view! {
            <SkeletonTabs>
                <AssetKindTabs kind=state.kind on_select motion=motion counts=tab_counts suffix="-mobile" />
            </SkeletonTabs>
        }
        .into_any()
    });
    view! {
        <PageFrame title=labels::ASSET_BALANCE_TITLE menu_page=true full_bleed=true>
        <div
            class="flex flex-1 flex-col min-h-0 lg:flex-none"
            data-testid="assetbalance-workspace"
            aria-busy=move || if busy() { "true" } else { "false" }
        >
            <div class="content-gutter no-print max-lg:hidden">
                <SkeletonTabs>
                    <AssetKindTabs kind=state.kind on_select motion=motion counts=tab_counts />
                </SkeletonTabs>
            </div>
            {/* 本文: スクロール可能。スマホ幅では横スワイプでタブを切り替える */}
            <SwipeArea
                testid="assetbalance-main-stage"
                count=Signal::derive(move || AssetKind::ALL.len())
                current=current_tab
                on_select=on_select
                motion=motion
                tabs=tabs
            >
                <AssetWorkspaceNotices session=session state=state />
                {AssetKind::ALL
                    .iter()
                    .enumerate()
                    .map(|(index, kind)| {
                        let kind = *kind;
                        view! {
                            <SwipeSlide index=index current=current_tab motion=motion>
                                {move || content.render(kind)}
                            </SwipeSlide>
                        }
                    })
                    .collect_view()}
            </SwipeArea>
        </div>
        </PageFrame>
    }
}
