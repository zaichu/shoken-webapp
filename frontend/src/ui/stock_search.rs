use crate::ui::amount::{Amount, AmountKind};
use crate::ui::badge::{self, Badge, BadgeVariant};
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::card::{self, CardVariant};
use crate::ui::disclosure::{DisclosureStyle, DisclosureToggle};
use crate::ui::empty_state::{self, EmptyStateIcon};
use crate::ui::labels;
use crate::ui::list_row::{ListRow, RowSelection};
use crate::ui::search_controls;
use crate::ui::state::{BannerPad, ErrorBanner, LoadRetry, RetryPad};
use crate::ui::summary::SummaryTone;
use leptos::prelude::*;

pub(crate) const STOCK_LINKS: &[(&str, &str)] = &[
    (
        labels::STOCK_LINK_RAKUTEN,
        "https://www.rakuten-sec.co.jp/web/market/search/quote.html?ric={code}.T",
    ),
    (
        labels::STOCK_LINK_KABUTAN,
        "https://kabutan.jp/stock/?code={code}",
    ),
    (
        labels::STOCK_LINK_YAHOO,
        "https://finance.yahoo.co.jp/quote/{code}",
    ),
    (
        labels::STOCK_LINK_SBI,
        "https://site3.sbisec.co.jp/ETGate/?_ControlID=WPLETsiR001Control&_DataStoreID=DSWPLETsiR001Control&_PageID=WPLETsiR001Ilst10&_ActionID=getDetailOfStockPriceJP&s_rkbn=1&i_stock_sec=%94%43%93%56%93%B0&i_dom_flg=1&i_exchange_code=JPN&i_output_type=0&stock_sec_code_mul={code}",
    ),
    (
        labels::STOCK_LINK_NIKKEI,
        "https://www.nikkei.com/nkd/company/?scode={code}",
    ),
    (
        labels::STOCK_LINK_BUFFETT,
        "https://www.buffett-code.com/company/{code}",
    ),
    (
        labels::STOCK_LINK_MINKABU,
        "https://minkabu.jp/stock/{code}/",
    ),
    (labels::STOCK_LINK_IR_BANK, "https://irbank.net/{code}"),
    (
        labels::STOCK_LINK_SCOUTER,
        "https://monex.ifis.co.jp/index.php?sa=report_index&bcode={code}",
    ),
    (
        labels::STOCK_LINK_ZAIMANI,
        "https://zaimani.com/search/?_sf_s={code}",
    ),
    (
        labels::STOCK_LINK_JPX,
        "https://jpx-explorer.com/ja-JP/{code}-TSE",
    ),
];

#[component]
pub fn SearchBar(
    stock_code: RwSignal<String>,
    loading: Signal<bool>,
    on_submit: impl Fn(web_sys::SubmitEvent) + Send + Sync + 'static,
    on_enter: Callback<()>,
    on_composing: Callback<bool>,
) -> impl IntoView {
    view! {
        <div class="py-2 lg:py-0 lg:pb-4" role="search" aria-label=labels::STOCK_SEARCH_TITLE>
            <form on:submit=on_submit class="w-full">
                <search_controls::SearchBox icon_size="h-5 w-5 lg:h-4 lg:w-4">
                    <search_controls::SearchTextInput
                        placeholder=labels::search_placeholder(labels::STOCK_SEARCH_TARGET)
                        disabled=Signal::derive(move || loading.get())
                        value=move || stock_code.get()
                        on_input=move |value| stock_code.set(value)
                        on_enter=on_enter
                        on_composing=on_composing
                    />
                </search_controls::SearchBox>
            </form>
        </div>
    }
}

#[component]
pub fn RefreshError(message: String) -> impl IntoView {
    view! { <ErrorBanner message=message pad=BannerPad::Flat /> }
}

#[component]
pub fn BalanceError(
    message: String,
    on_retry: impl Fn() + Send + Sync + Copy + 'static,
) -> impl IntoView {
    view! { <LoadRetry message=message pad=RetryPad::Tight on_retry=on_retry /> }
}

#[component]
pub fn EmptySearch(title: &'static str) -> impl IntoView {
    view! {
        <empty_state::EmptyState
            class="py-10"
            title=title
            icon=EmptyStateIcon::Search
        />
    }
}

