use super::action_bar::condition;
use super::years::{ReviewLink, Years};
use crate::features::receipts::dividend_info;
use crate::features::receipts::dividend_info::DividendInfoStore;
use crate::features::receipts::filter;
use crate::features::receipts::kind;
use crate::features::receipts::view::{ReceiptTable, ReceiptTotal, review, summary};
use crate::features::receipts::view::{ReceiptsMobileSearchEntry, ReceiptsSearchBar};
use crate::features::receipts::{self, dividend_review};
use crate::features::receipts::{ReceiptRow, ReceiptsStore, ReceiptsTab, TabState};
use crate::session;
use crate::ui::asset_balance::AssetFilteredEmpty;
use crate::ui::empty_state::CsvEmptyState;
use crate::ui::labels;
use crate::ui::page_skeleton::SkeletonSearch;
use crate::ui::state::{
    Alert, AlertVariant, BannerPad, ErrorBanner, ListSkeleton, ListSkeletonVariant, LoadRetry,
};
use crate::ui::summary::MetricRow;
use leptos::ev;
use leptos::prelude::*;

// 合計の下に保有情報を足す条件。検索語が1つの銘柄に定まるときだけ出す
pub(crate) fn show_dividend_section(
    tab: ReceiptsTab,
    filtered: &[ReceiptRow],
    query: &str,
) -> bool {
    if tab != ReceiptsTab::Dividend {
        return false;
    }
    let code = dividend_info::search_security_code(filtered, query);
    !code.is_empty()
        && filtered
            .iter()
            .all(|row| row.code().eq_ignore_ascii_case(&code))
}

// 絞り込みで全行が消えたか。空データと区別し、表の代わりの空パネルの表示に使う
pub(crate) const fn is_filtered_empty(total_len: usize, filtered_len: usize) -> bool {
    total_len > 0 && filtered_len == 0
}

pub(super) const fn review_available(tab: ReceiptsTab, state: &TabState) -> bool {
    matches!(tab, ReceiptsTab::DomesticStock | ReceiptsTab::Dividend)
        && matches!(state, TabState::Ready(data) if !data.truncated && !data.rows.is_empty())
}

fn track_accounts(store: ReceiptsStore, tab: ReceiptsTab, state: Memo<TabState>) {
    Effect::new(move |_| {
        if store.active_tab.get() == tab
            && let TabState::Ready(data) = &*state.read()
        {
            let options = crate::support::list_search::account_options(
                data.rows.iter().map(ReceiptRow::account),
            );
            crate::ui::search_controls::retain_accounts(
                store.search,
                |s| &mut s.selected_queries.accounts,
                &options,
            );
        }
    });
}

