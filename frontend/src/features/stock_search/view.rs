use crate::api::dto::Stock;
use crate::features::asset_balance;
use crate::features::asset_balance::{HoldingGroup, HoldingView};
use crate::features::dividend_per_share::DividendMaps;
use crate::session;
use crate::ui::labels;
use crate::ui::page_frame::PageFrame;
use crate::ui::state::{Alert, AlertVariant, ListLoadError, ListSkeleton, ListSkeletonVariant};
use crate::ui::stock_search;
use crate::ui::summary::{SummaryItem, SummarySize, SummaryTone};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

fn search_status_message(
    candidates: Option<&crate::api::dto::StockCandidates>,
    stock: Option<&Stock>,
    is_not_found: bool,
) -> Option<String> {
    if let Some(candidates) = candidates {
        if candidates.items.is_empty() {
            return Some(labels::count(0));
        }
        return Some(labels::count(
            usize::try_from(candidates.total).unwrap_or(usize::MAX),
        ));
    }
    if stock.is_some() {
        return Some(labels::count(1));
    }
    if is_not_found {
        return Some(labels::count(0));
    }
    None
}

fn focus_search_result_heading() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let selector = "[data-testid=\"stock-search-result-heading\"], [data-testid=\"stock-candidates-count\"], [data-testid=\"list-load-error\"]";
    if let Ok(Some(element)) = document.query_selector(selector)
        && let Ok(heading) = element.dyn_into::<web_sys::HtmlElement>()
    {
        let _ = heading.focus();
    }
}