pub struct StockPrice {
    pub current: String,
    pub day_change: String,
    pub day_tone: SummaryTone,
    pub as_of: String,
}

pub fn use_pc_width() -> RwSignal<bool> {
    let pc = RwSignal::new(crate::ui::dialog::is_pc_width());
    let resize = window_event_listener(leptos::ev::resize, move |_| {
        let next = crate::ui::dialog::is_pc_width();
        if pc.get_untracked() != next {
            pc.set(next);
        }
    });
    on_cleanup(move || drop(resize));
    pc
}

#[component]
pub fn StockDetail(children: Children) -> impl IntoView {
    view! {
        <div class="asset-list-surface stock-detail min-w-0">
            {children()}
        </div>
    }
}

#[component]
pub fn StockHeading(
    name: String,
    code: String,
    meta: String,
    price: Option<StockPrice>,
) -> impl IntoView {
    view! {
        <div class="mb-5 border-b border-border pt-2 pb-4 lg:mb-0 lg:flex lg:items-end lg:justify-between lg:gap-4 lg:pt-0">
            <div class="min-w-0">
                <h2
                    tabindex="-1"
                    data-testid="stock-search-result-heading"
                    class="flex items-baseline gap-2.5 focus:outline-none"
                >
                    <span class="shrink-0 text-text-soft">{code}</span>
                    <span class="min-w-0 wrap-anywhere text-page-title font-bold leading-tight text-text-deep">{name}</span>
                </h2>
                {(!meta.is_empty()).then(|| view! {
                    <p class="stock-meta">{meta}</p>
                })}
            </div>
            {price.map(|price| view! {
                <p class="mt-3 flex flex-wrap items-baseline gap-x-2.5 lg:mt-0 lg:shrink-0 lg:max-w-1/2 lg:justify-end font-bold text-text-deep" data-testid="stock-price">
                    <span class="sr-only">{labels::CURRENT_PRICE}</span>
                    <Amount text=price.current class="text-summary-secondary" />
                    <span class="sr-only">{labels::DAY_CHANGE}</span>
                    <Amount kind=AmountKind::Delta text=price.day_change tone=price.day_tone />
                    <span class="text-label font-normal text-text-soft">{price.as_of}</span>
                </p>
            })}
        </div>
    }
}

fn stock_link(name: &'static str, href: String) -> impl IntoView {
    view! {
        <a
            class="flex min-h-11 items-center justify-between gap-1 border-b border-border lg:min-h-8.5 lg:justify-start lg:gap-1.5 lg:border-0 text-body text-info underline-offset-2 hover:text-info-deep hover:underline"
            href=href
            target="_blank"
            rel="noopener noreferrer"
            aria-label=labels::stock_search_new_tab(name)
        >
            <span class="min-w-0 wrap-anywhere">{name}</span>
            <svg
                aria-hidden="true"
                class="h-3.5 w-3.5 shrink-0"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
            >
                <path d="M7 17 17 7M7 7h10v10" />
            </svg>
        </a>
    }
}

