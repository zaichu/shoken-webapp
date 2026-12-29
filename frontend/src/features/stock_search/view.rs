use super::search_state::{SearchBody, SearchResults};
use crate::api::dto::Stock;
use crate::features::asset_balance;
use crate::features::asset_balance::{AssetBalanceState, HoldingGroup, HoldingView};
use crate::features::dividend_per_share::DividendMaps;
use crate::session;
use crate::session::SessionStore;
use crate::ui::labels;
use crate::ui::page_frame::{BackLink, PageFrame};
use crate::ui::state::{Alert, AlertVariant, ListLoadError, ListSkeleton, ListSkeletonVariant};
use crate::ui::stock_search;
use crate::ui::summary::{SummaryItem, SummarySize};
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

fn focus_search_result(selected: Option<&str>) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    if document
        .active_element()
        .is_some_and(|active| active.closest(".stock-side-list").ok().flatten().is_some())
    {
        return;
    }
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(true);
    if let Some(href) = selected
        && let Ok(links) = document.query_selector_all("[data-testid=stock-candidate-row] a")
    {
        if document
            .active_element()
            .is_some_and(|active| !matches!(active.tag_name().as_str(), "MAIN" | "BODY"))
        {
            return;
        }
        for index in 0..links.length() {
            if let Some(link) = links
                .item(index)
                .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
                && link.get_attribute("href").as_deref() == Some(href)
                && link.offset_width() > 0
            {
                let _ = link.focus_with_options(&options);
                return;
            }
        }
    }
    let selector = "[data-testid=\"stock-search-result-heading\"], [data-testid=\"stock-candidates-count\"], [data-testid=\"list-load-error\"]";
    if let Ok(Some(element)) = document.query_selector(selector)
        && let Ok(heading) = element.dyn_into::<web_sys::HtmlElement>()
    {
        let _ = heading.focus_with_options(&options);
    }
}

/// 入力が止まってから検索する。待っている間に入力や確定操作があれば捨てる
fn watch_live_search(
    stock_search: super::StockSearch,
    is_composing: RwSignal<bool>,
    live_version: RwSignal<u32>,
) {
    Effect::new(move |_| {
        let input = stock_search.stock_code.get();
        let trimmed = input.trim().to_string();
        let composing = is_composing.get();
        if !super::search_state::should_schedule_live_search(composing, &trimmed) {
            if trimmed.is_empty() || (!composing && !stock_search.matches_last_request(&trimmed)) {
                stock_search.clear_search();
                super::StockSearch::forget_search_in_history(trimmed.is_empty());
            }
            return;
        }
        live_version.update(|version| *version += 1);
        let version = live_version.get_untracked();
        leptos::task::spawn_local(async move {
            gloo_timers::future::TimeoutFuture::new(300).await;
            let (Some(current_input), Some(current_version), Some(composing)) = (
                stock_search.stock_code.try_get_untracked(),
                live_version.try_get_untracked(),
                is_composing.try_get_untracked(),
            ) else {
                return;
            };
            if super::search_state::is_live_search_stale(
                version,
                current_version,
                composing,
                current_input.trim(),
                &trimmed,
            ) {
                return;
            }
            stock_search.search_live(trimmed);
        });
    });
}

/// 候補が1件だけなら、その銘柄の URL へ置き換える
fn watch_single_candidate(stock_search: super::StockSearch) {
    Effect::new(move |_| {
        let request = stock_search.last_request.get();
        let stock = stock_search
            .candidates()
            .and_then(|candidates| super::single_candidate(request.as_ref(), &candidates).cloned());
        if let Some(stock) = stock {
            stock_search.show_single_candidate(stock);
        }
    });
}

/// 候補が届いたら検索語と件数を URL に残し、詳細から戻ったときに同じ候補を出す
fn watch_returnable_candidates(stock_search: super::StockSearch) {
    Effect::new(move |_| {
        if !stock_search.pending.get() {
            stock_search.keep_query_in_history();
        }
    });
}

