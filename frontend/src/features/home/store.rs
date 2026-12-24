//! ホームダッシュボードのデータ取得。世代つきスロットに保持し、
//! ページ遷移でビューを作り直しても取得済みの値を失わない。

use crate::api::dto::{Dividend, DividendListResponse};
use crate::api::{ApiClient, ApiError};
use crate::features::asset_balance::{
    BalanceKind, BalancePage, Holdings, LoadedAssetBalances, LoadedFundBalances,
};
use crate::features::dividend_per_share;
use crate::features::dividend_per_share::DividendMaps;
use crate::session::{Generation, SessionStore};
use crate::support::pagination;
use crate::support::pagination::ListEndpoint;
use leptos::prelude::*;
use std::collections::HashMap;
use std::future::Future;
use std::ops::ControlFlow;

/// 取得を終えた集計。スロットが None の間は取得中
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Fetched<T> {
    Loaded(T),
    Failed,
}

impl<T> Fetched<T> {
    pub(crate) const fn loaded(&self) -> Option<&T> {
        match self {
            Self::Loaded(value) => Some(value),
            Self::Failed => None,
        }
    }

    pub(crate) fn into_loaded(self) -> Option<T> {
        match self {
            Self::Loaded(value) => Some(value),
            Self::Failed => None,
        }
    }
}

pub(crate) type SummarySlot<T> = RwSignal<Option<(Generation, Fetched<T>)>>;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum SummaryKind {
    Assets,
    Funds,
    DividendsCurrent,
    DividendsPrevious,
    Recent,
    Estimates,
}

impl SummaryKind {
    /// 部分失敗の案内に数える取得
    pub(crate) const ALL: &'static [Self] = &[
        Self::Assets,
        Self::Funds,
        Self::DividendsCurrent,
        Self::DividendsPrevious,
        Self::Recent,
        Self::Estimates,
    ];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Assets => crate::ui::labels::DOMESTIC_STOCK,
            Self::Funds => crate::ui::labels::MUTUAL_FUND,
            Self::DividendsCurrent => crate::ui::labels::HOME_PARTIAL_THIS_YEAR_DIVIDEND,
            Self::DividendsPrevious => crate::ui::labels::HOME_PARTIAL_PREVIOUS_DIVIDEND,
            Self::Recent => crate::ui::labels::HOME_RECENT_DIVIDENDS,
            Self::Estimates => crate::ui::labels::ANNUAL_DIVIDEND_HEAD,
        }
    }
}

#[derive(Default)]
pub(crate) struct SummaryFetch {
    rev: u64,
    inflight: bool,
    estimate_codes: Option<Vec<String>>,
    // 裏再取得が失敗したときだけ立て、表示済みの集計は残したまま失敗を伝える
    failed: bool,
}

// 往復で要求を重ねないよう取得中は None を返す。返した rev で応答の新しさを判定する
pub(crate) fn begin_summary_fetch(
    map: &mut HashMap<(Generation, SummaryKind), SummaryFetch>,
    generation: Generation,
    kind: SummaryKind,
) -> Option<u64> {
    let entry = map.entry((generation, kind)).or_default();
    if entry.inflight {
        return None;
    }
    entry.inflight = true;
    entry.rev += 1;
    Some(entry.rev)
}

// 応答が最新の取得のものなら true。古い取得なら inflight を下ろさず応答は捨てる
pub(crate) fn finish_summary_fetch(
    map: &mut HashMap<(Generation, SummaryKind), SummaryFetch>,
    generation: Generation,
    kind: SummaryKind,
    rev: u64,
) -> bool {
    let Some(entry) = map.get_mut(&(generation, kind)) else {
        return false;
    };
    if entry.rev != rev {
        return false;
    }
    entry.inflight = false;
    true
}

// 裏再取得の失敗で表示済みの集計を消さないため None=既存を維持。初回失敗は従来どおり失敗として書く
pub(crate) fn settle_summary<T>(
    current: Option<&(Generation, Fetched<T>)>,
    generation: Generation,
    result: Result<T, ApiError>,
) -> Option<(Generation, Fetched<T>)> {
    result.ok().map_or_else(
        || match current {
            Some((cached, Fetched::Loaded(_))) if *cached == generation => None,
            _ => Some((generation, Fetched::Failed)),
        },
        |summary| Some((generation, Fetched::Loaded(summary))),
    )
}