#[component]
pub fn StockInfoLinks(links: Vec<(&'static str, String)>, pc: bool) -> impl IntoView {
    if !pc {
        return view! {
            <section>
                <h2 class="mb-1 text-heading font-bold text-text-deep">{labels::STOCK_LINKS_TITLE}</h2>
                <div class="grid grid-cols-2 gap-x-6" data-testid="stock-links">
                    {links.into_iter().map(|(name, href)| stock_link(name, href)).collect_view()}
                </div>
            </section>
        }.into_any();
    }
    let groups: [(&str, &[&str]); 3] = [
        (
            labels::STOCK_BROKERS,
            &[labels::STOCK_LINK_RAKUTEN, labels::STOCK_LINK_SBI],
        ),
        (
            labels::STOCK_NEWS,
            &[
                labels::STOCK_LINK_YAHOO,
                labels::STOCK_LINK_KABUTAN,
                labels::STOCK_LINK_MINKABU,
                labels::STOCK_LINK_NIKKEI,
            ],
        ),
        (
            labels::STOCK_ANALYSIS,
            &[
                labels::STOCK_LINK_BUFFETT,
                labels::STOCK_LINK_IR_BANK,
                labels::STOCK_LINK_SCOUTER,
                labels::STOCK_LINK_ZAIMANI,
                labels::STOCK_LINK_JPX,
            ],
        ),
    ];
    view! {
        <section class="stock-columns pt-5" aria-label=labels::STOCK_LINKS_TITLE data-testid="stock-links">
            {groups.into_iter().map(|(title, names)| view! {
                <div>
                    <h2 class="mb-1.5 text-body font-bold">{title}</h2>
                    <div class:stock-link-grid=(names.len() > 2)>
                        {names.iter().filter_map(|name| {
                            let (_, href) = links.iter().find(|(label, _)| label == name)?;
                            Some(stock_link(name, href.clone()))
                        }).collect_view()}
                    </div>
                </div>
            }).collect_view()}
        </section>
    }.into_any()
}

#[component]
pub fn HoldingSection(children: Children) -> impl IntoView {
    view! {
        <section aria-label=labels::STOCK_HOLDING_SECTION class="mb-7 lg:mb-0 lg:border-b lg:border-border lg:pt-5 lg:pb-5.5">
            <h2 class="mb-3 text-heading font-bold text-text-deep lg:sr-only">
                {labels::STOCK_HOLDING_SECTION}
            </h2>
            {children()}
        </section>
    }
}

#[component]
pub fn HoldingColumn(title: &'static str, children: Children) -> impl IntoView {
    view! {
        <div>
            <h3 class="mb-1.5 text-body font-bold">{title}</h3>
            <dl class="holding-rows">{children()}</dl>
        </div>
    }
}

#[component]
pub fn HoldingTotalHeading() -> impl IntoView {
    view! {
        <h3 class="mb-2 text-body font-bold text-text-deep">
            {labels::STOCK_HOLDING_TOTAL}
        </h3>
    }
}

#[component]
pub fn HoldingAccounts(children: Children) -> impl IntoView {
    view! { <div class="mt-4 space-y-3">{children()}</div> }
}

#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub fn HoldingAccount(
    #[prop(into)] label: String,
    #[prop(into)] details_id: String,
    #[prop(into)] expanded: Signal<bool>,
    on_toggle: impl Fn() + Send + Sync + 'static,
    children: Children,
) -> impl IntoView {
    let controls = details_id.clone();
    let button_id = format!("{details_id}-button");
    let badge_label = label.clone();
    view! {
        <card::Card variant=CardVariant::Group class="bg-surface".to_string()>
            <DisclosureToggle
                id=button_id.clone()
                style=DisclosureStyle::GroupCard
                expanded=expanded
                controls=controls.clone()
                testid="holding-account-toggle"
                hint=true
                on_toggle=on_toggle
            >
                <span class="flex min-w-0 flex-1 items-center gap-2">
                    <badge::AccountBadge label=badge_label />
                </span>
            </DisclosureToggle>
            <div
                id=controls
                role="region"
                aria-labelledby=button_id
                hidden=move || !expanded.get()
                data-testid="holding-account-details"
                class="px-3 pb-2"
            >
                {children()}
            </div>
        </card::Card>
    }
}

#[component]
pub fn HoldingAccountsLabel(#[prop(into)] text: String) -> impl IntoView {
    view! { <p class="mb-2 text-body font-bold text-text-deep">{text}</p> }
}