fn open_code(stock_search: super::StockSearch, code: String) {
    let input = stock_search.stock_code.get_untracked();
    let query = input.trim();
    let list = if shared::normalize::normalize_security_code(query) == code {
        super::DetailList::Holdings
    } else {
        super::DetailList::candidates(query, stock_search.candidate_limit.get_untracked())
    };
    let href = list.href(&code);
    if super::url_stock_code().is_empty() {
        crate::app::save_list_state(href.clone());
    }
    if !super::navigate_to_path(href, Some(crate::app::current_location())) {
        stock_search.open_detail(code, list);
    }
}

fn open_submit_target(stock_search: super::StockSearch) {
    let target = super::search_state::resolve_submit_target(
        stock_search.fresh_first_candidate_code(),
        &stock_search.stock_code.get_untracked(),
    );
    match target {
        super::search_state::SubmitTarget::None => {}
        super::search_state::SubmitTarget::OpenCandidate(code) => open_code(stock_search, code),
        super::search_state::SubmitTarget::Search(query) => {
            if !super::navigate_to_search(&query, None) {
                stock_search.search_for(query, super::holding::CANDIDATE_PAGE_SIZE);
            }
        }
    }
}

fn use_portfolio_views(
    session: SessionStore,
    balance_state: &AssetBalanceState,
) -> Memo<Option<Vec<HoldingView>>> {
    let balances = balance_state.balances();
    Memo::new(move |_| {
        session.user.get()?;
        let generation = session.generation.get();
        let rows = balances.with(|slot| {
            asset_balance::resolve_asset_balance(generation, slot).map(|resolved| resolved.rows)
        })?;
        Some(asset_balance::all_portfolio_views(&rows))
    })
}

/// 銘柄マスタに無い保有銘柄も URL のコードから解決し、検索結果と独立して出す
fn use_holding_group(
    session: SessionStore,
    stock_search: super::StockSearch,
    portfolio_views: Memo<Option<Vec<HoldingView>>>,
) -> Memo<Option<HoldingGroup>> {
    Memo::new(move |_| {
        session.user.get()?;
        let input = stock_search.stock_code.get();
        let selected = stock_search.last_request.with(|request| match request {
            Some(super::SearchRequest::Selection { code, query, .. }) if query == &input => {
                Some(code.clone())
            }
            _ => None,
        });
        let code = super::holding::select_holding_code(
            stock_search
                .stock_data()
                .map(|stock| stock.code)
                .or(selected),
            super::url_stock_code(),
            &input,
        );
        if code.is_empty() {
            return None;
        }
        portfolio_views.with(|views| super::holding::find_holding_group(views.as_deref()?, &code))
    })
}