fn load_summary<T: Clone + Send + Sync + 'static>(
    session: SessionStore,
    generation: Generation,
    kind: SummaryKind,
    slot: SummarySlot<T>,
    fetch_state: RwSignal<HashMap<(Generation, SummaryKind), SummaryFetch>>,
    fetch: impl Future<Output = Result<T, ApiError>> + 'static,
) {
    let Some(rev) = fetch_state
        .try_update(|map| begin_summary_fetch(map, generation, kind))
        .flatten()
    else {
        return;
    };
    leptos::task::spawn_local(async move {
        let result = fetch.await;
        let is_current = fetch_state
            .try_update(|map| finish_summary_fetch(map, generation, kind, rev))
            .unwrap_or_default();
        if !session.is_current(generation) || !is_current {
            return;
        }
        if result.as_ref().is_err_and(ApiError::is_unauthorized) {
            session.mark_unauthenticated();
            return;
        }
        let failed = result.is_err();
        fetch_state.update(|map| {
            if let Some(entry) = map.get_mut(&(generation, kind)) {
                entry.failed = failed;
            }
        });
        if let Some(next) = settle_summary(slot.get_untracked().as_ref(), generation, result) {
            slot.set(Some(next));
        }
    });
}

pub(crate) fn current_summary<T: Clone + Send + Sync + 'static>(
    slot: SummarySlot<T>,
    generation: Generation,
) -> Option<Fetched<T>> {
    slot.get()
        .filter(|(cached, _)| *cached == generation)
        .map(|(_, summary)| summary)
}

pub(crate) fn has_current_summary<T>(
    slot: Option<&(Generation, Fetched<T>)>,
    generation: Generation,
) -> bool {
    matches!(slot, Some((cached, _)) if *cached == generation)
}

/// 見積もりの取得完了時に書く値。株式の応答が無いまま終わったときは、
/// 初回なら投信分だけ(無ければ失敗)で確定させ、再取得なら表示済みを残す。
/// 途中の投信だけの値はここでは書かない(呼び出し側で先行公開しない)。
pub(crate) fn settle_estimates_failure(
    current: Option<&(Generation, Fetched<DividendMaps>)>,
    generation: Generation,
    fund: &dividend_per_share::FundDistributions,
) -> Option<(Generation, Fetched<DividendMaps>)> {
    if has_current_summary(current, generation) {
        return None;
    }
    if fund.total.is_zero() {
        Some((generation, Fetched::Failed))
    } else {
        Some((
            generation,
            Fetched::Loaded(DividendMaps {
                fund_distributions: fund.clone(),
                responded: true,
                ..DividendMaps::default()
            }),
        ))
    }
}

pub(crate) fn failed_kinds(
    map: &HashMap<(Generation, SummaryKind), SummaryFetch>,
    generation: Generation,
    stock_failed: bool,
    fund_failed: bool,
) -> Vec<SummaryKind> {
    SummaryKind::ALL
        .iter()
        .copied()
        .filter(|kind| match kind {
            SummaryKind::Assets => stock_failed,
            SummaryKind::Funds => fund_failed,
            _ => map
                .get(&(generation, *kind))
                .is_some_and(|entry| entry.failed),
        })
        .collect()
}

/// 決済日が `year` の配当を全ページ取る。月別・前年同期・実効税率の材料にする
async fn fetch_dividend_year(year: u32) -> Result<Vec<Dividend>, ApiError> {
    let year = year.to_string();
    let page = pagination::fetch_all_pages_filtered::<Dividend>(
        &[("year", year.as_str())],
        pagination::LIST_MAX_PAGES,
        false,
    )
    .await?;
    Ok(page.rows)
}

/// 直近の配当入金。API は決済日降順で返すため先頭 `count` 件が新しい
async fn fetch_recent_dividends(count: usize) -> Result<Vec<Dividend>, ApiError> {
    let count = count.to_string();
    ApiClient::read_client()
        .get_json::<DividendListResponse>(
            <Dividend as ListEndpoint>::PATH,
            &[("per_page", count.as_str())],
        )
        .await
        .map(|response| response.data)
}

#[derive(Clone, Copy)]
pub(crate) struct HomeOverviewData {
    holdings: Holdings,
    pub(crate) dividends_current: SummarySlot<Vec<Dividend>>,
    pub(crate) dividends_previous: SummarySlot<Vec<Dividend>>,
    pub(crate) recent: SummarySlot<Vec<Dividend>>,
    pub(crate) estimates: SummarySlot<DividendMaps>,
    pub(crate) fetch_state: RwSignal<HashMap<(Generation, SummaryKind), SummaryFetch>>,
}

