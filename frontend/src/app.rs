use crate::features::admin_logins::AdminLoginsPage;
use crate::features::asset_balance::{
    AssetBalanceCompositionPage, AssetBalanceHoldingPage, AssetBalancePage, AssetBalanceState,
    AssetFundHoldingPage, BalancePage, Holdings,
};
use crate::features::csv_page::CsvPage;
use crate::features::home::{HomeOverviewData, HomePage};
use crate::features::login::LoginPage;
use crate::features::not_found::NotFoundPage;
use crate::features::performance::{PerformancePage, PerformanceStore};
use crate::features::receipts::{ReceiptsPage, ReceiptsStore};
use crate::features::settings::SettingsPage;
use crate::features::stock_search::{SavedCandidates, StockSearchPage};
use crate::session::{self, SessionStore};
use crate::ui::labels;
use crate::ui::site::{AccountDeleteConfirm, AccountDeleteDialog, BottomNav, SiteFooter};
use crate::ui::state::{ListLoadError, Loading};
use crate::urls;
use leptos::ev;
use leptos::prelude::*;
use rust_decimal::prelude::ToPrimitive;
use wasm_bindgen::JsCast;

pub(crate) fn current_location() -> String {
    web_sys::window()
        .and_then(|window| {
            let location = window.location();
            let pathname = location.pathname().ok()?;
            let search = location.search().ok()?;
            let hash = location.hash().ok()?;
            Some(format!("{pathname}{search}{hash}"))
        })
        .unwrap_or_default()
}

const RETURN_PATH_KEY: &str = "session_return_path";

fn save_return_path(path: &str) {
    if protected_path(path)
        && let Some(storage) = web_sys::window().and_then(|w| w.session_storage().ok().flatten())
    {
        let _ = storage.set_item(RETURN_PATH_KEY, path);
    }
}

fn take_return_path() -> Option<String> {
    let storage = web_sys::window()?.session_storage().ok().flatten()?;
    let path = storage.get_item(RETURN_PATH_KEY).ok().flatten()?;
    let _ = storage.remove_item(RETURN_PATH_KEY);
    spa_path(&path).filter(|path| protected_path(path) && pathname_of(path) != "/login")
}

/// アプリ内遷移でナビのアクティブ表示を追随させるための現在パス(pathname + search)
#[derive(Clone, Copy)]
pub(crate) struct CurrentPath {
    pub(crate) url: RwSignal<String>,
    navigation: Trigger,
    dialog: StoredValue<Option<Dialog>, LocalStorage>,
}

impl CurrentPath {
    fn switch_stock(self, path: &str) -> bool {
        if self
            .url
            .with_untracked(|from| crate::features::stock_search::same_detail_list(from, path))
            && crate::ui::dialog::is_pc_width()
        {
            self.url.set(path.to_string());
            return true;
        }
        false
    }

    pub(crate) fn navigate(self, path: String) {
        self.dialog.set_value(None);
        self.url.set(path);
        self.navigation.notify();
    }