#[component]
pub(crate) fn StockSearchPage() -> impl IntoView {
    let stock_search = super::use_stock_search();
    let session = session::use_session();
    let balance_state = asset_balance::use_asset_balance_state(session);
    let balances = balance_state.balances();
    let dividends = balance_state.dividends();
    let lookup = balance_state.lookup();
    let data_ops = balance_state.data_ops();
    if session.user.get_untracked().is_some() {
        asset_balance::load_asset_balances(
            session,
            session.generation.get_untracked(),
            balances,
            dividends,
            lookup,
            data_ops,
        );
    }
    let loading = stock_search.search.pending();
    // 確定の検索だけ取得中にする。入力中の逐次検索では入力欄を止めない
    // (止めるとフォーカスが外れてIMEの変換が切れる)
    let confirm_loading = Memo::new(move |_| stock_search.is_confirm_pending());
    let is_composing = RwSignal::new(false);
    let on_composing = Callback::new(move |composing: bool| {
        is_composing.set(composing);
    });
    let has_invalid = stock_search.has_invalid_code_param;
    let portfolio_views = Memo::new(move |_| {
        session.user.get()?;
        let generation = session.generation.get();
        let rows = balances.with(|slot| {
            asset_balance::resolve_asset_balance(generation, slot).map(|resolved| resolved.rows)
        })?;
        Some(asset_balance::all_portfolio_views(
            &rows, lookup, generation,
        ))
    });

    // 持っている銘柄だけ、結果カードの上に保有情報を出す。
    // 銘柄マスタに無い保有銘柄も URL のコードから解決し、検索結果と独立して出す
    let holding_group = Memo::new(move |_| {
        session.user.get()?;
        let code = super::holding::select_holding_code(
            stock_search.stock_data().map(|stock| stock.code),
            super::url_stock_code(),
            &stock_search.stock_code.get(),
        );
        if code.is_empty() {
            return None;
        }
        let views = portfolio_views.get()?;
        super::holding::find_holding_group(&views, &code)
    });

    let live_version = RwSignal::new(0u32);
    let cancel_live = move || {
        live_version.update(|version| *version += 1);
    };
    let go_to_first_candidate = move || {
        if let Some(code) = stock_search.fresh_first_candidate_code() {
            cancel_live();
            if !super::navigate_to_search(&code) {
                stock_search.search_by_code(code);
            }
            return true;
        }
        false
    };
    let search_current_input = move || {
        let input = stock_search.stock_code.get_untracked();
        let query = input.trim();
        if !query.is_empty() && !super::navigate_to_search(query) {
            stock_search.search_for(query.to_string());
        }
    };
    let on_enter = move || {
        if confirm_loading.get_untracked() {
            return;
        }
        cancel_live();
        if go_to_first_candidate() {
            return;
        }
        search_current_input();
    };
    let on_submit = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        if confirm_loading.get_untracked() {
            return;
        }
        cancel_live();
        if go_to_first_candidate() {
            return;
        }
        search_current_input();
    };
    let on_select = move |code: String| {
        cancel_live();
        if !super::navigate_to_search(&code) {
            stock_search.search_by_code(code);
        }
    };
    let on_more = move || {
        cancel_live();
        stock_search.show_more_candidates();
    };

    Effect::new(move |_| {
        let input = stock_search.stock_code.get();
        if is_composing.get() {
            return;
        }
        let trimmed = input.trim().to_string();
        if !super::holding::is_live_searchable(&trimmed) {
            return;
        }
        live_version.update(|version| *version += 1);
        let version = live_version.get_untracked();
        leptos::task::spawn_local(async move {
            gloo_timers::future::TimeoutFuture::new(300).await;
            if live_version.get_untracked() != version {
                return;
            }
            if is_composing.get_untracked() {
                return;
            }
            if stock_search.stock_code.get_untracked().trim() != trimmed {
                return;
            }
            stock_search.search_live(trimmed);
        });
    });
    let has_holding = Memo::new(move |_| holding_group.get().is_some());

    // 保有一覧の取得失敗は非保有と区別し、再試行できるようにする
    let balance_error = Memo::new(move |_| {
        session.user.get()?;
        let generation = session.generation.get();
        balances.with(|slot| super::holding::balance_error_message(slot.as_ref(), generation))
    });
    let refresh_error = Memo::new(move |_| data_ops.with(|ops| ops.refresh_error.clone()));
    let reload_balances = move || {
        if session.user.get_untracked().is_none() {
            return;
        }
        balances.set(None);
        asset_balance::load_asset_balances(
            session,
            session.generation.get_untracked(),
            balances,
            dividends,
            lookup,
            data_ops,
        );
    };
    Effect::new(move |_| {
        let request = stock_search.last_request.get();
        let code = stock_search
            .candidates()
            .and_then(|candidates| super::single_candidate_code(request.as_ref(), &candidates));
        if let Some(code) = code {
            super::replace_to_search_code(&code);
        }
    });

    view! {
        {move || {
            // 持っているときだけ画面の上部に資産管理への戻りも出す
            if has_holding.get() {
                view! {
                    <PageFrame
                        title=labels::STOCK_SEARCH_TITLE
                        back_href="/assetbalance"
                        back_label=labels::ASSET_BALANCE_BACK
                    >
                        <SearchPageBody
                            stock_search=stock_search
                            loading=loading
                            confirm_loading=confirm_loading
                            on_submit=on_submit
                            on_enter=on_enter
                            on_composing=on_composing
                            on_select=on_select
                            on_more=on_more
                            has_invalid=has_invalid
                            holding_group=holding_group
                            portfolio_views=portfolio_views
                            dividends=dividends
                            balance_error=balance_error
                            refresh_error=refresh_error
                            on_retry_balances=reload_balances
                        />
                    </PageFrame>
                }
                    .into_any()
            } else {
                view! {
                    <PageFrame title=labels::STOCK_SEARCH_TITLE>
                        <SearchPageBody
                            stock_search=stock_search
                            loading=loading
                            confirm_loading=confirm_loading
                            on_submit=on_submit
                            on_enter=on_enter
                            on_composing=on_composing
                            on_select=on_select
                            on_more=on_more
                            has_invalid=has_invalid
                            holding_group=holding_group
                            portfolio_views=portfolio_views
                            dividends=dividends
                            balance_error=balance_error
                            refresh_error=refresh_error
                            on_retry_balances=reload_balances
                        />
                    </PageFrame>
                }
                    .into_any()
            }
        }}
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SearchBodyState {
    SearchFailed,
    BalanceFailed,
    Found,
    NotFound,
    Initial,
    Loading,
}

#[cfg(test)]
const fn resolve_search_body_state(
    has_search_error: bool,
    has_balance_error: bool,
    has_data: bool,
    is_not_found: bool,
    is_loading: bool,
) -> SearchBodyState {
    if has_search_error {
        SearchBodyState::SearchFailed
    } else if has_balance_error {
        SearchBodyState::BalanceFailed
    } else if has_data {
        SearchBodyState::Found
    } else if is_not_found {
        SearchBodyState::NotFound
    } else if !is_loading {
        SearchBodyState::Initial
    } else {
        SearchBodyState::Loading
    }
}
/// 検索欄(本文直上)・結果・保有情報をまとめた本文。戻りの有無で枠を
/// 作り分けても中身は同じものを使う
#[component]
fn SearchPageBody(
    stock_search: super::StockSearch,
    loading: Memo<bool>,
    confirm_loading: Memo<bool>,
    on_submit: impl Fn(web_sys::SubmitEvent) + Send + Sync + Copy + 'static,
    on_enter: impl Fn() + Copy + Send + Sync + 'static,
    on_composing: Callback<bool>,
    on_select: impl Fn(String) + Copy + Send + Sync + 'static,
    on_more: impl Fn() + Copy + Send + Sync + 'static,
    has_invalid: bool,
    holding_group: Memo<Option<HoldingGroup>>,
    portfolio_views: Memo<Option<Vec<HoldingView>>>,
    dividends: RwSignal<DividendMaps>,
    balance_error: Memo<Option<String>>,
    refresh_error: Memo<Option<String>>,
    on_retry_balances: impl Fn() + Send + Sync + Copy + 'static,
) -> impl IntoView {
    let on_enter_callback = Callback::new(move |()| on_enter());
    let status_message = Memo::new(move |_| {
        search_status_message(
            stock_search.candidates().as_ref(),
            stock_search.stock_data().as_ref(),
            stock_search.is_not_found(),
        )
    });
    Effect::new(move |_| {
        let last_request = stock_search.last_request.get();
        let candidates = stock_search.candidates();
        let is_single_candidate_jump = candidates.as_ref().is_some_and(|candidates| {
            super::search_state::is_single_candidate_jump(last_request.as_ref(), candidates)
        });
        let should_focus = super::search_state::should_focus_search_result(
            super::search_state::FocusResultInput {
                is_loading: loading.get(),
                is_confirm_request: super::search_state::is_confirm_request(last_request.as_ref()),
                is_single_candidate_jump,
                has_status: status_message.get().is_some(),
                has_error: stock_search.error_message().is_some(),
                has_candidates: candidates.is_some(),
            },
        );
        if should_focus {
            gloo_timers::callback::Timeout::new(0, focus_search_result_heading).forget();
        }
    });
    view! {
        <stock_search::SearchBar
            stock_code=stock_search.stock_code
            loading=confirm_loading.into()
            on_submit=on_submit
            on_enter=on_enter_callback
            on_composing=on_composing
        />
        <p class="sr-only" role="status" data-testid="stock-search-status">
            {move || status_message.get().unwrap_or_default()}
        </p>
        <Show when=move || has_invalid>
            <Alert variant=AlertVariant::Warning>{labels::STOCK_SEARCH_INVALID}</Alert>
        </Show>
        {move || {
            refresh_error
                .get()
                .map(|message| {
                    view! {
                        <stock_search::RefreshError message=message />
                    }
                })
        }}
        {move || {
            let candidates = stock_search.candidates();
            let last_request = stock_search.last_request.get();
            let is_single_candidate_jump = candidates.as_ref().is_some_and(|candidates| {
                super::search_state::is_single_candidate_jump(last_request.as_ref(), candidates)
            });
            let balance_message = balance_error.get();
            let search_error = stock_search.error_message();
            let data = stock_search.stock_data();
            let held_views = portfolio_views.get();
            let kind = super::search_state::resolve_search_body_kind(
                super::search_state::SearchBodyInput {
                    has_candidates: candidates.is_some(),
                    candidates_empty: candidates
                        .as_ref()
                        .is_some_and(|candidates| candidates.items.is_empty()),
                    is_single_candidate_jump,
                    has_search_error: search_error.is_some(),
                    has_balance_error: balance_message.is_some(),
                    has_stock_data: data.is_some(),
                    is_not_found: stock_search.is_not_found(),
                    is_loading: loading.get(),
                    has_held_views: held_views.as_ref().is_some_and(|views| !views.is_empty()),
                },
            );
            match kind {
                super::search_state::SearchBodyKind::SingleCandidateJump => {
                    view! { <ListSkeleton variant=ListSkeletonVariant::Cards /> }.into_any()
                }
                super::search_state::SearchBodyKind::Candidates => candidates.map_or_else(
                    || view! { <ListSkeleton variant=ListSkeletonVariant::Cards /> }.into_any(),
                    |candidates| {
                        let views = held_views.unwrap_or_default();
                        let query = stock_search.stock_code.get();
                        view! {
                            <CandidatesBody
                                candidates=candidates
                                views=views
                                query=query
                                loading=loading.into()
                                on_select=on_select
                                on_more=on_more
                            />
                        }
                        .into_any()
                    },
                ),
                super::search_state::SearchBodyKind::SearchFailed => view! {
                    <SearchFailedBody
                        message=search_error.clone().unwrap_or_default()
                        stock_search=stock_search
                    />
                }
                .into_any(),
                super::search_state::SearchBodyKind::BalanceFailed => view! {
                    <BalanceFailedBody
                        stock=data.clone()
                        message=balance_message.clone().unwrap_or_default()
                        on_retry_balances=on_retry_balances
                    />
                }
                .into_any(),
                super::search_state::SearchBodyKind::Found => data.clone().map_or_else(
                    || view! { <ListSkeleton variant=ListSkeletonVariant::Cards /> }.into_any(),
                    |stock| {
                        view! { <FoundBody stock=stock holding=holding_group.get() dividends=dividends /> }
                            .into_any()
                    },
                ),
                super::search_state::SearchBodyKind::NotFound => {
                    view! { <NotFoundBody holding=holding_group.get() dividends=dividends /> }
                        .into_any()
                }
                super::search_state::SearchBodyKind::InitialWithHoldings => view! {
                    <HeldInitialBody views=held_views.unwrap_or_default() on_select=on_select />
                }
                .into_any(),
                super::search_state::SearchBodyKind::InitialEmpty => view! {
                    <stock_search::EmptySearch title=labels::STOCK_SEARCH_INITIAL_TITLE />
                }
                .into_any(),
                super::search_state::SearchBodyKind::Loading => {
                    view! { <ListSkeleton variant=ListSkeletonVariant::Cards /> }.into_any()
                }
            }
        }}
    }
}

#[component]
fn SearchFailedBody(message: String, stock_search: super::StockSearch) -> impl IntoView {
    view! {
        <ListLoadError
            message=message
            on_retry=move || {
                if stock_search.search.pending().get_untracked() {
                    return;
                }
                let input = stock_search.stock_code.get_untracked();
                let query = input.trim();
                if query.is_empty() {
                    return;
                }
                // URLが変われば遷移先で取得し直す。変わらなければ
                // 失敗したリクエストの種類(単数/候補)を保って再送する
                if !super::navigate_to_search(query) {
                    stock_search.retry_last();
                }
            }
        />
    }
}

#[component]
fn CandidatesBody(
    candidates: crate::api::dto::StockCandidates,
    views: Vec<HoldingView>,
    query: String,
    loading: Signal<bool>,
    on_select: impl Fn(String) + Copy + Send + Sync + 'static,
    on_more: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let rows = super::holding::candidate_table_rows(&candidates.items, &views, &query);
    view! {
        <stock_search::CandidatesTable
            rows=rows
            total=candidates.total
            truncated=candidates.truncated
            loading=loading
            on_select=on_select
            on_more=on_more
        />
    }
}

#[component]
fn HeldInitialBody(
    views: Vec<HoldingView>,
    on_select: impl Fn(String) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let groups = super::holding::held_groups_by_market_value(&views);
    let total = groups.len() as u64;
    let rows = super::holding::held_table_rows(&groups);
    view! {
        <stock_search::CandidatesTable
            rows=rows
            total=total
            truncated=false
            loading=Signal::derive(|| false)
            on_select=on_select
            on_more=move || {}
        />
    }
}

#[component]
fn BalanceFailedBody(
    stock: Option<Stock>,
    message: String,
    on_retry_balances: impl Fn() + Send + Sync + Copy + 'static,
) -> impl IntoView {
    view! {
        <stock_search::BalanceError message=message on_retry=on_retry_balances />
        {stock.map(|stock| {
            let name = super::holding::stock_display_name(&stock);
            let meta = super::holding::stock_meta(&stock);
            let price = super::holding::stock_price_display(&stock);
            let links = super::holding::stock_link_urls(&stock.code);
            let code = stock.code;
            view! {
                <stock_search::StockInfoCard
                    name=name
                    code=code
                    meta=meta
                    current_price=price.current
                    day_change=price.day_change
                    day_negative=price.day_negative
                    day_positive=price.day_positive
                    price_as_of=price.as_of
                    links=links
                />
            }
        })}
    }
}

#[component]
fn FoundBody(
    stock: Stock,
    holding: Option<HoldingGroup>,
    dividends: RwSignal<DividendMaps>,
) -> impl IntoView {
    let name = super::holding::stock_display_name(&stock);
    let meta = super::holding::stock_meta(&stock);
    let price = super::holding::stock_price_display(&stock);
    let links = super::holding::stock_link_urls(&stock.code);
    let code = stock.code;
    view! {
        <stock_search::StockInfoCard
            name=name
            code=code
            meta=meta
            current_price=price.current
            day_change=price.day_change
            day_negative=price.day_negative
            day_positive=price.day_positive
            price_as_of=price.as_of
            links=links
        />
        {holding.map(|group| view! { <HoldingSection group=group dividends=dividends /> })}
    }
}

#[component]
fn NotFoundBody(holding: Option<HoldingGroup>, dividends: RwSignal<DividendMaps>) -> impl IntoView {
    view! {
        {holding.map(|group| view! { <HoldingSection group=group dividends=dividends /> })}
        <div tabindex="-1" data-testid="stock-search-result-heading">
            <stock_search::EmptySearch title=labels::STOCK_SEARCH_NOT_FOUND_TITLE />
        </div>
    }
}

/// 結果カードの上に出す保有情報。合計を上に出し、口座ごとは折りたたむ。
/// 行は資産管理のスマホの集計の帯と同じ左にラベル・右に値の1種類にそろえる
#[component]
fn HoldingSection(group: HoldingGroup, dividends: RwSignal<DividendMaps>) -> impl IntoView {
    view! {
        <stock_search::HoldingSection>
            {move || {
                let data = super::holding::holding_section_data(&group, &dividends.get());
                if data.multi {
                    let count = data.accounts.len();
                    let accounts = data
                        .accounts
                        .into_iter()
                        .enumerate()
                        .map(|(index, (account, tiles))| {
                            let label = account
                                .clone()
                                .unwrap_or_else(|| {
                                    labels::unavailable_text(labels::UnavailableKind::Unassigned)
                                        .to_string()
                                });
                            let rows = super::holding::holding_rows(&tiles);
                            let expanded = RwSignal::new(false);
                            let details_id = format!("holding-account-{index}");
                            view! {
                                <stock_search::HoldingAccount
                                    label=label
                                    details_id=details_id
                                    expanded=Signal::derive(move || expanded.get())
                                    on_toggle=move || expanded.update(|open| *open = !*open)
                                >
                                    <HoldingRows rows=rows />
                                </stock_search::HoldingAccount>
                            }
                        })
                        .collect_view();
                    view! {
                        <stock_search::HoldingTotalHeading />
                        <HoldingRows rows=super::holding::holding_rows(&data.total) />
                        <stock_search::HoldingAccountsLabel text=labels::stock_holding_accounts_label(
                            count,
                        ) />
                        <stock_search::HoldingAccounts>{accounts}</stock_search::HoldingAccounts>
                    }
                        .into_any()
                } else {
                    view! {
                        <HoldingRows rows=super::holding::holding_rows(&data.total) />
                    }
                        .into_any()
                }
            }}
        </stock_search::HoldingSection>
    }
}

const fn row_tone(negative: bool, positive: bool) -> SummaryTone {
    if negative {
        SummaryTone::Loss
    } else if positive {
        SummaryTone::Gain
    } else {
        SummaryTone::Neutral
    }
}

#[component]
fn HoldingRows(rows: Vec<super::holding::HoldingRow>) -> impl IntoView {
    view! {
        <dl class="holding-rows" data-testid="holding-rows">
            {rows
                .into_iter()
                .map(|row| {
                    let tone = row_tone(row.negative, row.positive);
                    view! {
                        <SummaryItem
                            label=row.label
                            label_note=row.label_note
                            value=row.value
                            size=SummarySize::Secondary
                            note=row.rate
                            note_negative=row.rate_negative
                            note_positive=row.rate_positive
                            note_class="pnl-rate"
                            tone=tone
                        />
                    }
                })
                .collect_view()}
        </dl>
    }
}

#[cfg(test)]
mod tests;
