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
use crate::features::asset_balance::store::csv::AssetBalanceCsvStore;
use crate::features::asset_balance::store::{
    BalanceKind, BalanceSlot, DataOps, FundSlot, LoadedSlotValue,
};
use crate::features::dividend_per_share::DividendMaps;
use crate::session;
use crate::session::{Generation, SessionStore};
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
    state: AssetBalanceState,
    counts: [RwSignal<(usize, usize)>; 3],
    kinds: [RwSignal<AssetKind>; 3],
}

impl KindContent {
    fn new(session: SessionStore, state: &AssetBalanceState) -> Self {
        Self {
            session,
            state: *state,
            counts: std::array::from_fn(|_| RwSignal::new((0usize, 0usize))),
            kinds: std::array::from_fn(|index| RwSignal::new(AssetKind::ALL[index])),
        }
    }

    fn render(self, kind: AssetKind) -> AnyView {
        let generation = self.session.generation.get();
        let state = self.state;
        let list_error = state
            .balances
            .with(|slot| store::list_error(generation, slot));
        let fund_error = state.funds.with(|slot| store::list_error(generation, slot));
        if let Some(message) = list_error.or(fund_error) {
            let session = self.session;
            let reload = move || {
                state.reload_stocks(session);
                state.reload_funds(session);
            };
            return view! { <ListLoadError message=message on_retry=reload /> }.into_any();
        }
        let resolved = state
            .balances
            .with(|slot| store::resolve_asset_balance(generation, slot));
        let resolved_fund = state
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
                    dividends=state.dividends
                    lookup=state.lookup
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
    all_sort_key: RwSignal<FundSortKey>,
    all_sort_order: RwSignal<SortOrder>,
    fund_sort_key: RwSignal<FundSortKey>,
    fund_sort_order: RwSignal<SortOrder>,
    pub(crate) kind: RwSignal<AssetKind>,
    data_ops: RwSignal<DataOps>,
    skip_next_stock_refresh: StoredValue<bool>,
    pub(crate) csv: AssetBalanceCsvStore,
}

impl AssetBalanceState {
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

    /// 国内株式の一覧を読み込む。取り直している間も、今の一覧は表示したままにする
    pub(crate) fn load_stocks(&self, session: SessionStore) {
        if session.user.get_untracked().is_none() {
            return;
        }
        store::load_asset_balances(
            session,
            session.generation.get_untracked(),
            self.balances,
            self.dividends,
            self.lookup,
            self.data_ops,
        );
    }

    /// 投資信託の一覧を読み込む。取り直している間も、今の一覧は表示したままにする
    pub(crate) fn load_funds(&self, session: SessionStore) {
        if session.user.get_untracked().is_none() {
            return;
        }
        store::load_fund_balances(
            session,
            session.generation.get_untracked(),
            self.funds,
            self.data_ops,
        );
    }

    /// 画面を開いたときに国内株式の一覧を読み込む。もう取得中ならその結果を使う
    pub(crate) fn refresh_stocks(&self, session: SessionStore) {
        let skip = self.skip_next_stock_refresh.get_value();
        self.skip_next_stock_refresh.set_value(false);
        if !skip && !self.is_fetching(BalanceKind::Stock) {
            self.load_stocks(session);
        }
    }

    /// 画面を開いたときに投資信託の一覧を読み込む。もう取得中ならその結果を使う
    fn refresh_funds(&self, session: SessionStore) {
        if !self.is_fetching(BalanceKind::Fund) {
            self.load_funds(session);
        }
    }

    fn is_fetching(&self, kind: BalanceKind) -> bool {
        self.data_ops.with_untracked(|ops| ops.is_fetching(kind))
    }

    /// 読み込んだばかりの一覧を持って別の画面へ置き換えるとき、次の画面で取り直さない
    fn skip_next_stock_refresh(&self) {
        self.skip_next_stock_refresh.set_value(true);
    }

    /// 国内株式の一覧を空にしてから読み込む
    pub(crate) fn reload_stocks(&self, session: SessionStore) {
        if session.user.get_untracked().is_some() {
            self.balances.set(None);
            self.load_stocks(session);
        }
    }

