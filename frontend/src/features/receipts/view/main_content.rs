use crate::features::receipts;
use crate::features::receipts::dividend_info;
use crate::features::receipts::dividend_info::{DividendInfoStore, DividendSummarySection};
use crate::features::receipts::filter;
use crate::features::receipts::kind;
use crate::features::receipts::view::{ReceiptTable, SummaryStrip, summary};
use crate::features::receipts::view::{ReceiptsMobileSearchEntry, ReceiptsSearchBar};
use crate::features::receipts::{ReceiptRow, ReceiptsStore, ReceiptsTab, TabState};
use crate::session;
use crate::ui::asset_balance::AssetFilteredEmpty;
use crate::ui::button::{ButtonSize, ButtonVariant, LinkButton};
use crate::ui::empty_state::{EmptyState, EmptyStateIcon};
use crate::ui::labels;
use crate::ui::page_skeleton::{SkeletonSearch, SkeletonSummary};
use crate::ui::state::{
    Alert, AlertVariant, BannerPad, ErrorBanner, ListSkeleton, ListSkeletonVariant, LoadRetry,
};
use leptos::ev;
use leptos::prelude::*;

// 絞り込み結果から配当情報カードへ切り替える条件。検索語が銘柄に定まるときだけ置き換える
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

#[component]
pub fn ReceiptsMainContent(store: ReceiptsStore, tab: ReceiptsTab) -> impl IntoView {
    let search = store.search;

    let dividend_info = (tab == ReceiptsTab::Dividend).then(|| {
        let session = session::use_session();
        DividendInfoStore::new(session)
    });

    // タブの取得結果は1か所で受け、絞り込み結果は1つの Memo で共有する。
    // 判定・集計・期間・件数・表がそれぞれ複製・再実行しないようにする
    let tab_state = Memo::new(move |_| store.tab_state(tab));
    let filtered_rows = Memo::new(move |_| {
        tab_state.with(|state| match state {
            TabState::Ready(data) => search.with(|s| s.filter_rows(tab, &data.rows)),
            _ => Vec::new(),
        })
    });

    let count = Memo::new(move |_| {
        tab_state.with(|state| match state {
            TabState::Ready(data) => Some((
                filtered_rows.with(Vec::len),
                data.total.unwrap_or(data.rows.len()),
            )),
            _ => None,
        })
    });

    if let Some(info) = dividend_info {
        watch_dividend_info(info, search, filtered_rows);
    }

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
        <ReceiptsSummary
            tab=tab
            search=search
            tab_state=tab_state
            filtered_rows=filtered_rows
            is_empty=is_empty
            dividend_info=dividend_info
        />
        // 検索欄は帯と表の間に固定で置く(読み込み中や空でも操作できるようにする)
        // 件数は条件の行の右だけに出す(帯の下との重複を避ける)
        <SkeletonSearch>
            <div class="hidden lg:block" role="search" aria-label=labels::RECEIPT_SEARCH_REGION>
                <ReceiptsSearchBar store=store tab=Signal::stored(tab) count=count />
            </div>
            <div class="receipts-mobile-search">
                <ReceiptsMobileSearchEntry store=store count=count />
            </div>
        </SkeletonSearch>
        <ReceiptsList
            store=store
            tab=tab
            tab_state=tab_state
            filtered_rows=filtered_rows
            is_empty=is_empty
        />
    }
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
fn ReceiptsSummary(
    tab: ReceiptsTab,
    search: RwSignal<filter::ReceiptSearch>,
    tab_state: Memo<TabState>,
    filtered_rows: Memo<Vec<ReceiptRow>>,
    is_empty: Memo<bool>,
    dividend_info: Option<DividendInfoStore>,
) -> impl IntoView {
    let max_digits = Memo::new(move |_| {
        tab_state.with(|state| match state {
            TabState::Ready(data) => crate::ui::summary::amount_digits(
                summary::header_summary(tab, &data.rows, data.summary.as_ref(), false)
                    .into_iter()
                    .map(|(_, amount, _)| amount),
            ),
            _ => 0,
        })
    });
    let show_dividend_info = Memo::new(move |_| {
        dividend_info.is_some()
            && filtered_rows.with(|rows| {
                show_dividend_section(tab, rows, &search.with(|state| state.query.clone()))
            })
    });
    let dividend_totals_val = Memo::new(move |_| {
        if !show_dividend_info.with(|show| *show) {
            return None;
        }
        filtered_rows.with(|rows| {
            Some((
                kind::dividend_totals(rows),
                dividend_info::dividend_accounts(rows),
            ))
        })
    });
    let header = Memo::new(move |_| {
        if show_dividend_info.with(|show| *show) {
            return None;
        }
        let filtering = search.with(filter::ReceiptSearch::has_any_filter);
        tab_state.with(|state| match state {
            TabState::Ready(data) => filtered_rows.with(|rows| {
                Some(summary::header_summary(
                    tab,
                    rows,
                    data.summary.as_ref(),
                    filtering,
                ))
            }),
            _ => None,
        })
    });
    let period = Memo::new(move |_| {
        filtered_rows.with(|rows| summary::period_note_short(rows).unwrap_or_default())
    });

    move || {
        let ready = tab_state.with(|state| matches!(state, TabState::Ready(_))) && !is_empty.get();
        if !ready {
            return ().into_any();
        }
        view! {
            <div class="receipts-mobile-summary-order">
                <SkeletonSummary>
                    <section id="receipts-summary">
                        {move || {
                            let period_text = period.get();
                            let digits = max_digits.get();
                            if show_dividend_info.get() {
                                let Some(info) = dividend_info else {
                                    return ().into_any();
                                };
                                let Some((totals, accounts)) = dividend_totals_val.get() else {
                                    return ().into_any();
                                };
                                view! {
                                    <DividendSummarySection max_digits=digits store=info totals=totals accounts=accounts period=period_text />
                                }.into_any()
                            } else {
                                let items = header.get();
                                items.map(|items| {
                                    view! { <SummaryStrip max_digits=digits tab=tab items=items period=period_text /> }
                                }).into_any()
                            }
                        }}
                    </section>
                </SkeletonSummary>
            </div>
        }
        .into_any()
    }
}

