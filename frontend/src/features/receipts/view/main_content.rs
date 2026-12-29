use super::dividends::{ReviewYear, Years};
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
use crate::ui::empty_state::{CsvEmptyState, EmptyState};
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
        && matches!(state, TabState::Ready(data) if !data.truncated)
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
    let can_review = Memo::new(move |_| tab_state.with(|state| review_available(tab, state)));
    let reviewing = Memo::new(move |_| can_review.get() && review.get());
    let comparing = Memo::new(move |_| tab == ReceiptsTab::Dividend && reviewing.get());
    let (years, dividends) = dividend_comparison(tab_state, search, comparing);
    let filtered_rows = Memo::new(move |_| {
        tab_state.with(|state| match state {
            TabState::Ready(data) if !comparing.get() => {
                search.with(|s| s.filter_rows(tab, &data.rows))
            }
            _ => Vec::new(),
        })
    });

    let months = Memo::new(move |_| {
        if tab == ReceiptsTab::DomesticStock && reviewing.get() {
            filtered_rows.with(|rows| receipts::review::monthly_sales(rows))
        } else {
            Vec::new()
        }
    });
    let count = Memo::new(move |_| {
        tab_state.with(|state| match state {
            TabState::Ready(data) => Some((
                if comparing.get() {
                    dividends.read().count
                } else {
                    filtered_rows.with(Vec::len)
                },
                data.total.unwrap_or(data.rows.len()),
            )),
            _ => None,
        })
    });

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
        <Show when=move || tab_state.with(|state| !matches!(state, TabState::Failed(_)))>
            <SkeletonSearch>
                <div class="hidden lg:block" role="search" aria-label=labels::RECEIPT_SEARCH_REGION>
                    <ReceiptsSearchBar store=store tab=Signal::stored(tab) count=count comparing review_years=years>
                        <Show when=move || can_review.get()>
                            <review::ReviewSwitch review tab />
                        </Show>
                    </ReceiptsSearchBar>
                </div>
                <div class="receipts-mobile-search">
                    <ReceiptsMobileSearchEntry store=store count=count reviewing comparing />
                    <Show when=move || can_review.get()>
                        <div class="review-switch">
                            <review::ReviewSwitch review tab />
                            <Show when=move || comparing.get()><ReviewYear years /></Show>
                            <Show when=move || !comparing.get()><span class="text-cell text-text-muted">{move || months.with(|m| review::period_label(m))}</span></Show>
                        </div>
                    </Show>
                </div>
            </SkeletonSearch>
        </Show>
        <ReceiptsList
            store=store
            tab=tab
            tab_state=tab_state
            filtered_rows=filtered_rows
            is_empty=is_empty
            details=details
            reviewing
            data=if tab == ReceiptsTab::Dividend { review::ReviewData::Dividends(dividends, years) } else { review::ReviewData::Sales(months) }
            count
        />
    }
}

fn dividend_comparison(
    tab_state: Memo<TabState>,
    search: RwSignal<filter::ReceiptSearch>,
    comparing: Memo<bool>,
) -> (Years, Memo<dividend_review::Review>) {
    let today = crate::ui::format::today_jst().unwrap_or_default();
    let years = Years::new(tab_state, today.0);
    let dividends = Memo::new(move |_| {
        if comparing.get()
            && let TabState::Ready(data) = &*tab_state.read()
        {
            dividend_review::monthly_dividends(
                &data.rows,
                &search.read(),
                years.selected.get(),
                (today.0, today.1),
            )
        } else {
            dividend_review::Review::default()
        }
    });
    (years, dividends)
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
    is_empty: Memo<bool>,
    details: Memo<Option<Vec<MetricRow>>>,
    reviewing: Memo<bool>,
    data: review::ReviewData,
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
    let query = Memo::new(move |_| match tab {
        ReceiptsTab::DomesticStock => String::new(),
        ReceiptsTab::Dividend | ReceiptsTab::MutualFund => {
            search.with(|s| s.selected_queries.securities.clone())
        }
    });
    let groups = Memo::new(move |_| {
        tab_state.with(|state| match state {
            TabState::Ready(data) => tab.table_groups(
                &filtered_rows.read(),
                &data.rows,
                &query.read(),
                store.sort_order.get(),
            ),
            _ => Vec::new(),
        })
    });
    let filtered_empty = Memo::new(move |_| {
        count
            .get()
            .is_some_and(|(filtered, total)| is_filtered_empty(total, filtered))
    });
    let clear_filtered = move || {
        let has_years = tab_state.with_untracked(|state| {
            matches!(state, TabState::Ready(data) if !filter::search_categories(tab, &data.rows).years.is_empty())
        });
        search.update(|state| {
            state.clear_visible(
                has_years,
                tab == ReceiptsTab::Dividend && reviewing.get_untracked(),
            );
        });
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
            TabState::Ready(_) if is_empty.get() => view! {
                <CsvEmptyState title=labels::NO_DATA />
            }
            .into_any(),
            TabState::Ready(_) => view! {
                <section id="receipts-list">
                    {move || {
                        if filtered_empty.get() {
                            if tab == ReceiptsTab::Dividend && reviewing.get() && search.with(|s| s.query.is_empty()) {
                                return view! {
                                    <EmptyState title=labels::NO_COMPARISON_PAYMENTS framed=true />
                                }.into_any();
                            }
                            view! {
                                <AssetFilteredEmpty
                                    title=labels::RECEIPT_NO_MATCH_TITLE
                                    on_clear=clear_filtered
                                />
                            }.into_any()
                        } else if reviewing.get() {
                            view! { <review::TradeReview data /> }.into_any()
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
