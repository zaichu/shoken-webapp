use crate::ui::amount::{self, Amount, AmountKind};
use crate::ui::badge::{self, Badge, BadgeVariant};
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::card::{self, CardVariant};
use crate::ui::disclosure::{ChevronIcon, DisclosureStyle, DisclosureToggle};
use crate::ui::empty_state::{self, EmptyStateIcon};
use crate::ui::labels;
use crate::ui::search_controls;
use crate::ui::state::{BannerPad, ErrorBanner, LoadRetry, RetryPad};
use leptos::prelude::*;

/// 外部リンクのうち常時出す件数(楽天証券・株探・Yahoo! Finance)。残りは折りたたむ
const VISIBLE_LINK_COUNT: usize = 3;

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
                    <search_controls::SearchSubmitButton
                        disabled=move || loading.get() || stock_code.get().is_empty()
                        loading=move || loading.get()
                        label=labels::STOCK_SEARCH_ACTION
                        loading_label=labels::SEARCH_LOADING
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

#[component]
pub fn StockInfoCard(
    name: String,
    code: String,
    meta: [(&'static str, String); 4],
    current_price: String,
    day_change: String,
    day_negative: bool,
    day_positive: bool,
    price_as_of: String,
    links: Vec<(&'static str, String)>,
) -> impl IntoView {
    view! {
        <div>
            <card::Card variant=CardVariant::Panel class="mb-6 overflow-hidden">
                <div class="border-b border-ink/10 bg-ink px-4 py-4 text-page sm:px-5">
                    <div class="flex flex-wrap items-center justify-between gap-3">
                        <h2
                            tabindex="-1"
                            data-testid="stock-search-result-heading"
                            class="min-w-0 flex-1 break-words text-subhero font-bold leading-tight focus:outline-none"
                        >
                            {name}
                        </h2>
                        <badge::CodeBadge>{code}</badge::CodeBadge>
                    </div>
                </div>
                <div>
                    <dl
                        class="grid grid-cols-1 gap-px bg-fill text-body"
                        data-testid="stock-price"
                    >
                        <div class="flex min-h-16 flex-col justify-center bg-surface px-4 py-3">
                            <dt class="flex flex-wrap items-baseline gap-x-1 text-cell font-bold text-text-muted">
                                <span>{labels::CURRENT_PRICE}</span>
                                {(!price_as_of.is_empty()).then(|| view! {
                                    <span class="text-cell font-normal text-text-muted tabular-nums">
                                        {price_as_of}
                                    </span>
                                })}
                            </dt>
                            <dd class="mt-1 break-words font-bold tabular-nums text-text-deep">
                                <amount::Amount text=current_price />
                                <span class="mt-1 block">
                                    <amount::Amount
                                        kind=amount::AmountKind::Delta
                                        text=day_change
                                        negative=day_negative
                                        positive=day_positive
                                    />
                                </span>
                            </dd>
                        </div>
                    </dl>
                    <dl class="grid grid-cols-2 gap-px bg-fill text-body lg:grid-cols-4">
                        {meta
                            .into_iter()
                            .map(|(label, value)| {
                                let display = if value.is_empty() {
                                    labels::MISSING.to_string()
                                } else {
                                    value
                                };
                                view! {
                                    <div class="flex min-h-16 flex-col justify-center bg-surface px-4 py-3">
                                        <dt class="text-cell font-bold text-text-muted">
                                            {label}
                                        </dt>
                                        <dd class="mt-1 break-words font-bold tabular-nums text-text-deep">{display}</dd>
                                    </div>
                                }
                            })
                            .collect_view()}
                    </dl>
                    <div class="px-4 py-4">
                        <self::StockInfoLinks links=links />
                    </div>
                </div>
            </card::Card>
        </div>
    }
}

#[component]
fn StockInfoLinks(links: Vec<(&'static str, String)>) -> impl IntoView {
    let visible = links.len().min(VISIBLE_LINK_COUNT);
    let (primary, rest) = links.split_at(visible);
    let rest = rest.to_vec();
    let rest_count = rest.len();
    let expanded = RwSignal::new(false);
    let toggle_label = labels::stock_links_more(rest_count);
    view! {
        <div class="grid grid-cols-2 gap-2 lg:grid-cols-4" data-testid="stock-links">
            {primary
                .iter()
                .map(|(name, href)| view! { <StockLink name=*name href=href.clone() /> })
                .collect_view()}
            {(!rest.is_empty()).then(|| view! {
                <button
                    type="button"
                    class="stock-link-button"
                    aria-expanded=move || expanded.get().to_string()
                    data-testid="stock-links-toggle"
                    on:click=move |_| expanded.update(bool::toggle)
                >
                    {toggle_label}
                    <ChevronIcon
                        expanded=Signal::derive(move || expanded.get())
                        class="h-3.5 w-3.5 shrink-0 text-text-faint"
                    />
                </button>
            })}
            {rest
                .into_iter()
                .map(|(name, href)| {
                    view! {
                        {move || {
                            expanded.get().then(|| view! { <StockLink name=name href=href.clone() /> })
                        }}
                    }
                })
                .collect_view()}
        </div>
    }
}

#[component]
fn StockLink(name: &'static str, href: String) -> impl IntoView {
    view! {
        <a
            class="stock-link-button"
            href=href
            target="_blank"
            rel="noopener noreferrer"
            aria-label=labels::stock_search_new_tab(name)
        >
            {name}
            <svg
                class="h-3.5 w-3.5 shrink-0 text-text-faint"
                fill="none"
                viewBox="0 0 24 24"
                stroke="currentColor"
                aria-hidden="true"
            >
                <path
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    stroke-width="2"
                    d="M10 6H6a2 2 0 00-2 2v10a2 2 0 002 2h10a2 2 0 002-2v-4M14 4h6m0 0v6m0-6L10 14"
                />
            </svg>
        </a>
    }
}

#[component]
pub fn HoldingSection(children: Children) -> impl IntoView {
    view! {
        <section aria-label=labels::STOCK_HOLDING_SECTION class="mb-6">
            <h2 class="mb-3 text-heading font-bold text-text-deep">
                {labels::STOCK_HOLDING_SECTION}
            </h2>
            {children()}
        </section>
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
    pub market: String,
    pub price_text: String,
    pub day_change_text: String,
    pub day_change_negative: bool,
    pub day_change_positive: bool,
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
        <p class="receipts-search-count" data-testid="stock-candidates-count" tabindex="-1">
            <b>{labels::count(usize::try_from(total).unwrap_or(usize::MAX))}</b>
        </p>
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

#[component]
pub fn CandidatesTable(
    rows: Vec<CandidateTableRow>,
    total: u64,
    truncated: bool,
    loading: Signal<bool>,
    on_select: impl Fn(String) + Copy + Send + Sync + 'static,
    on_more: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let pc_rows = rows.clone();
    view! {
        <CandidatesCount total=total />
        <div class="hidden lg:block" data-testid="stock-candidates-table">
            <table class="asset-table">
                <thead>
                    <tr>
                        <th scope="col" class="col-text">{labels::CODE_COLUMN}</th>
                        <th scope="col" class="col-text">{labels::NAME_COLUMN}</th>
                        <th scope="col" class="col-text">{labels::STOCK_SEARCH_META_MARKET}</th>
                        <th scope="col" class="col-num">{labels::CURRENT_PRICE}</th>
                        <th scope="col" class="col-num">{labels::DAY_CHANGE}</th>
                        <th scope="col" class="col-text">{labels::STOCK_SEARCH_HELD_COLUMN}</th>
                    </tr>
                </thead>
                <tbody>
                    {pc_rows
                        .into_iter()
                        .map(|item| {
                            let row = item.row;
                            let name_parts = item.name_parts;
                            let code_parts = item.code_parts;
                            let href = format!("/search?code={}", urlencoding::encode(&row.code));
                            let select_code = row.code.clone();
                            let key_code = row.code.clone();
                            let held = row.held;
                            view! {
                                <tr
                                    tabindex="0"
                                    class="cursor-pointer focus-visible:bg-surface-sunken focus-visible:outline-2 focus-visible:outline-info-focus"
                                    data-testid="stock-candidate-row"
                                    on:click=move |event| {
                                        if candidate_row_inner_action(
                                            event.target(),
                                        ) {
                                            return;
                                        }
                                        on_select(select_code.clone());
                                    }
                                    on:keydown=move |event| {
                                        if !candidate_row_dialog_key(
                                            &event.key(),
                                        ) {
                                            return;
                                        }
                                        if candidate_row_inner_action(event.target()) {
                                            return;
                                        }
                                        event.prevent_default();
                                        on_select(key_code.clone());
                                    }
                                >
                                    <td class="col-text">
                                        <HighlightedText parts=code_parts />
                                    </td>
                                    <td
                                        class="asset-name-cell asset-name-cell-narrow col-text"
                                        title=row.name.clone()
                                    >
                                        <a
                                            href=href
                                            class="inline-block min-h-6 underline-offset-2 hover:underline"
                                        >
                                            <HighlightedText parts=name_parts />
                                        </a>
                                    </td>
                                    <td class="col-text">
                                        {if row.market.is_empty() {
                                            view! { {labels::MISSING} }.into_any()
                                        } else {
                                            view! { {row.market.clone()} }.into_any()
                                        }}
                                    </td>
                                    <td class="col-num">
                                        <Amount text=row.price_text.clone() />
                                    </td>
                                    <td class="col-num">
                                        <Amount
                                            kind=AmountKind::Delta
                                            text=row.day_change_text.clone()
                                            negative=row.day_change_negative
                                            positive=row.day_change_positive
                                            class="font-bold"
                                        />
                                    </td>
                                    <td class="col-text">
                                        {held.then(|| view! {
                                            <Badge variant=BadgeVariant::Positive>
                                                {labels::DIVIDEND_HELD_BADGE}
                                            </Badge>
                                        })}
                                    </td>
                                </tr>
                            }
                        })
                        .collect_view()}
                </tbody>
            </table>
        </div>
        <div class="lg:hidden">
            <ul class="asset-compact-list" data-testid="stock-candidates-list">
                {rows
                    .into_iter()
                    .map(|item| {
                        let row = item.row;
                        let name_parts = item.name_parts;
                        let code_parts = item.code_parts;
                        let href = format!("/search?code={}", urlencoding::encode(&row.code));
                        let held = row.held;
                        view! {
                            <li class="list-row-item" data-testid="stock-candidate-row">
                                <a class="list-row-action" href=href>
                                    <span class="flex min-w-0 items-center gap-2">
                                        <span class="min-w-0 flex-1">
                                            <span class="list-row">
                                                <span class="list-row-main">
                                                    <span class="list-row-name">
                                                        <HighlightedText parts=name_parts />
                                                    </span>
                                                    <span class="list-row-primary">
                                                        <Amount text=row.price_text.clone() />
                                                    </span>
                                                </span>
                                                <span class="list-row-sub">
                                                    <span class="list-row-meta">
                                                        <HighlightedText parts=code_parts />
                                                        {" · "}
                                                        {if row.market.is_empty() {
                                                            view! { {labels::MISSING} }.into_any()
                                                        } else {
                                                            view! { {row.market.clone()} }.into_any()
                                                        }}
                                                        {held.then(|| view! {
                                                            {" · "}
                                                            <Badge variant=BadgeVariant::Positive>
                                                                {labels::DIVIDEND_HELD_BADGE}
                                                            </Badge>
                                                        })}
                                                    </span>
                                                    <span class="list-row-secondary">
                                                        <Amount
                                                            kind=AmountKind::Delta
                                                            text=row.day_change_text.clone()
                                                            negative=row.day_change_negative
                                                            positive=row.day_change_positive
                                                        />
                                                    </span>
                                                </span>
                                            </span>
                                        </span>
                                        <span aria-hidden="true" class="shrink-0 text-text-muted">"›"</span>
                                    </span>
                                </a>
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
        </div>
        <CandidatesShowMore truncated=truncated loading=loading on_more=on_more />
    }
}