#[component]
pub(crate) fn StockSearchPage(balance_state: AssetBalanceState) -> impl IntoView {
    let stock_search = super::use_stock_search();
    let session = session::use_session();
    let balances = balance_state.balances();
    let dividends = balance_state.dividends();
    // 確定の検索だけ取得中にする。入力中の逐次検索では入力欄を止めない
    // (止めるとフォーカスが外れてIMEの変換が切れる)
    let confirm_loading = Memo::new(move |_| stock_search.is_confirm_pending());
    let is_composing = RwSignal::new(false);
    let on_composing = Callback::new(move |composing: bool| {
        is_composing.set(composing);
    });
    let has_invalid = stock_search.has_invalid_code_param;
    let portfolio_views = use_portfolio_views(session, &balance_state);
    let holding_group = use_holding_group(session, stock_search, portfolio_views);

    let live_version = RwSignal::new(0u32);
    let cancel_live = move || {
        live_version.update(|version| *version += 1);
    };
    let submit = move || {
        if confirm_loading.get_untracked() {
            return;
        }
        cancel_live();
        open_submit_target(stock_search);
    };
    let on_submit = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        submit();
    };
    let on_more = move || {
        let input = stock_search.stock_code.get_untracked();
        let query = input.trim();
        if !stock_search.matches_last_request(query) {
            return;
        }
        cancel_live();
        stock_search.show_more_candidates(query);
    };

    watch_live_search(stock_search, is_composing, live_version);

    // 保有一覧の取得失敗は非保有と区別し、再試行できるようにする
    let balance_error = Memo::new(move |_| {
        session.user.get()?;
        let generation = session.generation.get();
        balances.with(|slot| asset_balance::list_error(generation, slot))
    });
    let refresh_error = Memo::new(move |_| balance_state.refresh_error());
    let reload_balances = move || balance_state.reload_stocks(session);
    watch_single_candidate(stock_search);
    watch_returnable_candidates(stock_search);

    let pc = stock_search::use_pc_width();
    let path = expect_context::<crate::app::CurrentPath>();
    Effect::watch(
        move || path.url.get(),
        move |url, previous, _| {
            if previous.is_some_and(|from| super::same_detail_list(from, url)) {
                stock_search
                    .open_detail(super::url_stock_code(), super::DetailList::from_path(url));
            }
        },
        false,
    );
    let origin = Memo::new(move |_| {
        path.url.track();
        crate::app::back_origin()
    });
    let back = Signal::derive(move || !pc.get() && origin.with(Option::is_some));
    let links: Children = Box::new(move || {
        view! {
            {move || origin.get().filter(|(from, _)| {
                pc.get() && crate::app::pathname_of(from) != "/search"
            }).map(|_| view! { <BackLink /> })}
        }
        .into_any()
    });

    view! {
        <PageFrame title=labels::STOCK_SEARCH_TITLE back=back links=links>
            <SearchPageBody
                pc=pc
                stock_search=stock_search
                confirm_loading=confirm_loading
                on_submit=on_submit
                on_enter=submit
                on_composing=on_composing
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
}

/// 確定した検索の結果が出たら、読み上げが結果から始まるようにフォーカスを移す
fn watch_result_focus(
    stock_search: super::StockSearch,
    status_message: Memo<Option<String>>,
    body: Memo<SearchBody>,
) {
    Effect::new(move |previous: Option<usize>| {
        let count = body.with(|body| match body {
            SearchBody::Candidates { candidates, .. } => candidates.items.len(),
            _ => 0,
        });
        if let Some(index) = previous
            && index > 0
            && index < count
            && matches!(stock_search.last_request.get_untracked(),
                Some(super::SearchRequest::Live(_, limit)) if limit > super::holding::CANDIDATE_PAGE_SIZE)
        {
            focus_added_candidate(index);
        }
        count
    });
    Effect::new(move |_| {
        let last_request = stock_search.last_request.get();
        if matches!(last_request, Some(super::SearchRequest::Query(_, _)))
            && let Some(href) = crate::app::list_state()
            && body.with(|body| matches!(body, SearchBody::Candidates { .. }))
        {
            gloo_timers::callback::Timeout::new(0, move || focus_search_result(Some(&href)))
                .forget();
            return;
        }
        let candidates = stock_search.candidates();
        let is_single_candidate_jump = candidates.as_ref().is_some_and(|candidates| {
            super::search_state::is_single_candidate_jump(last_request.as_ref(), candidates)
        });
        let should_focus = super::search_state::should_focus_search_result(
            super::search_state::FocusResultInput {
                is_loading: stock_search.pending.get(),
                is_confirm_request: super::search_state::is_confirm_request(last_request.as_ref()),
                is_single_candidate_jump,
                has_status: status_message.get().is_some(),
                has_error: stock_search.error_message().is_some(),
                has_candidates: candidates.is_some(),
            },
        );
        if should_focus {
            gloo_timers::callback::Timeout::new(0, || focus_search_result(None)).forget();
        }
    });
}