/// 候補の1行。資産管理の表と同じ中身をPCとスマホで出し分ける
#[derive(Clone, Debug, PartialEq)]
pub struct CandidateRow {
    pub code: String,
    pub name: String,
    pub price_text: String,
    pub day_change_text: String,
    pub day_change_tone: SummaryTone,
    pub held: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CandidateTableRow {
    pub row: CandidateRow,
    pub name_parts: Vec<(String, bool)>,
    pub code_parts: Vec<(String, bool)>,
}

#[component]
fn HighlightedText(parts: Vec<(String, bool)>) -> impl IntoView {
    view! {
        <>
            {parts
                .into_iter()
                .map(|(text, matched)| {
                    if matched {
                        view! { <b>{text}</b> }.into_any()
                    } else {
                        view! { {text} }.into_any()
                    }
                })
                .collect_view()}
        </>
    }
}

#[component]
pub fn CandidatesCount(total: u64) -> impl IntoView {
    view! {
        <div class="flex flex-wrap items-end justify-between lg:contents">
            <p class="receipts-search-count" data-testid="stock-candidates-count" tabindex="-1">
                <b>{labels::count(usize::try_from(total).unwrap_or(usize::MAX))}</b>
            </p>
            <span class="receipts-search-count lg:hidden">{labels::PRICE_AND_DAY_CHANGE}</span>
        </div>
    }
}

#[component]
pub fn CandidatesShowMore(
    truncated: bool,
    loading: Signal<bool>,
    on_more: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <Show when=move || truncated>
            <div class="mt-4 flex justify-center">
                <Button
                    variant=ButtonVariant::Secondary(ButtonSize::Sm)
                    testid="stock-candidates-show-more"
                    disabled=loading
                    on_click=move |_| on_more()
                >
                    {labels::STOCK_SEARCH_SHOW_MORE}
                </Button>
            </div>
        </Show>
    }
}

fn candidate_row_inner_action(target: Option<web_sys::EventTarget>) -> bool {
    use wasm_bindgen::JsCast;
    target
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|element| element.closest("a[href],button").ok().flatten())
        .is_some()
}

fn candidate_row_dialog_key(key: &str) -> bool {
    key == "Enter" || key == " "
}

fn candidate_href(code: &str) -> String {
    format!("/search?code={}", urlencoding::encode(code))
}

#[component]
fn HeldBadge() -> impl IntoView {
    view! { <Badge variant=BadgeVariant::Positive>{labels::DIVIDEND_HELD_BADGE}</Badge> }
}

#[component]
fn CandidateTableItem(item: CandidateTableRow, href: String) -> impl IntoView {
    let CandidateTableRow {
        row,
        name_parts,
        code_parts,
    } = item;
    let selection = RowSelection::default();
    let link = NodeRef::<leptos::html::A>::new();
    let open = move || {
        // リンクのクリックが行へ伝わるので、行のハンドラを抜けてから開く。
        queue_microtask(move || {
            if let Some(link) = link.get_untracked() {
                link.click();
            }
        });
    };
    view! {
        <tr
            tabindex="0"
            class="cursor-pointer focus-visible:bg-surface-sunken focus-visible:outline-2 focus-visible:outline-info-focus"
            data-testid="stock-candidate-row"
            on:mousedown=move |event| selection.begin(&event)
            on:click=move |event| {
                if selection.selected_text(&event) || candidate_row_inner_action(event.target()) {
                    return;
                }
                open();
            }
            on:keydown=move |event| {
                if !candidate_row_dialog_key(&event.key()) {
                    return;
                }
                if candidate_row_inner_action(event.target()) {
                    return;
                }
                event.prevent_default();
                open();
            }
        >
            <td class="col-text">
                <HighlightedText parts=code_parts />
            </td>
            <td class="asset-name-cell col-text" title=row.name>
                <a node_ref=link href=href class="block min-h-6 w-fit max-w-full truncate leading-6 underline-offset-2 hover:underline">
                    <HighlightedText parts=name_parts />
                </a>
            </td>
            <td class="col-text">{row.held.then(|| view! { <HeldBadge /> })}</td>
            <td class="col-num">
                <Amount text=row.price_text />
            </td>
            <td class="col-num">
                <Amount
                    kind=AmountKind::Delta
                    text=row.day_change_text
                    tone=row.day_change_tone
                    class="font-bold"
                />
            </td>
        </tr>
    }
}

#[component]
fn CandidateListItem(item: CandidateTableRow) -> impl IntoView {
    let CandidateTableRow {
        row,
        name_parts,
        code_parts,
    } = item;
    view! {
        <li class="list-row-item" data-testid="stock-candidate-row">
            <a class="list-row-action" href=candidate_href(&row.code)>
                    <ListRow
                        name=view! {
                            <span class="list-row-code"><HighlightedText parts=code_parts /></span>
                            <HighlightedText parts=name_parts />
                        }
                        primary=view! { <Amount text=row.price_text /> }
                        meta=row.held.then(|| view! { <HeldBadge /> })
                        secondary=view! {
                            <Amount kind=AmountKind::Delta text=row.day_change_text tone=row.day_change_tone />
                        }
                    />
            </a>
        </li>
    }
}

