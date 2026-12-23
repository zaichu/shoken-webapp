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

#[cfg(test)]
#[path = "view/tests/suite.rs"]
mod tests;

pub use composition_page::AssetBalanceCompositionPage;
pub use fund_detail_page::AssetFundHoldingPage;
pub use holding_detail_page::AssetBalanceHoldingPage;

use crate::features::asset_balance::fund;
use crate::features::asset_balance::fund::{AssetKind, AssetSearch, FundSortKey};
use crate::features::asset_balance::lookup::AssetBalanceLookupStore;
use crate::features::asset_balance::portfolio::{SortKey, SortOrder};
use crate::features::asset_balance::store;
use crate::features::asset_balance::store::csv;
use crate::features::asset_balance::store::csv::AssetBalanceCsvStore;
use crate::features::asset_balance::store::{BalanceSlot, DataOps, FundSlot};
use crate::features::dividend_per_share::DividendMaps;
use crate::session;
use crate::session::SessionStore;
use crate::ui::asset_balance::{
    AssetPageLinks, AssetWorkspaceError, AssetWorkspacePartialError, AssetWorkspaceWarning,
};
use crate::ui::labels;
use crate::ui::page_frame::PageFrame;
use crate::ui::page_skeleton::SkeletonTabs;
use crate::ui::state::{ListLoadError, ListSkeleton, ListSkeletonVariant};
use crate::ui::underline_tabs::{self, SwipeArea, SwipeSlide};
use kind_tabs::AssetKindTabs;
use leptos::prelude::*;
use main_content::AssetBalanceMainContent;

/// タブごとの表示に要るもの。指で引いた先の面も同じ値で描く
#[derive(Clone, Copy)]
struct KindContent {
    session: SessionStore,
    balances: RwSignal<BalanceSlot>,
    funds: RwSignal<FundSlot>,
    search: RwSignal<AssetSearch>,
    counts: [RwSignal<(usize, usize)>; 3],
    kinds: [RwSignal<AssetKind>; 3],
    sort_key: RwSignal<SortKey>,
    sort_order: RwSignal<SortOrder>,
    fund_sort_key: RwSignal<FundSortKey>,
    fund_sort_order: RwSignal<SortOrder>,
    dividends: RwSignal<DividendMaps>,
    lookup: RwSignal<AssetBalanceLookupStore>,
    data_ops: RwSignal<DataOps>,
}

impl KindContent {
    fn reload(self) {
        if self.session.user.get_untracked().is_none() {
            return;
        }
        self.balances.set(None);
        store::load_asset_balances(
            self.session,
            self.session.generation.get_untracked(),
            self.balances,
            self.dividends,
            self.lookup,
            self.data_ops,
        );
        self.funds.set(None);
        store::load_fund_balances(
            self.session,
            self.session.generation.get_untracked(),
            self.funds,
            self.data_ops,
        );
    }