fn focus_added_candidate(index: usize) {
    let document = document();
    if document
        .active_element()
        .is_some_and(|active| active.tag_name() != "BODY")
    {
        return;
    }
    let selector = "tr[data-testid=stock-candidate-row], li[data-testid=stock-candidate-row] a";
    if let Ok(rows) = document.query_selector_all(selector)
        && let Some(row) = (0..rows.length())
            .filter_map(|i| rows.item(i)?.dyn_into::<web_sys::HtmlElement>().ok())
            .filter(|row| row.offset_width() > 0)
            .nth(index)
    {
        let _ = row.focus();
    }
}

/// 検索欄(本文直上)・結果・保有情報をまとめた本文
#[component]
fn SearchPageBody(
    pc: RwSignal<bool>,
    stock_search: super::StockSearch,
    confirm_loading: Memo<bool>,
    on_submit: impl Fn(web_sys::SubmitEvent) + Send + Sync + Copy + 'static,
    on_enter: impl Fn() + Copy + Send + Sync + 'static,
    on_composing: Callback<bool>,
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
    let candidate_query = Memo::new(move |_| stock_search.candidate_query());
    let stale = Memo::new(move |_| {
        candidate_query.with(|query| {
            query
                .as_ref()
                .is_some_and(|query| stock_search.stock_code.with(|input| input.trim() != query))
        })
    });
    let status_message = Memo::new(move |_| {
        search_status_message(
            stock_search.candidates().as_ref(),
            stock_search.stock_data().as_ref(),
            stock_search.is_not_found(),
        )
    });
    let body = Memo::new(move |_| {
        let candidates = stock_search.candidates();
        let opens_single_candidate = candidates.as_ref().is_some_and(|candidates| {
            super::search_state::is_single_candidate_jump(
                stock_search.last_request.get().as_ref(),
                candidates,
            )
        });
        let stock = stock_search.stock_data();
        let held = if stock.is_some() {
            Vec::new()
        } else {
            portfolio_views.get().unwrap_or_default()
        };
        SearchResults {
            candidates,
            opens_single_candidate,
            search_error: stock_search.error_message(),
            balance_error: balance_error.get(),
            stock,
            not_found: stock_search.is_not_found(),
            loading: stock_search.pending.get(),
            held,
        }
        .into_body()
    });
    self::watch_result_focus(stock_search, status_message, body);
    let split = Memo::new(move |_| {
        pc.get()
            && body.with(|body| match body {
                SearchBody::Found(_) | SearchBody::BalanceFailed { stock: Some(_), .. } => true,
                SearchBody::NotFound => holding_group.with(Option::is_some),
                SearchBody::Loading | SearchBody::SearchFailed(_) => matches!(
                    stock_search.last_request.get(),
                    Some(super::SearchRequest::Stock(_))
                ),
                _ => false,
            })
    });
    let render_body = move || match body.get() {
        SearchBody::Loading => {
            view! { <ListSkeleton variant=ListSkeletonVariant::Cards /> }.into_any()
        }
        SearchBody::Candidates {
            candidates,
            held,
            balance_error,
        } => view! {
            {balance_error.map(|message| view! {
                <stock_search::BalanceError message=message on_retry=on_retry_balances />
            })}
            <CandidatesBody
                candidates=candidates
                views=held
                query=candidate_query.get().unwrap_or_default()
                stale=stale
                stock_search=stock_search
                on_more=on_more
            />
        }
        .into_any(),
        SearchBody::SearchFailed(message) => {
            view! { <SearchFailedBody message=message stock_search=stock_search /> }.into_any()
        }
        SearchBody::BalanceFailed { message, stock } => view! {
            <stock_search::BalanceError message=message on_retry=on_retry_balances />
            {stock.map(|stock| stock_detail(stock, None, dividends))}
        }
        .into_any(),
        SearchBody::Found(stock) => stock_detail(stock, holding_group.get(), dividends).into_any(),
        SearchBody::NotFound => {
            let group = holding_group.get();
            let empty =
                view! { <stock_search::EmptySearch title=labels::STOCK_SEARCH_NOT_FOUND_TITLE /> };
            if let Some(group) = group {
                view! {
                    <stock_search::StockHeading
                        code=group.code.clone()
                        name=group.name.clone()
                        meta=String::new()
                        price=None
                    />
                    <HoldingSection group=group dividends=dividends show_price=true />
                    {empty}
                }
                .into_any()
            } else {
                view! {
                    <div tabindex="-1" data-testid="stock-search-result-heading">{empty}</div>
                }
                .into_any()
            }
        }
        SearchBody::HeldList(views) => view! { <HeldInitialBody views=views /> }.into_any(),
        SearchBody::Empty => view! {
            <stock_search::EmptySearch title=labels::STOCK_SEARCH_INITIAL_TITLE />
        }
        .into_any(),
    };
    view! {
        <stock_search::SearchBar
            stock_code=stock_search.stock_code
            loading=confirm_loading.into()
            on_submit=on_submit
            on_enter=on_enter_callback
            on_composing=on_composing
        />
        <p class="sr-only" role="status" data-testid="stock-search-status">
            {move || status_message.get().filter(|_| !stale.get())}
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
        <Show when=move || split.get() fallback=move || view! { {render_body} }>
            <div class="stock-split">
                <DetailSidebar stock_search=stock_search portfolio_views=portfolio_views />
                <stock_search::StockDetail>
                    {render_body}
                </stock_search::StockDetail>
            </div>
        </Show>
    }
}