#[component]
pub fn StockSideList(
    title: &'static str,
    rows: Vec<CandidateTableRow>,
    total: u64,
    selected: Memo<String>,
    detail_href: impl Fn(&str) -> String,
) -> impl IntoView {
    let list = NodeRef::<leptos::html::Ul>::new();
    Effect::new(move |_| {
        let code = selected.get();
        let Some(list) = list.get() else { return };
        if let Some(top) = crate::app::list_state().and_then(|value| value.parse().ok()) {
            list.set_scroll_top(top);
        } else if let Ok(Some(row)) = list.query_selector(&format!("[data-code='{code}']"))
            && let Ok(row) = wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(row)
        {
            let bottom = row.offset_top() + row.offset_height();
            if row.offset_top() < list.scroll_top() {
                list.set_scroll_top(row.offset_top());
            } else if bottom > list.scroll_top() + list.client_height() {
                list.set_scroll_top(bottom - list.client_height());
            }
        }
        crate::app::save_list_state(list.scroll_top().to_string());
    });
    view! {
        <aside class="asset-list-surface stock-side" aria-label=title>
            <div class="flex items-baseline justify-between border-b border-border px-4 pt-3 pb-2.5">
                <h2 class="text-body font-bold">{title}</h2>
                <span class="text-label text-text-soft">{labels::count(usize::try_from(total).unwrap_or(usize::MAX))}</span>
            </div>
            <ul class="stock-side-list" node_ref=list on:scroll=move |_| {
                if let Some(list) = list.get_untracked() {
                    crate::app::save_list_state(list.scroll_top().to_string());
                }
            }>
                {rows.into_iter().map(|item| {
                    let row = item.row;
                    let code = row.code.clone();
                    let name = row.name.clone();
                    let href = detail_href(&code);
                    view! {
                        <li class="list-row-item" data-code=row.code>
                            <a class="list-row-action" href=href title=name
                                aria-current=move || selected.with(|selected| (selected == &code).then_some("true"))>
                                <ListRow
                                    name=row.name
                                    primary=view! { <Amount text=row.price_text /> }
                                    meta=row.code.clone()
                                    secondary=view! {
                                        <Amount kind=AmountKind::Delta text=row.day_change_text tone=row.day_change_tone />
                                    }
                                />
                            </a>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </aside>
    }
}

#[component]
pub fn CandidatesTable(
    rows: Vec<CandidateTableRow>,
    detail_href: impl Fn(&str) -> String,
    total: u64,
    truncated: bool,
    loading: Signal<bool>,
    on_more: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let table_rows = rows.clone();
    view! {
        <CandidatesCount total=total />
        <div class="asset-list-surface hidden lg:block" data-testid="stock-candidates-table">
            <table class="asset-table stock-candidates">
                <thead>
                    <tr>
                        <th scope="col" class="col-text">{labels::CODE_COLUMN}</th>
                        <th scope="col" class="col-text">{labels::SECURITY_NAME}</th>
                        <th scope="col" class="col-text">{labels::STOCK_SEARCH_HELD_COLUMN}</th>
                        <th scope="col" class="col-num">{labels::CURRENT_PRICE}</th>
                        <th scope="col" class="col-num">{labels::DAY_CHANGE}</th>
                    </tr>
                </thead>
                <tbody>
                    {table_rows
                        .into_iter()
                        .map(|item| {
                            let href = detail_href(&item.row.code);
                            view! { <CandidateTableItem item=item href=href /> }
                        })
                        .collect_view()}
                </tbody>
            </table>
        </div>
        <div class="asset-list-surface page-bleed lg:hidden">
            <ul class="asset-compact-list" data-testid="stock-candidates-list">
                {rows
                    .into_iter()
                    .map(|item| view! { <CandidateListItem item=item /> })
                    .collect_view()}
            </ul>
        </div>
        <CandidatesShowMore truncated=truncated loading=loading on_more=on_more />
    }
}