impl HomeOverviewData {
    pub(crate) fn assets(&self, generation: Generation) -> Option<Fetched<LoadedAssetBalances>> {
        self::current_balance(self.holdings.balances, generation)
    }

    pub(crate) fn funds(&self, generation: Generation) -> Option<Fetched<LoadedFundBalances>> {
        self::current_balance(self.holdings.funds, generation)
    }

    pub(crate) fn failed_kinds(&self, generation: Generation) -> Vec<SummaryKind> {
        let stock_failed = self.holdings.failed(generation, BalanceKind::Stock);
        let fund_failed = self.holdings.failed(generation, BalanceKind::Fund);
        self.fetch_state
            .with(|map| self::failed_kinds(map, generation, stock_failed, fund_failed))
    }

    fn clear(&self) {
        self.dividends_current.set(None);
        self.dividends_previous.set(None);
        self.recent.set(None);
        self.estimates.set(None);
    }
}

fn current_balance<T: Clone + Send + Sync + 'static>(
    slot: RwSignal<Option<(Generation, Result<T, String>)>>,
    generation: Generation,
) -> Option<Fetched<T>> {
    slot.with(|slot| {
        let (_, result) = slot.as_ref().filter(|(cached, _)| *cached == generation)?;
        Some(
            result
                .as_ref()
                .map_or(Fetched::Failed, |loaded| Fetched::Loaded(loaded.clone())),
        )
    })
}

// ページ遷移でビューを作り直しても取得済みの集計を失わないよう、App コンテキストのスロットに保持する
pub(crate) fn use_home_overview(session: SessionStore) -> HomeOverviewData {
    let states = use_context::<crate::app::PageStates>().unwrap_or_default();
    let holdings = crate::app::page_state(states.holdings, Holdings::default);
    let data = crate::app::page_state(states.home_overview, || {
        self::build_home_overview(session, holdings)
    });
    holdings.watch_missing(session, BalancePage::Home);
    holdings.refresh(session, BalanceKind::Stock);
    holdings.refresh(session, BalanceKind::Fund);

    // 資産管理で一覧を更新したときにホームの配当取得まで動かさない。
    let fetching = Memo::new(move |_| {
        holdings
            .data_ops
            .with(|ops| ops.is_fetching(BalanceKind::Stock))
    });
    Effect::new(move |_| {
        let generation = session.generation.get();
        if session.user.get().is_none() || fetching.get() {
            return;
        }
        let codes = holdings.balances.with(|slot| {
            let (_, result) = slot.as_ref().filter(|(cached, _)| *cached == generation)?;
            Some(
                result
                    .as_ref()
                    .map(|loaded| dividend_per_share::sorted_codes(&loaded.rows))
                    .ok(),
            )
        });
        match codes {
            Some(Some(codes)) => self::load_estimates(session, generation, codes, data),
            Some(None) => data.estimates.set(Some((generation, Fetched::Failed))),
            None => {}
        }
    });
    data
}

fn build_home_overview(session: SessionStore, holdings: Holdings) -> HomeOverviewData {
    let data = HomeOverviewData {
        holdings,
        dividends_current: RwSignal::new(None),
        dividends_previous: RwSignal::new(None),
        recent: RwSignal::new(None),
        estimates: RwSignal::new(None),
        fetch_state: RwSignal::new(HashMap::new()),
    };
    Effect::new(move |_| {
        let generation = session.generation.get();
        if session.user.get().is_none() {
            data.clear();
            // 前ユーザーの取得中エントリが残ると次ユーザーの同種取得が欠かされる
            data.fetch_state
                .update(|map| map.retain(|(cached, _), _| *cached == generation));
            return;
        }
        load_home_data(session, generation, data);
    });
    data
}

fn load_home_data(session: SessionStore, generation: Generation, data: HomeOverviewData) {
    let year = js_sys::Date::new_0().get_full_year();
    load_summary(
        session,
        generation,
        SummaryKind::DividendsCurrent,
        data.dividends_current,
        data.fetch_state,
        fetch_dividend_year(year),
    );
    load_summary(
        session,
        generation,
        SummaryKind::DividendsPrevious,
        data.dividends_previous,
        data.fetch_state,
        fetch_dividend_year(year - 1),
    );
    load_summary(
        session,
        generation,
        SummaryKind::Recent,
        data.recent,
        data.fetch_state,
        fetch_recent_dividends(5),
    );
}