#[component]
fn DetailSidebar(
    stock_search: super::StockSearch,
    portfolio_views: Memo<Option<Vec<HoldingView>>>,
) -> impl IntoView {
    let source = super::DetailList::from_path(&crate::app::current_location());
    let selected = Memo::new(move |_| {
        stock_search.last_request.track();
        shared::normalize::normalize_security_code(&super::url_stock_code())
    });
    move || {
        let views = portfolio_views.read();
        let held = views.as_deref().unwrap_or_default();
        let (title, rows, total) = match &source {
            super::DetailList::Holdings => {
                let groups = super::holding::held_groups_by_market_value(held);
                (
                    labels::DIVIDEND_HELD_BADGE,
                    super::holding::held_table_rows(&groups),
                    groups.len() as u64,
                )
            }
            super::DetailList::Results(query, limit) => {
                let items = stock_search.saved_candidates(query, *limit)?;
                (
                    labels::STOCK_RESULTS,
                    super::holding::candidate_table_rows(&items.items, held, ""),
                    items.total,
                )
            }
        };
        let source = source.clone();
        (!rows.is_empty()).then(|| {
            view! {
                <stock_search::StockSideList title=title rows=rows total=total selected=selected
                    detail_href=move |code| source.href(code) />
            }
        })
    }
}