    /// 画面を作り直さずに、今の履歴の URL だけを置き換える
    pub(crate) fn replace(self, path: String) {
        replace_url(&path);
        self.url.set(path);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Route {
    Home,
    Search,
    Receipts,
    Performance,
    AssetBalance,
    AssetBalanceComposition,
    AssetBalanceHolding,
    AssetFundHolding,
    Csv,
    Settings,
    AdminLogins,
    Login,
    NotFound,
}

impl Route {
    const fn title(self) -> &'static str {
        match self {
            Self::Home => labels::HOME_TITLE,
            Self::Search => labels::STOCK_SEARCH_TITLE,
            Self::Receipts => labels::RECEIPTS_TITLE,
            Self::Performance => labels::PERFORMANCE_TITLE,
            Self::Csv => labels::CSV_MANAGE_TITLE,
            Self::AssetBalance => labels::ASSET_BALANCE_TITLE,
            Self::AssetBalanceComposition => labels::COMPOSITION,
            Self::AssetBalanceHolding => labels::ASSET_HOLDING_DETAIL_TITLE,
            Self::AssetFundHolding => labels::ASSET_FUND_DETAIL_TITLE,
            Self::Settings => labels::SETTINGS_TITLE,
            Self::AdminLogins => labels::ADMIN_LOGINS,
            Self::Login => labels::LOGIN_TITLE,
            Self::NotFound => labels::NOT_FOUND_TITLE,
        }
    }

    const fn shows_bottom_nav(self) -> bool {
        !matches!(self, Self::Login | Self::NotFound)
    }

    // 未ログインで開けないページ。新規ルートは既定で保護し、緩める側だけ直す
    const fn requires_auth(self) -> bool {
        !matches!(
            self,
            Self::Home | Self::Search | Self::Login | Self::NotFound
        )
    }
}

// パスとルートの対応表。route_for_path と protected_path はここから導く
const ROUTE_TABLE: &[(&str, Route)] = &[
    ("/", Route::Home),
    ("/search", Route::Search),
    ("/receipts", Route::Receipts),
    ("/performance", Route::Performance),
    // 旧検索条件ページの URL は取引明細を開く(ブックマーク・履歴からの到達を 404 にしない)
    ("/receipts/conditions", Route::Receipts),
    // CSV管理は統合ページ。旧2ルートと旧削除ページも一覧だけの同じ画面を開く
    ("/csv", Route::Csv),
    ("/receipts/csv", Route::Csv),
    ("/receipts/csv/delete", Route::Csv),
    ("/assetbalance/csv", Route::Csv),
    ("/assetbalance/csv/delete", Route::Csv),
    ("/assetbalance", Route::AssetBalance),
    ("/assetbalance/composition", Route::AssetBalanceComposition),
    ("/settings", Route::Settings),
    ("/admin/logins", Route::AdminLogins),
    ("/login", Route::Login),
    ("/404", Route::NotFound),
];

fn holding_id(path: &str) -> Option<&str> {
    urls::detail_id(path, urls::HOLDINGS_PREFIX)
}

fn fund_holding_id(path: &str) -> Option<&str> {
    urls::detail_id(path, urls::FUND_HOLDINGS_PREFIX)
}

fn route_for_path(path: &str) -> Route {
    if let Some((_, route)) = ROUTE_TABLE
        .iter()
        .find(|(table_path, _)| *table_path == path)
    {
        return *route;
    }
    if holding_id(path).is_some() {
        return Route::AssetBalanceHolding;
    }
    if fund_holding_id(path).is_some() {
        return Route::AssetFundHolding;
    }
    Route::NotFound
}

// 取引明細・資産管理・設定配下は未ログインで開けない(新設ルートも保護域の配下なら開かせない)。
// route 上は NotFound になる2段目の不明パス(例: /assetbalance/holdings/a/b)も
// 未ログインでは開かせないため、表に載らないパスは接頭辞で判定する
const PROTECTED_PREFIXES: &[&str] = &["/receipts/", "/assetbalance/", "/settings/", "/admin/"];

fn protected_path(path: &str) -> bool {
    let path = pathname_of(path);
    if route_for_path(path).requires_auth() {
        return true;
    }
    PROTECTED_PREFIXES
        .iter()
        .any(|prefix| path.starts_with(prefix))
}

// Effect のリダイレクトと view のガードで同じ判定を使う
fn requires_login(path: &str, authed: bool) -> bool {
    protected_path(path) && !authed
}

pub(crate) fn pathname_of(path: &str) -> &str {
    path.split(['?', '#']).next().unwrap_or(path)
}

pub(crate) fn nav_path(url: &str) -> &str {
    let path = pathname_of(url);
    match route_for_path(path) {
        Route::Csv => "/csv",
        _ => path,
    }
}

// 同一オリジンのルート相対リンクだけをアプリ内遷移にする(外部・mailto 等は素通し)
fn spa_path(href: &str) -> Option<String> {
    if !href.starts_with('/') || href.starts_with("//") {
        return None;
    }
    Some(href.to_string())
}

fn spa_href_parts(href: Option<&str>, has_download: bool, target: Option<&str>) -> Option<String> {
    if has_download {
        return None;
    }
    if target.is_some_and(|target| target != "_self") {
        return None;
    }
    spa_path(href?)
}

fn spa_href(anchor: &web_sys::Element) -> Option<String> {
    spa_href_parts(
        anchor.get_attribute("href").as_deref(),
        anchor.has_attribute("download"),
        anchor.get_attribute("target").as_deref(),
    )
}

fn strip_hash(path: &str) -> &str {
    path.split('#').next().unwrap_or(path)
}

fn same_route_path(left: &str, right: &str) -> bool {
    strip_hash(left) == strip_hash(right)
}

fn hash_only_change(from: &str, to: &str) -> bool {
    same_route_path(from, to) && from != to
}

// 本文は main がスクロールする。ページ遷移ではそのコンテナを先頭に戻す
pub(crate) fn scroll_top(window: &web_sys::Window) {
    if let Some(main) = window
        .document()
        .and_then(|document| document.get_element_by_id("main-content"))
    {
        main.set_scroll_top(0);
    }
    window.scroll_to_with_x_and_y(0.0, 0.0);
}

// SPA 遷移でフォーカスが取り残されないよう main に移す(tabindex=-1 で Tab 順には入らない)
fn focus_main(window: &web_sys::Window, skip_header: bool) {
    if let Some(main) = window
        .document()
        .and_then(|document| {
            if skip_header && let Some(start) = document.get_element_by_id("page-start") {
                return Some(start);
            }
            document.get_element_by_id("main-content")
        })
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = main.focus();
    }
}