#[component]
pub fn ReceiptsMainContent(
    store: ReceiptsStore,
    tab: ReceiptsTab,
    review: RwSignal<bool>,
) -> impl IntoView {
    let search = store.search;

    // タブの取得結果は1か所で受け、絞り込み結果は1つの Memo で共有する。
    // 判定・集計・件数・表がそれぞれ複製・再実行しないようにする
    let tab_state = Memo::new(move |_| store.tab_state(tab));
    track_accounts(store, tab, tab_state);
    let categories = condition::search_category_memos(tab, tab_state);
    let can_review = Memo::new(move |_| tab_state.with(|state| review_available(tab, state)));
    let reviewing = Memo::new(move |_| can_review.get() && review.get());
    let filtered_rows = Memo::new(move |_| match &*tab_state.read() {
        TabState::Ready(data) if reviewing.get() => search.read().review_rows(tab, &data.rows),
        TabState::Ready(data) => search.read().filter_rows(tab, &data.rows),
        _ => Vec::new(),
    });

    let years = Years::new(tab, tab_state, filtered_rows, reviewing);
    let clock = crate::support::clock::use_clock();
    let data = if tab == ReceiptsTab::Dividend {
        review::ReviewData::Dividends(Memo::new(move |_| {
            let year = years.selected.get();
            let today = clock.year_month.get();
            if let TabState::Ready(data) = &*tab_state.read() {
                dividend_review::monthly_dividends(&data.rows, &search.read(), year, today)
                    .into_year()
            } else {
                dividend_review::Review::default().into_year()
            }
        }))
    } else {
        review::ReviewData::Sales(Memo::new(move |_| {
            let year = years.selected.get();
            receipts::review::yearly_sales(&filtered_rows.read(), year, clock.year_month.get())
        }))
    };
    let groups = table_groups(tab, store, tab_state, filtered_rows);
    let total_count = Memo::new(move |_| store.count(tab));
    let count = Memo::new(move |_| {
        let total = total_count.get()?;
        let shown = if reviewing.get() {
            data.count()
        } else if tab == ReceiptsTab::DomesticStock {
            groups.read().iter().map(|group| group.rows.len()).sum()
        } else {
            filtered_rows.with(Vec::len)
        };
        Some((shown, total))
    });

    let placeholder = labels::security_search_target(tab == ReceiptsTab::MutualFund);
    let details = dividend_details(tab, search, filtered_rows);
    let is_empty = Memo::new(move |_| {
        tab_state.with(|state| matches!(state, TabState::Ready(data) if data.rows.is_empty()))
    });
    view! {
        // 裏再取得の失敗は一覧を消さずに知らせる
        {move || {
            let Some(message) = store.refresh_error(tab) else {
                return ().into_any();
            };
            view! { <ErrorBanner message=message pad=BannerPad::Bare /> }
                .into_any()
        }}
        // 件数上限の警告は表の上に出す
        {move || {
            let truncated = tab_state
                .with(|state| matches!(state, TabState::Ready(data) if data.truncated));
            if truncated {
                view! { <Alert variant=AlertVariant::Warning>{receipts::truncated_list_warning()}</Alert> }
                    .into_any()
            } else {
                ().into_any()
            }
        }}
        <Show when=move || !is_empty.get() && tab_state.with(|state| !matches!(state, TabState::Failed(_)))>
            <Show when=move || reviewing.get()>
                <super::years::ReviewYears years dividend=tab == ReceiptsTab::Dividend />
            </Show>
            <SkeletonSearch>
                <ReceiptsSearchBar placeholder store=store categories count=count reviewing>
                    <Show when=move || can_review.get()>
                        <ReviewLink tab years reviewing />
                    </Show>
                </ReceiptsSearchBar>
                <div class="receipts-mobile-search">
                    <ReceiptsMobileSearchEntry placeholder store=store categories count=count reviewing>
                        <Show when=move || can_review.get()>
                            <ReviewLink tab years reviewing />
                        </Show>
                    </ReceiptsMobileSearchEntry>
                </div>
            </SkeletonSearch>
        </Show>
        <ReceiptsList
            store=store
            tab=tab
            tab_state=tab_state
            filtered_rows=filtered_rows
            categories
            groups
            details=details
            reviewing
            data
            years
            count
        />
    }
}

fn table_groups(
    tab: ReceiptsTab,
    store: ReceiptsStore,
    tab_state: Memo<TabState>,
    filtered_rows: Memo<Vec<ReceiptRow>>,
) -> Memo<Vec<kind::TableGroup>> {
    let search = store.search;
    let query = Memo::new(move |_| match tab {
        ReceiptsTab::DomesticStock => String::new(),
        ReceiptsTab::Dividend | ReceiptsTab::MutualFund => {
            search.with(|s| s.selected_queries.securities.clone())
        }
    });
    Memo::new(move |_| {
        tab_state.with(|state| match state {
            TabState::Ready(data) => tab.table_groups(
                &filtered_rows.read(),
                &data.rows,
                &query.read(),
                store.sort_order.get(),
            ),
            _ => Vec::new(),
        })
    })
}

fn dividend_details(
    tab: ReceiptsTab,
    search: RwSignal<filter::ReceiptSearch>,
    filtered_rows: Memo<Vec<ReceiptRow>>,
) -> Memo<Option<Vec<MetricRow>>> {
    let dividend_info = (tab == ReceiptsTab::Dividend).then(|| {
        let session = session::use_session();
        DividendInfoStore::new(session)
    });

    if let Some(info) = dividend_info {
        watch_dividend_info(info, search, filtered_rows);
    }

    Memo::new(move |_| {
        let info = dividend_info?;
        filtered_rows.with(|rows| {
            let query = search.with(|state| state.query.clone());
            show_dividend_section(tab, rows, &query).then(|| {
                info.details(
                    &kind::dividend_totals(rows),
                    &dividend_info::dividend_accounts(rows),
                )
            })
        })
    })
}