/// 株式の初回応答より前に出す見積もり。保有が無いときだけ投信分で確定し、
/// 保有があるときは株式の初回応答まで投信だけを出さず読み込み中のままにするため None を返す
pub(crate) fn initial_estimates_publish(
    codes_empty: bool,
    fund: &dividend_per_share::FundDistributions,
) -> Option<DividendMaps> {
    codes_empty.then(|| DividendMaps {
        fund_distributions: fund.clone(),
        responded: true,
        ..DividendMaps::default()
    })
}

// 見積もりの pending はバックエンドの集計完了を待つため、応答を書きながら間隔を置いて取り直す
fn load_estimates(
    session: SessionStore,
    generation: Generation,
    codes: Vec<String>,
    data: HomeOverviewData,
) {
    let fetch_state = data.fetch_state;
    let key = (generation, SummaryKind::Estimates);
    let Some((rev, changed)) = fetch_state
        .try_update(|map| {
            let entry = map.entry(key).or_default();
            let changed = entry.estimate_codes.as_ref() != Some(&codes);
            if changed {
                entry.estimate_codes = Some(codes.clone());
                entry.inflight = false;
                entry.failed = false;
            }
            self::begin_summary_fetch(map, generation, SummaryKind::Estimates)
                .map(|rev| (rev, changed))
        })
        .flatten()
    else {
        return;
    };
    let estimates = data.estimates;
    if changed {
        estimates.set(None);
    }
    leptos::task::spawn_local(async move {
        let is_current = || {
            session.is_current(generation)
                && fetch_state
                    .with_untracked(|map| map.get(&key).is_some_and(|entry| entry.rev == rev))
        };
        let result = dividend_per_share::poll_dividends(
            &codes,
            is_current,
            |fund_distributions| {
                if let Some(maps) = initial_estimates_publish(codes.is_empty(), fund_distributions)
                {
                    estimates.set(Some((generation, Fetched::Loaded(maps))));
                }
            },
            |maps| {
                estimates.set(Some((generation, Fetched::Loaded(maps))));
                ControlFlow::Continue(true)
            },
        )
        .await;
        let result = match result {
            Ok(Some(result)) => result,
            Ok(None) => return,
            Err(_) => {
                session.mark_unauthenticated();
                return;
            }
        };
        let is_current = fetch_state
            .try_update(|map| {
                self::finish_summary_fetch(map, generation, SummaryKind::Estimates, rev)
            })
            .unwrap_or_default();
        if !session.is_current(generation) || !is_current {
            return;
        }
        if !result.stock_received
            && !codes.is_empty()
            && let Some(next) = settle_estimates_failure(
                estimates.get_untracked().as_ref(),
                generation,
                &result.fund_distributions,
            )
        {
            estimates.set(Some(next));
        }
        fetch_state.update(|map| {
            if let Some(entry) = map.get_mut(&key) {
                entry.failed = result.failed;
            }
        });
    });
}

/// 再訪時に表示済みのスロットだけ裏で取り直す(未取得は Effect が担う)
pub(crate) fn refresh_loaded(
    session: SessionStore,
    generation: Generation,
    data: HomeOverviewData,
) {
    let year = js_sys::Date::new_0().get_full_year();
    if has_current_summary(data.dividends_current.get_untracked().as_ref(), generation) {
        load_summary(
            session,
            generation,
            SummaryKind::DividendsCurrent,
            data.dividends_current,
            data.fetch_state,
            fetch_dividend_year(year),
        );
    }
    if has_current_summary(data.dividends_previous.get_untracked().as_ref(), generation) {
        load_summary(
            session,
            generation,
            SummaryKind::DividendsPrevious,
            data.dividends_previous,
            data.fetch_state,
            fetch_dividend_year(year - 1),
        );
    }
    if has_current_summary(data.recent.get_untracked().as_ref(), generation) {
        load_summary(
            session,
            generation,
            SummaryKind::Recent,
            data.recent,
            data.fetch_state,
            fetch_recent_dividends(5),
        );
    }
    // 見積もりの再取得は資産行の更新に連動する Effect に任せる
}

#[cfg(test)]
mod tests;