// ページをまたいで保持するストアをぶら下げるためのアプリ寿命のオーナー
#[derive(Clone)]
pub(crate) struct AppOwner(pub Owner);

// ページごとの遅延状態スロット。ページ遷移でビューが作り直されても取得済みデータを
// 失わないよう、各ページは初回利用時に自分のスロットへ構築結果を置く。
// Owner は Send ではないため LocalStorage のシグナルを使う
#[derive(Clone, Copy)]
pub(crate) struct PageStates {
    pub(crate) holdings: RwSignal<Option<(Owner, Holdings)>, LocalStorage>,
    // テストでは use_receipts_data が都度新しいストアを返すため、このスロットは読まれない
    pub(crate) receipts: RwSignal<Option<(Owner, ReceiptsStore)>, LocalStorage>,
    pub(crate) asset_balance: RwSignal<Option<(Owner, AssetBalanceState)>, LocalStorage>,
    pub(crate) home_overview: RwSignal<Option<(Owner, HomeOverviewData)>, LocalStorage>,
    pub(crate) performance: RwSignal<Option<(Owner, PerformanceStore)>, LocalStorage>,
    pub(crate) search_candidates: StoredValue<Option<SavedCandidates>>,
}

impl Default for PageStates {
    fn default() -> Self {
        Self {
            holdings: RwSignal::new_local(None),
            receipts: RwSignal::new_local(None),
            asset_balance: RwSignal::new_local(None),
            home_overview: RwSignal::new_local(None),
            performance: RwSignal::new_local(None),
            search_candidates: StoredValue::new(None),
        }
    }
}

// 空のスロットを AppOwner の子オーナーで構築して保持する共通手順。
// Owner::new() は現オーナーの子として登録されページと一緒に破棄されるため、AppOwner の子を使う
pub(crate) fn page_state<T: Copy + 'static>(
    slot: RwSignal<Option<(Owner, T)>, LocalStorage>,
    build: impl FnOnce() -> T,
) -> T {
    if let Some((_, state)) = slot.get_untracked() {
        return state;
    }
    let owner = use_context::<AppOwner>()
        .map_or_default(|app| app.0)
        .child();
    let state = owner.with(build);
    slot.set(Some((owner, state)));
    state
}

// 遷移先の描画を待ってから該当セクションへ移る(アカウントメニューの「データをエクスポート」等)
fn scroll_to_fragment(fragment: String) {
    gloo_timers::callback::Timeout::new(0, move || {
        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.get_element_by_id(&fragment))
        {
            element.scroll_into_view();
        }
    })
    .forget();
}