fn watch_dividend_info(
    info: DividendInfoStore,
    search: RwSignal<filter::ReceiptSearch>,
    filtered_rows: Memo<Vec<ReceiptRow>>,
) {
    Effect::new(move |_| {
        let authenticated = session::use_session().user.get().is_some();
        let generation = session::use_session().generation.get();
        let query = search.with(|state| state.query.clone());
        let code = filtered_rows.with(|rows| dividend_info::search_security_code(rows, &query));
        info.set_code(generation, authenticated, &code);
    });

    // 別タブで更新された保有数を取り込むため、タブ復帰時に再取得する
    let refresh = move || {
        if web_sys::window()
            .and_then(|window| window.document())
            .is_some_and(|document| !document.hidden())
        {
            info.refresh_balance();
        }
    };
    let on_visible = window_event_listener(
        ev::Custom::<web_sys::Event>::new("visibilitychange"),
        move |_| refresh(),
    );
    let on_focus = window_event_listener(ev::focus, move |_| refresh());
    on_cleanup(move || {
        on_visible.remove();
        on_focus.remove();
    });
}

#[component]
fn ReceiptsList(
    store: ReceiptsStore,
    tab: ReceiptsTab,
    tab_state: Memo<TabState>,
    filtered_rows: Memo<Vec<ReceiptRow>>,
    groups: Memo<Vec<kind::TableGroup>>,
    categories: condition::SearchCategories,
    details: Memo<Option<Vec<MetricRow>>>,
    reviewing: Memo<bool>,
    data: review::ReviewData,
    years: Years,
    count: Memo<Option<(usize, usize)>>,
) -> impl IntoView {
    let search = store.search;
    let total = Memo::new(move |_| {
        let filtering = search.with(filter::ReceiptSearch::has_any_filter);
        tab_state.with(|state| match state {
            TabState::Ready(data) => filtered_rows.with(|rows| ReceiptTotal {
                amounts: summary::header_summary(tab, rows, data.summary.as_ref(), filtering),
            }),
            _ => ReceiptTotal::default(),
        })
    });
    let filtered_empty = Memo::new(move |_| {
        count
            .get()
            .is_some_and(|(filtered, total)| is_filtered_empty(total, filtered))
    });
    let clear_filtered = move || {
        let has_years = !categories.years.read_untracked().is_empty();
        search.update(|state| state.clear(has_years));
    };

    move || {
        tab_state.with(|state| match state {
            TabState::Failed(message) => {
                let message = message.clone();
                view! {
                    <LoadRetry message=message on_retry=move || store.reload(tab) />
                }
                .into_any()
            }
            TabState::Ready(data) if data.rows.is_empty() => view! {
                <CsvEmptyState title=labels::RECEIPT_EMPTY_TITLE />
            }
            .into_any(),
            TabState::Ready(_) => view! {
                <section id="receipts-list">
                    {move || {
                        if reviewing.get() {
                            view! { <review::TradeReview data years /> }.into_any()
                        } else if filtered_empty.get() {
                            view! {
                                <AssetFilteredEmpty
                                    title=labels::RECEIPT_NO_MATCH_TITLE
                                    on_clear=clear_filtered
                                />
                            }.into_any()
                        } else {
                            let sort_order = store.sort_order.get();
                            view! {
                                <ReceiptTable
                                    tab=tab
                                    groups=groups
                                    total=total
                                    details=details
                                    sort_order=sort_order
                                    on_sort=Callback::new(move |()| {
                                        store.sort_order.set(sort_order.reversed());
                                    })
                                />
                            }.into_any()
                        }
                    }}
                </section>
            }
            .into_any(),
            TabState::Loading => view! {
                <ListSkeleton variant=ListSkeletonVariant::Table />
            }
            .into_any(),
        })
    }
}