#[component]
fn ReceiptsList(
    store: ReceiptsStore,
    tab: ReceiptsTab,
    tab_state: Memo<TabState>,
    filtered_rows: Memo<Vec<ReceiptRow>>,
    is_empty: Memo<bool>,
) -> impl IntoView {
    let search = store.search;
    let all_rows = Memo::new(move |_| {
        tab_state.with(|state| match state {
            TabState::Ready(data) => data.rows.clone(),
            _ => Vec::new(),
        })
    });
    let filtered_empty = Memo::new(move |_| {
        is_filtered_empty(all_rows.with(Vec::len), filtered_rows.with(Vec::len))
    });
    let clear_filtered = move || {
        let rows = all_rows.get_untracked();
        let has_years = !filter::search_categories(tab, &rows).years.is_empty();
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
            TabState::Ready(_) if is_empty.get() => view! {
                <EmptyState title=labels::NO_DATA icon=EmptyStateIcon::Tray>
                    <LinkButton
                        variant=ButtonVariant::Primary(ButtonSize::Md)
                        href="/csv"
                    >
                        {labels::CSV_IMPORT}
                    </LinkButton>
                </EmptyState>
            }
            .into_any(),
            TabState::Ready(_) => view! {
                <section id="receipts-list">
                    {move || {
                        if filtered_empty.get() {
                            view! {
                                <AssetFilteredEmpty
                                    title=labels::RECEIPT_NO_MATCH_TITLE
                                    on_clear=clear_filtered
                                />
                            }.into_any()
                        } else {
                            let rows = filtered_rows.get();
                            let all_rows = all_rows.get();
                            let query = search.with(|s| s.selected_queries.securities.clone());
                            let sort_order = store.sort_order.get();
                            view! {
                                <ReceiptTable
                                    tab=tab
                                    rows=rows
                                    all_rows=all_rows
                                    query=query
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