#[component]
fn SearchFailedBody(message: String, stock_search: super::StockSearch) -> impl IntoView {
    view! {
        <ListLoadError
            message=message
            on_retry=move || {
                if stock_search.pending.get_untracked() {
                    return;
                }
                let input = stock_search.stock_code.get_untracked();
                let query = input.trim();
                if query.is_empty() {
                    return;
                }
                // URLが変われば遷移先で取得し直す。変わらなければ
                // 失敗したリクエストの種類(単数/候補)を保って再送する
                let retry_selection = matches!(
                    stock_search.last_request.get_untracked(),
                    Some(super::SearchRequest::Selection { query: original, .. }) if original == query
                );
                if retry_selection || query == super::url_stock_code()
                    || !super::navigate_to_search(query, None)
                {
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
    stale: Memo<bool>,
    stock_search: super::StockSearch,
    on_more: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let list = super::DetailList::candidates(&query, stock_search.candidate_limit.get_untracked());
    let rows = super::holding::candidate_table_rows(&candidates.items, &views, &query);
    let has_more = super::holding::has_more_candidates(&candidates);
    let dimmed = RwSignal::new(false);
    Effect::new(move |_| {
        dimmed.set(false);
        stale
            .get()
            .then(|| gloo_timers::callback::Timeout::new(450, move || dimmed.set(true)))
    });
    view! {
        <div
            class="contents"
            class:stock-candidates-dimmed=move || dimmed.get()
            inert=move || stale.get()
            aria-hidden=move || stale.get().then_some("true")
            on:click=move |event| {
                let href = event
                    .target()
                    .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                    .and_then(|element| element.closest("a[href]").ok().flatten())
                    .and_then(|link| link.get_attribute("href"));
                if let Some(href) = href && super::url_stock_code().is_empty() {
                    stock_search.keep_query_in_history();
                    crate::app::save_list_state(href);
                }
            }
        >
            <stock_search::CandidatesTable
                rows=rows
                detail_href=move |code| list.href(code)
                total=candidates.total
                truncated=has_more
                loading=stock_search.pending.into()
                on_more=on_more
            />
        </div>
    }
}

#[component]
fn HeldInitialBody(views: Vec<HoldingView>) -> impl IntoView {
    let groups = super::holding::held_groups_by_market_value(&views);
    let total = groups.len() as u64;
    let rows = super::holding::held_table_rows(&groups);
    view! {
        <stock_search::CandidatesTable
            rows=rows
            detail_href=move |code| super::DetailList::Holdings.href(code)
            total=total
            truncated=false
            loading=Signal::derive(|| false)
            on_more=move || {}
        />
    }
}

fn stock_detail(
    stock: Stock,
    group: Option<HoldingGroup>,
    dividends: RwSignal<DividendMaps>,
) -> impl IntoView {
    let name = super::holding::stock_display_name(&stock);
    let links = super::holding::stock_link_urls(&stock.code, &name);
    let price = super::holding::stock_price_display(&stock);
    let show_holding_price = price.is_none();
    view! {
        <stock_search::StockHeading
            name=name
            meta=super::holding::stock_meta(&stock)
            price=price
            code=stock.code
        />
        {group.map(|group| view! {
            <HoldingSection group=group dividends=dividends show_price=show_holding_price />
        })}
        <stock_search::StockInfoLinks links=links />
    }
}

#[component]
fn HoldingSection(
    group: HoldingGroup,
    dividends: RwSignal<DividendMaps>,
    show_price: bool,
) -> impl IntoView {
    let expanded: Vec<_> = group.rows.iter().map(|_| RwSignal::new(false)).collect();
    view! {
        <stock_search::HoldingSection>
            {move || {
                let data = super::holding::holding_section_data(&group, &dividends.get());
                let columns = super::holding::holding_columns(&data.total, &group, show_price);
                let totals = view! {
                    <div class="stock-columns" data-testid="holding-rows">
                        {columns.into_iter().map(|(title, rows)| view! {
                            <stock_search::HoldingColumn title=title>
                                {holding_items(rows)}
                            </stock_search::HoldingColumn>
                        }).collect_view()}
                    </div>
                };
                let breakdown = data.multi.then(|| {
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
                            let rows = super::holding::holding_rows(&tiles, false);
                            let expanded = expanded[index];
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
                        <stock_search::HoldingAccountsLabel text=labels::stock_holding_accounts_label(
                            count,
                        ) />
                        <stock_search::HoldingAccounts>{accounts}</stock_search::HoldingAccounts>
                    }
                });
                view! { {totals} {breakdown} }
            }}
        </stock_search::HoldingSection>
    }
}

#[component]
fn HoldingRows(rows: Vec<super::holding::HoldingRow>) -> impl IntoView {
    view! {
        <dl class="holding-rows" data-testid="holding-rows">
            {holding_items(rows)}
        </dl>
    }
}

fn holding_items(rows: Vec<super::holding::HoldingRow>) -> impl IntoView {
    rows.into_iter()
        .map(|row| {
            view! {
                <SummaryItem
                    label=row.label
                    label_note=row.label_note
                    value=row.value
                    size=SummarySize::Secondary
                    note=row.rate
                    note_tone=row.rate_tone
                    note_class="pnl-rate"
                    tone=row.tone
                />
            }
        })
        .collect_view()
}

#[cfg(test)]
mod tests;
