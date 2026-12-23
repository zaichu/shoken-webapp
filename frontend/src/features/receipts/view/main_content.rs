use crate::features::receipts;
use crate::features::receipts::dividend_info;
use crate::features::receipts::dividend_info::{DividendInfoStore, DividendSummarySection};
use crate::features::receipts::filter;
use crate::features::receipts::kind;
use crate::features::receipts::view::{ReceiptTable, SummaryStrip};
use crate::features::receipts::view::{ReceiptsMobileSearchEntry, ReceiptsSearchBar};
use crate::features::receipts::{ReceiptRow, ReceiptTabData, ReceiptsStore, ReceiptsTab, TabState};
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
    tab == ReceiptsTab::Dividend && !dividend_info::search_security_code(filtered, query).is_empty()
}

// 絞り込みで全行が消えたか。空データと区別し、表の代わりの空パネルの表示に使う
pub(crate) const fn is_filtered_empty(total_len: usize, filtered_len: usize) -> bool {
    total_len > 0 && filtered_len == 0
}

#[component]
#[expect(
    clippy::too_many_lines,
    reason = "splitting the function is handled separately"
)]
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
        let (query, account) =
            search.with(|state| (state.query.clone(), state.selected_queries.accounts.clone()));
        tab_state.with(|state| match state {
            TabState::Ready(data) => filter::filter_by_account_selection(
                &filter::filter_receipts(tab, &data.rows, &query),
                &account,
            ),
            _ => Vec::new(),
        })
    });

    if let Some(info) = dividend_info {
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

    let is_empty = Memo::new(move |_| {
        tab_state.with(|state| matches!(state, TabState::Ready(data) if data.rows.is_empty()))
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
        filtered_rows.with(|rows| Some(kind::dividend_totals(rows)))
    });
    let header = Memo::new(move |_| {
        if show_dividend_info.with(|show| *show) {
            return None;
        }
        let filtering = search.with(super::super::filter::ReceiptSearch::has_any_filter);
        tab_state.with(|state| match state {
            TabState::Ready(data) => {
                Some(crate::features::receipts::view::summary::header_summary(
                    tab,
                    &ReceiptTabData {
                        rows: filtered_rows.with(std::clone::Clone::clone),
                        total: None,
                        summary: data.summary.clone(),
                        truncated: false,
                    },
                    filtering,
                ))
            }
            _ => None,
        })
    });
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
    // 帯に出す小さな期間
    let period = Memo::new(move |_| {
        filtered_rows.with(|rows| {
            crate::features::receipts::view::summary::period_note_short(rows)
                .into_iter()
                .collect::<Vec<String>>()
        })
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
        // 帯と注記。読み込み中や空のときは出さない
        {move || {
            let ready =
                tab_state.with(|state| matches!(state, TabState::Ready(_))) && !is_empty.get();
            if !ready {
                return ().into_any();
            }
            view! {
                <div class="receipts-mobile-summary-order">
                <SkeletonSummary>
                    <section id="receipts-summary">
                            {move || {
                                if show_dividend_info.get() {
                                    let Some(info) = dividend_info else {
                                        return ().into_any();
                                    };
                                    let Some(totals) = dividend_totals_val.get() else {
                                        return ().into_any();
                                    };
                                    let period_text = period
                                        .get()
                                        .first()
                                        .cloned()
                                        .unwrap_or_default();
                                    view! {
                                        <DividendSummarySection
                                            store=info
                                            totals=totals
                                            period=period_text.clone()
                                        />
                                    }
                                        .into_any()
                                } else {
                                    let period_text = period
                                        .get()
                                        .first()
                                        .cloned()
                                        .unwrap_or_default();
                                    header
                                        .get()
                                        .map(|items| {
                                            view! {
                                                <SummaryStrip tab=tab items=items period=period_text.clone() />
                                            }
                                        })
                                        .into_any()
                                }
                            }}
                        </section>
                    </SkeletonSummary>
                </div>
            }
                .into_any()
        }}
        // 検索欄は帯と表の間に固定で置く(読み込み中や空でも操作できるようにする)
        // 件数は条件の行の右だけに出す(帯の下との重複を避ける)
        <SkeletonSearch>
            <div class="hidden lg:block" role="search" aria-label=labels::RECEIPT_SEARCH_REGION>
                <ReceiptsSearchBar store=store tab=Signal::stored(tab) />
            </div>
            <div class="receipts-mobile-search">
                <ReceiptsMobileSearchEntry store=store />
            </div>
        </SkeletonSearch>
        {move || {
            tab_state.with(|state| match state {
                TabState::Failed(message) => {
                    let retry_store = store;
                    let message = message.clone();
                    view! {
                        <LoadRetry message=message on_retry=move || retry_store.reload(tab) />
                    }
                        .into_any()
                }
                TabState::Ready(_) if is_empty.get() => {
                view! {
                    <EmptyState
                        title=labels::NO_DATA
                        icon=EmptyStateIcon::Tray
                    >
                        <LinkButton
                            variant=ButtonVariant::Primary(ButtonSize::Md)
                            href=crate::urls::csv_href_from_receipts()
                        >
                            {labels::CSV_IMPORT}
                        </LinkButton>
                    </EmptyState>
                }
                    .into_any()
            }
            TabState::Ready(_) => {
                view! {
                    <section id="receipts-list">
                        {move || {
                            // 絞り込み0件のときは見出しだけの表を出さず、空パネルだけにする
                            if filtered_empty.get() {
                                view! {
                                    <AssetFilteredEmpty
                                        title=labels::RECEIPT_NO_MATCH_TITLE
                                        on_clear=clear_filtered
                                    />
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <ReceiptTable
                                        tab=tab
                                        rows=filtered_rows.get()
                                        all_rows=all_rows.get()
                                        query=search.with(|s| s.selected_queries.securities.clone())
                                        expanded_ids=store.expanded
                                        compact_mobile=true
                                        sort_order=store.sort_order.get()
                                    />
                                }
                                    .into_any()
                            }
                        }}
                    </section>
                }
                    .into_any()
            }
            TabState::Loading => view! { <ListSkeleton variant=ListSkeletonVariant::Table /> }.into_any(),
        })}}
    }
}