pub(crate) fn main_content() -> Option<web_sys::Element> {
    web_sys::window()?
        .document()?
        .get_element_by_id("main-content")
}

fn browser_history() -> Option<web_sys::History> {
    web_sys::window()?.history().ok()
}

/// 戻った画面の取得を待つ時間。時間切れ(10秒)後の再試行まで含む
const RESTORE_WAIT_MS: f64 = 30_000.0;

/// 履歴の1件に残す情報
#[derive(Default)]
struct HistoryEntry {
    /// リンクを押した画面。ナビから開いた画面と URL を直接開いた画面では無い
    origin: Option<String>,
    stock_switches: i32,
    /// 次の画面へ進んだときのスクロール位置
    scroll: i32,
    list_state: Option<String>,
    dialog: bool,
}

impl HistoryEntry {
    fn current() -> Self {
        let Some(state) = self::browser_history()
            .and_then(|history| history.state().ok())
            .and_then(|state| state.dyn_into::<js_sys::Array>().ok())
        else {
            return Self::default();
        };
        Self {
            origin: state.get(0).as_string(),
            stock_switches: state
                .get(4)
                .as_string()
                .and_then(|v| v.parse().ok())
                .unwrap_or_default(),
            list_state: state.get(2).as_string(),
            dialog: state.get(3).is_truthy(),
            scroll: state
                .get(1)
                .as_string()
                .and_then(|scroll| scroll.parse().ok())
                .unwrap_or_default(),
        }
    }

    fn to_state(&self) -> js_sys::Array {
        js_sys::Array::of5(
            &self.origin.as_deref().into(),
            &self.scroll.to_string().into(),
            &self.list_state.as_deref().into(),
            &self.dialog.into(),
            &self.stock_switches.to_string().into(),
        )
    }

    fn save_scroll(&mut self, history: &web_sys::History) {
        self.scroll = self::main_content().map_or(0, |main| main.scroll_top());
        let _ = history.replace_state_with_url(&self.to_state(), "", None);
    }

    fn skip_closed_dialog(&self) -> bool {
        self.dialog && self::browser_history().is_some_and(|history| history.back().is_ok())
    }
}

struct Dialog {
    url: String,
    close: Option<Box<dyn Fn()>>,
    list_state: Option<String>,
    previous: Option<web_sys::NavigationHistoryEntry>,
}

// pushState は進む先を消す。同じ文書内なら「戻る」の直後に元の履歴へ進める。
fn previous_dialog_entry() -> Option<web_sys::NavigationHistoryEntry> {
    let navigation = web_sys::window()?.navigation();
    if navigation.is_undefined() || !navigation.can_go_forward() {
        return None;
    }
    let index = navigation.current_entry()?.index().to_u32()?;
    navigation
        .entries()
        .get(index.checked_sub(1)?)
        .dyn_into::<web_sys::NavigationHistoryEntry>()
        .ok()
        .filter(web_sys::NavigationHistoryEntry::same_document)
}

pub(crate) fn use_dialog_history(on_close: impl Fn() + 'static) {
    let Some(path) = use_context::<CurrentPath>() else {
        return;
    };
    let Some(history) = self::browser_history() else {
        return;
    };
    let mut entry = HistoryEntry::current();
    let previous = self::previous_dialog_entry();
    if !entry.dialog && previous.is_none() {
        entry.save_scroll(&history);
        entry.dialog = true;
        if history
            .push_state_with_url(&entry.to_state(), "", None)
            .is_err()
        {
            return;
        }
    }
    path.dialog.set_value(Some(Dialog {
        url: self::current_location(),
        close: Some(Box::new(on_close)),
        list_state: None,
        previous,
    }));
    on_cleanup(move || {
        path.dialog.update_value(|dialog| {
            if let Some(active) = dialog {
                if active.previous.is_some() {
                    *dialog = None;
                } else {
                    active.close = None;
                }
            }
        });
        // データ更新で同じ詳細が作り直される場合は、履歴を戻さない。
        queue_microtask(move || {
            path.dialog.update_value(|dialog| {
                if let Some(dialog) = dialog
                    && dialog.close.is_none()
                {
                    let entry = HistoryEntry::current();
                    entry.skip_closed_dialog();
                    dialog.list_state = entry.list_state;
                }
            });
        });
    });
}