    /// 投資信託の一覧を空にしてから読み込む
    fn reload_funds(&self, session: SessionStore) {
        if session.user.get_untracked().is_some() {
            self.funds.set(None);
            self.load_funds(session);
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
    let all_sort_key = RwSignal::new(FundSortKey::MarketValue);
    let all_sort_order = RwSignal::new(SortOrder::Desc);
    let fund_sort_key = RwSignal::new(FundSortKey::MarketValue);
    let fund_sort_order = RwSignal::new(SortOrder::Desc);
    // 初期の並び順は設定から。設定が変わったら並び順に反映する(ユーザーの手動選択は設定変更まで保持)
    let configured_sort = crate::settings::try_use_settings().asset_sort;
    Effect::new(move |_| {
        let sort = configured_sort.get();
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
    });
    let kind = RwSignal::new(AssetKind::All);
    let data_ops: RwSignal<DataOps> = RwSignal::new(DataOps::default());
    let csv_store =
        AssetBalanceCsvStore::new(session, balances, funds, dividends, lookup, data_ops);
    let state = AssetBalanceState {
        balances,
        funds,
        dividends,
        lookup,
        search,
        sort_key,
        sort_order,
        all_sort_key,
        all_sort_order,
        fund_sort_key,
        fund_sort_order,
        kind,
        data_ops,
        skip_next_stock_refresh: StoredValue::new(false),
        csv: csv_store,
    };
    Effect::new(move |previous: Option<Generation>| {
        let generation = session.generation.get();
        if session.user.get().is_none() {
            lookup.update(super::lookup::AssetBalanceLookupStore::clear);
            balances.set(None);
            funds.set(None);
            dividends.set(DividendMaps::default());
            data_ops.update(DataOps::reset);
            reset_search.set(AssetSearch::default());
            return generation;
        }
        // 前の利用者の取得が残っていると、新しい利用者の一覧を取得中とみなしてしまう
        if previous.is_some_and(|previous| previous != generation) {
            data_ops.update(DataOps::reset);
        }
        lookup.update(|store| store.clear_if_stale(generation));
        if !store::has_current_balances(&balances.get_untracked(), generation)
            && !state.is_fetching(BalanceKind::Stock)
        {
            state.load_stocks(session);
        }
        if !matches!(funds.get_untracked(), Some((cached, _)) if cached == generation) {
            state.refresh_funds(session);
        }
        generation
    });
    state
}

/// 今の世代で読み込めた一覧の総件数
fn loaded_total<T, S>(slot: &LoadedSlotValue<T, S>, generation: Generation) -> Option<usize> {
    slot.as_ref()
        .filter(|(cached, _)| *cached == generation)
        .and_then(|(_, result)| result.as_ref().ok())
        .map(|loaded| loaded.total)
}

fn apply_url_kind(state: &AssetBalanceState) {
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
}

/// 本文の上に出す知らせ。それぞれ別々に更新する
#[component]
fn AssetWorkspaceNotices(session: SessionStore, state: AssetBalanceState) -> impl IntoView {
    view! {
        {move || {
            state
                .data_ops
                .with(|ops| ops.refresh_error.clone())
                .map(|message| {
                    view! { <AssetWorkspaceError message=message /> }
                })
        }}
        {move || {
            state
                .data_ops
                .with(|ops| ops.dividend_failed)
                .then(|| {
                    view! { <AssetWorkspacePartialError /> }
                })
        }}
        {move || {
            let generation = session.generation.get();
            state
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
            state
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

#[component]
pub fn AssetBalancePage() -> impl IntoView {
    let session = session::use_session();
    let state = use_asset_balance_state(session);
    apply_url_kind(&state);
    let tab_counts = Memo::new(move |_| {
        let generation = session.generation.get();
        let stock = state.balances.with(|slot| loaded_total(slot, generation));
        let fund = state.funds.with(|slot| loaded_total(slot, generation));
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
    let content = KindContent::new(session, &state);
    // 口座・コースの選択肢はタブごとに語彙が違うため、切替時は選択条件だけ消す
    // (テキストは全タブ共通で引き継ぐ)
    let prev_kind = RwSignal::new(state.kind.get_untracked());
    Effect::new(move |_| {
        let next = state.kind.get();
        if prev_kind.get_untracked() == next {
            return;
        }
        prev_kind.set(next);
        state
            .search
            .update(|search| *search = fund::text_only_search(search));
    });
    state.refresh_stocks(session);
    state.refresh_funds(session);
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
                if !session.loaded.get()
                    || state.data_ops.with(|ops| !ops.inflight.is_empty())
                    || (session.user.get().is_some()
                        && state
                            .balances
                            .get()
                            .is_none_or(|(cached, _)| cached != session.generation.get())) {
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