    fn render(self, kind: AssetKind) -> AnyView {
        let generation = self.session.generation.get();
        let list_error = self.balances.with(|slot| match slot {
            Some((cached, Err(message))) if *cached == generation => Some(message.clone()),
            _ => None,
        });
        let resolved = self
            .balances
            .with(|slot| csv::resolve_asset_balance(generation, slot));
        let resolved_fund = self
            .funds
            .with(|slot| csv::resolve_fund_balance(generation, slot));
        let index = AssetKind::ALL
            .iter()
            .position(|item| *item == kind)
            .unwrap_or(0);
        match (resolved, resolved_fund, list_error) {
            (None, _, _) | (_, None, _) => {
                view! { <ListSkeleton variant=ListSkeletonVariant::Cards /> }.into_any()
            }
            (Some(_), _, Some(message)) => {
                let this = self;
                view! { <ListLoadError message=message on_retry=move || this.reload() /> }
                    .into_any()
            }
            (Some(resolved), Some(resolved_fund), None) => view! {
                <AssetBalanceMainContent
                    stock_rows=resolved.rows
                    fallback_totals=resolved.fallback_totals
                    fund_resolved=resolved_fund
                    search=self.search
                    search_count=self.counts[index]
                    sort_key=self.sort_key
                    sort_order=self.sort_order
                    fund_sort_key=self.fund_sort_key
                    fund_sort_order=self.fund_sort_order
                    kind=self.kinds[index]
                    dividends=self.dividends
                    lookup=self.lookup
                    generation=generation
                />
            }
            .into_any(),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct AssetBalanceState {
    balances: RwSignal<BalanceSlot>,
    funds: RwSignal<FundSlot>,
    dividends: RwSignal<DividendMaps>,
    lookup: RwSignal<AssetBalanceLookupStore>,
    search: RwSignal<AssetSearch>,
    sort_key: RwSignal<SortKey>,
    sort_order: RwSignal<SortOrder>,
    fund_sort_key: RwSignal<FundSortKey>,
    fund_sort_order: RwSignal<SortOrder>,
    pub(crate) kind: RwSignal<AssetKind>,
    data_ops: RwSignal<DataOps>,
    pub(crate) csv: AssetBalanceCsvStore,
}

impl AssetBalanceState {
    /// 銘柄画面が保有情報を出すときに使う。取得の仕組みは増やさず、
    /// この状態と `load_asset_balances` をそのまま再利用する
    pub(crate) const fn balances(&self) -> RwSignal<BalanceSlot> {
        self.balances
    }

    pub(crate) const fn dividends(&self) -> RwSignal<DividendMaps> {
        self.dividends
    }

    pub(crate) const fn lookup(&self) -> RwSignal<AssetBalanceLookupStore> {
        self.lookup
    }

    pub(crate) const fn data_ops(&self) -> RwSignal<DataOps> {
        self.data_ops
    }

    /// CSV 最新取得など画面の保存操作を通らない取り込みのあと、保存済み一覧を取り直す
    pub(crate) fn reload_lists(&self, session: SessionStore, stock: bool, fund: bool) {
        if session.user.get_untracked().is_none() {
            return;
        }
        let generation = session.generation.get_untracked();
        if stock {
            store::load_asset_balances(
                session,
                generation,
                self.balances,
                self.dividends,
                self.lookup,
                self.data_ops,
            );
        }
        if fund {
            store::load_fund_balances(session, generation, self.funds, self.data_ops);
        }
    }
}

pub(crate) fn use_asset_balance_state(session: SessionStore) -> AssetBalanceState {
    #[cfg(test)]
    {
        // テストでは呼び出しごとに新しい状態を返して独立性を保つ
        build_asset_balance_state(session)
    }
    #[cfg(not(test))]
    {
        // ページ遷移でビューを作り直しても取得済みデータを失わないよう、App コンテキストのスロットに保持する
        let states = use_context::<crate::app::PageStates>().unwrap_or_default();
        crate::app::page_state(states.asset_balance, || build_asset_balance_state(session))
    }
}

fn build_asset_balance_state(session: SessionStore) -> AssetBalanceState {
    let balances: RwSignal<BalanceSlot> = RwSignal::new(None);
    let funds: RwSignal<FundSlot> = RwSignal::new(None);
    let dividends: RwSignal<DividendMaps> = RwSignal::new(DividendMaps::default());
    let lookup = RwSignal::new(AssetBalanceLookupStore::new());
    let search = RwSignal::new(AssetSearch::default());
    let reset_search = search;
    let sort_key = RwSignal::new(SortKey::MarketValue);
    let sort_order = RwSignal::new(SortOrder::Desc);
    // 初期の並び順は設定から。設定が変わったら並び順に反映する(ユーザーの手動選択は設定変更まで保持)
    let configured_sort = crate::settings::try_use_settings().asset_sort;
    Effect::new(move |_| {
        let sort = configured_sort.get();
        sort_key.set(sort.key);
        sort_order.set(sort.order);
    });
    let fund_sort_key = RwSignal::new(FundSortKey::MarketValue);
    let fund_sort_order = RwSignal::new(SortOrder::Desc);
    let kind = RwSignal::new(AssetKind::All);
    let data_ops: RwSignal<DataOps> = RwSignal::new(DataOps::default());
    let csv_store =
        AssetBalanceCsvStore::new(session, balances, funds, dividends, lookup, data_ops);
    Effect::new(move |_| {
        let generation = session.generation.get();
        if session.user.get().is_none() {
            lookup.update(super::lookup::AssetBalanceLookupStore::clear);
            balances.set(None);
            funds.set(None);
            dividends.set(DividendMaps::default());
            data_ops.update(DataOps::reset);
            reset_search.set(AssetSearch::default());
            return;
        }
        lookup.update(|store| store.clear_if_stale(generation));
        if !store::has_current_balances(&balances.get_untracked(), generation) {
            store::load_asset_balances(session, generation, balances, dividends, lookup, data_ops);
        }
        if !matches!(funds.get_untracked(), Some((cached, _)) if cached == generation) {
            store::load_fund_balances(session, generation, funds, data_ops);
        }
    });
    AssetBalanceState {
        balances,
        funds,
        dividends,
        lookup,
        search,
        sort_key,
        sort_order,
        fund_sort_key,
        fund_sort_order,
        kind,
        data_ops,
        csv: csv_store,
    }
}

#[component]
#[expect(
    clippy::too_many_lines,
    reason = "splitting the function is handled separately"
)]
pub fn AssetBalancePage() -> impl IntoView {
    let session = session::use_session();
    let busy_session = session;
    let rail_session = session;
    let state = use_asset_balance_state(session);
    // URL の `?tab=` が有効なら既定(すべて)より優先する(再読み込み・共有・戻る/進む用)。
    // URL 指定でタブが変わるときは通常の切替と同じく選択条件だけ消す
    if let Some(kind) = fund::AssetKind::url_kind() {
        if state.kind.get_untracked() != kind {
            state
                .search
                .update(|search| *search = fund::text_only_search(search));
        }
        state.kind.set(kind);
    } else if state.kind.get_untracked() != AssetKind::All {
        // URL にタブが無いときは既定(すべて)に戻し、表示と URL を一致させる
        state
            .search
            .update(|search| *search = fund::text_only_search(search));
        state.kind.set(AssetKind::All);
    }
    let balances = state.balances;
    let funds = state.funds;
    let dividends = state.dividends;
    let lookup = state.lookup;
    let search = state.search;
    let data_ops = state.data_ops;
    let busy_ops = data_ops;
    let tab_counts = Memo::new(move |_| {
        let generation = session.generation.get();
        let stock = balances.with(|slot| {
            slot.as_ref()
                .filter(|(cached, _)| *cached == generation)
                .and_then(|(_, result)| result.as_ref().ok())
                .map(|loaded| loaded.total)
        });
        let fund = funds.with(|slot| {
            slot.as_ref()
                .filter(|(cached, _)| *cached == generation)
                .and_then(|(_, result)| result.as_ref().ok())
                .map(|loaded| loaded.total)
        });
        fund::tab_totals(stock, fund)
    });
    let (motion, current_tab, on_select) = underline_tabs::tab_swipe(
        &AssetKind::ALL,
        state.kind.into(),
        Callback::new(move |kind: AssetKind| {
            state.kind.set(kind);
            kind.sync_kind_url();
        }),
    );
    let content = KindContent {
        session,
        balances,
        funds,
        search,
        counts: std::array::from_fn(|_| RwSignal::new((0usize, 0usize))),
        kinds: std::array::from_fn(|index| RwSignal::new(AssetKind::ALL[index])),
        sort_key: state.sort_key,
        sort_order: state.sort_order,
        fund_sort_key: state.fund_sort_key,
        fund_sort_order: state.fund_sort_order,
        dividends,
        lookup,
        data_ops,
    };
    // 口座・コースの選択肢はタブごとに語彙が違うため、切替時は選択条件だけ消す
    // (テキストは全タブ共通で引き継ぐ)
    let prev_kind = RwSignal::new(state.kind.get_untracked());
    Effect::new(move |_| {
        let next = state.kind.get();
        if prev_kind.get_untracked() == next {
            return;
        }
        prev_kind.set(next);
        search.update(|search| *search = fund::text_only_search(search));
    });
    // タブ行をページレベルで描く
    if session.user.get_untracked().is_some()
        && store::has_current_balances(
            &balances.get_untracked(),
            session.generation.get_untracked(),
        )
        && !data_ops.with_untracked(super::store::DataOps::list_fetch_in_flight)
    {
        store::load_asset_balances(
            session,
            session.generation.get_untracked(),
            balances,
            dividends,
            lookup,
            data_ops,
        );
        store::load_fund_balances(session, session.generation.get_untracked(), funds, data_ops);
    }
    // 帯は面の外に1つだけ置く(全タブで同じ部品・同じ押せる高さ)
    let tabs: Children = Box::new(move || {
        view! {
            <SkeletonTabs>
                <AssetKindTabs kind=state.kind motion=motion counts=tab_counts suffix="-mobile" />
            </SkeletonTabs>
        }
        .into_any()
    });
    let csv_link: Children = Box::new(move || {
        view! {
            <AssetPageLinks>
                <a class="page-secondary-link-sm max-lg:hidden" href="/assetbalance/composition">{labels::COMPOSITION_VIEW_LINK}</a>
                <a class="page-secondary-link-sm max-lg:hidden" href="/csv">{labels::CSV_MANAGE_TITLE}</a>
            </AssetPageLinks>
        }
        .into_any()
    });
    view! {
        <PageFrame title=labels::ASSET_BALANCE_TITLE full_bleed=true links=csv_link>
        <div
            class="flex flex-1 flex-col min-h-0 lg:flex-none"
            data-testid="assetbalance-workspace"
            aria-busy=move || {
                if !busy_session.loaded.get()
                    || busy_ops.with(|ops| !ops.inflight.is_empty())
                    || (busy_session.user.get().is_some()
                        && balances
                            .get()
                            .is_none_or(|(cached, _)| cached != busy_session.generation.get())) {
                    "true"
                } else {
                    "false"
                }
            }
        >
            <div class="content-gutter no-print max-lg:hidden">
                <SkeletonTabs>
                    <AssetKindTabs kind=state.kind motion=motion counts=tab_counts />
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
                {move || {
                    data_ops
                        .with(|ops| ops.refresh_error.clone())
                        .map(|message| {
                            view! { <AssetWorkspaceError message=message /> }
                        })
                }}
                {move || {
                    data_ops
                        .with(|ops| ops.dividend_failed)
                        .then(|| {
                            view! { <AssetWorkspacePartialError /> }
                        })
                }}
                {move || {
                    let generation = rail_session.generation.get();
                    balances
                        .with(|slot| csv::resolve_asset_balance(generation, slot))
                        .and_then(|view| view.warning)
                        .map(|message| {
                        view! {
                            <AssetWorkspaceWarning
                                message=message
                                testid="truncated-list-warning"
                            />
                        }
                    })
                }}
                {move || {
                    let generation = rail_session.generation.get();
                    funds
                        .with(|slot| csv::resolve_fund_balance(generation, slot))
                        .and_then(|view| view.warning)
                        .map(|message| {
                        view! {
                            <AssetWorkspaceWarning
                                message=message
                                testid="fund-truncated-list-warning"
                            />
                        }
                    })
                }}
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