pub(crate) fn list_state() -> Option<String> {
    HistoryEntry::current().list_state
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ListViewState<T> {
    owner: String,
    #[serde(flatten)]
    view: T,
}

pub(crate) fn restore_list_view<T: serde::de::DeserializeOwned>() -> Option<T> {
    let saved: ListViewState<T> = serde_json::from_str(&self::list_state()?).ok()?;
    (saved.owner == session::current_user_id()?).then_some(saved.view)
}

pub(crate) fn track_list_view<T: serde::Serialize>(snapshot: impl Fn() -> T + 'static) {
    let Some(owner) = session::current_user_id() else {
        return;
    };
    let path = expect_context::<CurrentPath>();
    let page = path
        .url
        .with_untracked(|url| self::pathname_of(url).to_owned());
    Effect::new(move |_| {
        // 戻る・進むでは遷移元の Effect が破棄される前に履歴が切り替わる。
        if path
            .url
            .with_untracked(|url| self::pathname_of(url) != page)
        {
            return;
        }
        let saved = ListViewState {
            owner: owner.clone(),
            view: snapshot(),
        };
        if let Ok(value) = serde_json::to_string(&saved) {
            // ブラウザーの「戻る」でパネルを閉じると、元の履歴に戻った後でしか通知されない。
            path.dialog.update_value(|dialog| {
                if let Some(dialog) = dialog {
                    dialog.list_state = Some(value.clone());
                }
            });
            self::save_list_state(value);
        }
    });
}

pub(crate) fn save_list_state(list_state: String) {
    if let Some(history) = self::browser_history() {
        let current = HistoryEntry {
            list_state: Some(list_state),
            ..HistoryEntry::current()
        };
        let _ = history.replace_state_with_url(&current.to_state(), "", None);
    }
}

/// 次の画面の履歴を積む。戻ったときに元の位置を見せるため、今の位置も残す
pub(crate) fn push_url(url: &str, origin: Option<String>) {
    let Some(history) = self::browser_history() else {
        return;
    };
    let mut current = HistoryEntry::current();
    // 左の一覧での切り替えは履歴に残し、画面内の「戻る」だけは元のページまで戻す。
    let switching = origin
        .as_deref()
        .is_some_and(|from| crate::features::stock_search::same_detail_list(from, url))
        && current
            .origin
            .as_deref()
            .is_some_and(|from| pathname_of(from) != "/search");
    let next = HistoryEntry {
        origin: if switching {
            current.origin.clone()
        } else {
            origin
        },
        stock_switches: if switching {
            current.stock_switches + 1
        } else {
            0
        },
        ..HistoryEntry::default()
    };
    if current.dialog {
        let _ = history.replace_state_with_url(&next.to_state(), "", Some(url));
        return;
    }
    current.save_scroll(&history);
    let _ = history.push_state_with_url(&next.to_state(), "", Some(url));
}

/// 「戻る」の行き先(URL と画面名)。来た画面が分からなければ無い
pub(crate) fn back_origin() -> Option<(String, &'static str)> {
    let origin = HistoryEntry::current().origin?;
    let title = self::route_for_path(self::pathname_of(&origin)).title();
    Some((origin, title))
}

// 一覧は取得が終わるまで短いため、本文の高さが変わるたびに、届くまで試す
fn restore_scroll(path: CurrentPath, url: String, target: i32, height: i32, deadline: f64) {
    request_animation_frame(move || {
        let Some(main) = self::main_content() else {
            return;
        };
        if path.url.get_untracked() != url {
            return;
        }
        let next_height = main.scroll_height();
        if next_height != height {
            main.set_scroll_top(target);
            if main.scroll_top() >= target {
                return;
            }
        }
        if js_sys::Date::now() < deadline {
            self::restore_scroll(path, url, target, next_height, deadline);
        }
    });
}

fn redirect(path: CurrentPath, to: &str) {
    self::replace_url(to);
    self::show(path, to);
}

fn show(path: CurrentPath, to: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    path.navigate(to.to_string());
    if let Some(fragment) = to.split_once('#').map(|(_, fragment)| fragment.to_string()) {
        scroll_to_fragment(fragment);
    } else {
        scroll_top(&window);
    }
    focus_main(&window, false);
}

/// タブの `?tab=` 同期用。履歴は積まず、スクロール・フォーカスも動かさない。
/// `CurrentPath` も進めないため再マウントは起きず、スワイプの動きを邪魔しない
pub(crate) fn replace_url(url: &str) {
    if let Some(history) = self::browser_history() {
        let state = history.state().unwrap_or(wasm_bindgen::JsValue::NULL);
        let _ = history.replace_state_with_url(&state, "", Some(url));
    }
}

const fn show_bottom_nav_for(route: Route) -> bool {
    route.shows_bottom_nav()
}

// 同一オリジンのリンクをクリック遷移に変え、wasm とセッション確認のやり直しを省く
fn intercept_link_clicks(path: CurrentPath) {
    let handle = window_event_listener(ev::click, move |ev| {
        if ev.default_prevented()
            || ev.button() != 0
            || ev.meta_key()
            || ev.ctrl_key()
            || ev.shift_key()
            || ev.alt_key()
        {
            return;
        }
        let Some(anchor) = ev
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .and_then(|element| element.closest("a[href]").ok().flatten())
        else {
            return;
        };
        // ブラウザに任せると履歴が1件増え、画面内の「戻る」が同じ画面に留まる
        if anchor.get_attribute("href").as_deref() == Some("#main-content") {
            ev.prevent_default();
            if let Some(window) = web_sys::window() {
                focus_main(&window, true);
            }
            return;
        }
        let Some(to) = spa_href(&anchor) else {
            return;
        };
        // ハッシュ遷移はブラウザの既定のスクロールに任せる
        if hash_only_change(&path.url.get_untracked(), &to) {
            return;
        }
        ev.prevent_default();
        if anchor.has_attribute("data-history-back") {
            if let Some(history) = self::browser_history() {
                let _ = history.go_with_delta(-1 - HistoryEntry::current().stock_switches);
            }
            return;
        }
        if to == path.url.get_untracked() {
            if let Some(window) = web_sys::window() {
                scroll_top(&window);
            }
            return;
        }
        let from_nav = anchor.closest("nav").ok().flatten().is_some();
        self::push_url(&to, (!from_nav).then(self::current_location));
        if !path.switch_stock(&to) {
            self::show(path, &to);
        }
    });
    on_cleanup(move || drop(handle));
}

fn follow_browser_history(path: CurrentPath) {
    HistoryEntry::current().skip_closed_dialog();
    let handle = window_event_listener(ev::popstate, move |_| {
        if let Some(previous) = path
            .dialog
            .with_value(|dialog| dialog.as_ref()?.previous.clone())
            && web_sys::window().and_then(|w| w.navigation().current_entry()) == Some(previous)
            && self::browser_history().is_some_and(|history| history.forward().is_ok())
        {
            return;
        }
        let entry = HistoryEntry::current();
        if entry.skip_closed_dialog() {
            return;
        }
        let next = current_location();
        if let Some(dialog) = path.dialog.try_update_value(Option::take).flatten()
            && dialog.url == next
        {
            if let Some(close) = dialog.close {
                close();
            }
            if let Some(state) = dialog.list_state {
                self::save_list_state(state);
            }
            return;
        }
        // #フラグメント遷移でも popstate は発火するので、パスが変わらない限り再描画しない
        if same_route_path(&path.url.get_untracked(), &next) || path.switch_stock(&next) {
            return;
        }
        let receipt_review = path.url.with_untracked(|from| {
            [from.as_str(), &next]
                .iter()
                .all(|url| pathname_of(url) == "/receipts")
                && [from.as_str(), &next]
                    .iter()
                    .any(|url| urls::tab_query_value(url, "view").as_deref() == Some("review"))
        });
        if receipt_review {
            path.url.set(next.clone());
        } else {
            path.navigate(next.clone());
        }
        if let Some(window) = web_sys::window() {
            scroll_top(&window);
            // 戻る/進むでも遷移元のフォーカスがアンマウントされて取り残されないようにする
            focus_main(&window, false);
        }
        let scroll = entry.scroll;
        if scroll > 0 {
            self::restore_scroll(path, next, scroll, 0, js_sys::Date::now() + RESTORE_WAIT_MS);
        }
    });
    on_cleanup(move || drop(handle));
}

// /settings#data などフラグメント付きで直接開いたときは描画後にそのセクションへ移る
fn scroll_to_initial_fragment(session: SessionStore) {
    let Some(hash) = web_sys::window().and_then(|window| window.location().hash().ok()) else {
        return;
    };
    let fragment = hash.trim_start_matches('#').to_string();
    if fragment.is_empty() {
        return;
    }
    let done = std::cell::Cell::new(false);
    Effect::new(move |_| {
        // 認証読み込み前はセクション未描画で要素が見つからない。
        // ログイン済みが確定してから1度だけ実行し、未認証のログイン遷移では実行しない
        if done.get() || !session.loaded.get() || session.user.get().is_none() {
            return;
        }
        done.set(true);
        scroll_to_fragment(fragment.clone());
    });
}

fn redirect_unknown_path(path: CurrentPath, route: Memo<Route>) {
    // route だけを見ると不明パス同士の遷移(NotFound→NotFound)で再発火しないため path を追跡する
    Effect::new(move |_| {
        if route.get() == Route::NotFound && pathname_of(&path.url.get()) != "/404" {
            self::redirect(path, "/404");
        }
    });
}

fn sync_document_title(route: Memo<Route>, session: SessionStore) {
    Effect::new(move |_| {
        let title = if route.get() == Route::AdminLogins && !session.is_admin.get() {
            Route::NotFound.title()
        } else {
            route.get().title()
        };
        if let Some(document) = web_sys::window().and_then(|window| window.document()) {
            document.set_title(&format!("{title} - {}", labels::APP_NAME));
        }
    });
}

fn redirect_by_login_state(path: CurrentPath, route: Memo<Route>, session: SessionStore) {
    Effect::new(move |_| {
        if !session.loaded.get() {
            return;
        }
        let authed = session.user.get().is_some();
        let current = path.url.get();
        if requires_login(&current, authed) && session.connection_error.get().is_none() {
            save_return_path(&current_location());
            self::redirect(path, "/login");
        } else if route.get() == Route::Login && authed {
            self::redirect(path, &take_return_path().unwrap_or_else(|| "/".to_string()));
        } else if authed
            && session.loaded.get()
            && pathname_of(&current) == "/"
            && let Some(return_path) = take_return_path()
        {
            self::redirect(path, &return_path);
        }
    });
}

#[component]
fn CurrentPage(path: CurrentPath, route: Memo<Route>, session: SessionStore) -> impl IntoView {
    move || {
        // 旧URLの解決では同じ画面を維持し、クエリ変更を含む通常の遷移で作り直す。
        path.navigation.track();
        let current = path.url.get_untracked();
        if !session.loaded.get() {
            return view! { <Loading /> }.into_any();
        }
        if requires_login(&current, session.user.get().is_some()) {
            return session.connection_error.get().map_or_else(
                || view! { <Loading /> }.into_any(),
                |error| {
                    view! {
                        <ListLoadError
                            message=error.user_message()
                            on_retry=move || {
                                leptos::task::spawn_local(async move { session.check().await; });
                            }
                        />
                    }
                    .into_any()
                },
            );
        }
        match route.get_untracked() {
            Route::Home => view! { <HomePage /> }.into_any(),
            Route::Search | Route::AssetBalanceHolding => {
                let state = crate::features::asset_balance::use_asset_balance_state(
                    session,
                    BalancePage::Stock,
                );
                let id = self::holding_id(&current).map(str::to_owned);
                (move || {
                    if let Some(id) = &id
                        && route.get() == Route::AssetBalanceHolding
                    {
                        view! { <AssetBalanceHoldingPage id=id.clone() state=state /> }.into_any()
                    } else {
                        view! { <StockSearchPage balance_state=state /> }.into_any()
                    }
                })
                .into_any()
            }
            Route::Receipts => view! { <ReceiptsPage /> }.into_any(),
            Route::Performance => view! { <PerformancePage /> }.into_any(),
            Route::Csv => view! { <CsvPage /> }.into_any(),
            Route::AssetBalance => view! { <AssetBalancePage /> }.into_any(),
            Route::AssetBalanceComposition => view! { <AssetBalanceCompositionPage /> }.into_any(),
            Route::AssetFundHolding => {
                let id = fund_holding_id(&current).unwrap_or_default().to_string();
                view! { <AssetFundHoldingPage id=id /> }.into_any()
            }
            Route::Settings => view! { <SettingsPage /> }.into_any(),
            Route::AdminLogins if session.is_admin.get() => {
                view! { <AdminLoginsPage /> }.into_any()
            }
            Route::Login => view! { <LoginPage /> }.into_any(),
            _ => view! { <NotFoundPage /> }.into_any(),
        }
    }
}

#[component]
pub fn App() -> impl IntoView {
    let path = CurrentPath {
        url: RwSignal::new(self::current_location()),
        navigation: Trigger::new(),
        dialog: StoredValue::new_local(None),
    };
    provide_context(path);
    crate::support::clock::provide_clock();
    provide_context(AppOwner(Owner::current().unwrap_or_default()));
    let pages = PageStates::default();
    provide_context(pages);
    provide_context(AccountDeleteConfirm(RwSignal::new(None)));
    let route = Memo::new(move |_| route_for_path(pathname_of(&path.url.get())));
    intercept_link_clicks(path);
    follow_browser_history(path);

    let settings = crate::settings::provide_settings();
    let session = session::provide_session(settings.idle_logout_minutes);
    let csv_sync = crate::features::csv_sync::CsvSyncStore::new();
    provide_context(csv_sync);
    // 受け取った CSV は本人のデータのため、ログアウト・ユーザー切替で必ず捨てる
    Effect::new(move |previous: Option<session::Generation>| {
        let generation = session.generation.get();
        if session.user.get().is_none() || previous.is_some_and(|old| old != generation) {
            if let Some((_, holdings)) = pages.holdings.get_untracked() {
                holdings.reset();
            }
            if let Some((_, performance)) = pages.performance.get_untracked() {
                performance.invalidate();
            }
            csv_sync.reset();
            pages.search_candidates.set_value(None);
        }
        generation
    });
    scroll_to_initial_fragment(session);
    redirect_unknown_path(path, route);
    sync_document_title(route, session);
    redirect_by_login_state(path, route, session);

    let public_home = move || {
        route.get() == Route::Home
            && session.loaded.get()
            && session.user.get().is_none()
            && session.connection_error.get().is_none()
    };
    let public_screen = move || public_home() || route.get() == Route::Login;
    let show_bottom_nav = move || show_bottom_nav_for(route.get()) && !public_home();
    view! {
        <div class="app-shell">
            <a
                href="#main-content"
                class="skip-link"
            >
                {labels::SKIP_TO_MAIN}
            </a>
            <main
                id="main-content"
                tabindex="-1"
                class="app-scroll"
                class:public-screen=public_screen
            >
                <CurrentPage path=path route=route session=session />
                {move || view! { <SiteFooter compact=public_screen() /> }}
            </main>
            <div id="bottom-dock"></div>
            {move || show_bottom_nav().then(|| view! { <BottomNav class="lg:hidden" /> })}
            <AccountDeleteDialog />
        </div>
    }
}

#[cfg(test)]
mod tests;
