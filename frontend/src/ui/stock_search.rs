use crate::ui::amount;
use crate::ui::badge;
use crate::ui::card::{self, CardVariant};
use crate::ui::disclosure::ChevronIcon;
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
pub fn EmptySearch(title: &'static str, description: &'static str) -> impl IntoView {
    view! {
        <empty_state::EmptyState
            class="py-10"
            title=title
            description=description
            icon=EmptyStateIcon::Search
        >
            <ul class="mt-4 space-y-1 text-body font-normal text-text-muted">
                <li>{labels::STOCK_SEARCH_TIP_CODE}</li>
                <li>{labels::STOCK_SEARCH_TIP_NAME}</li>
                <li>{labels::STOCK_SEARCH_TIP_LINKS}</li>
            </ul>
        </empty_state::EmptyState>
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
                        <h2 class="min-w-0 flex-1 break-words text-subhero font-bold leading-tight">{name}</h2>
                        <badge::CodeBadge>{code}</badge::CodeBadge>
                    </div>
                </div>
                <div>
                    <dl
                        class="grid grid-cols-2 gap-px bg-fill text-body lg:grid-cols-4"
                        data-testid="stock-price"
                    >
                        <div class="flex min-h-16 flex-col justify-center bg-surface px-4 py-3">
                            <dt class="text-cell font-bold text-text-muted">
                                {labels::CURRENT_PRICE}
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
                        <div class="flex min-h-16 flex-col justify-center bg-surface px-4 py-3">
                            <dt class="text-cell font-bold text-text-muted">
                                {labels::STOCK_PRICE}
                            </dt>
                            <dd class="mt-1 break-words font-bold tabular-nums text-text-deep">
                                {price_as_of}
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
        <h3 class="mb-2 text-label font-bold text-text-muted">
            {labels::STOCK_HOLDING_TOTAL}
        </h3>
    }
}

#[component]
pub fn HoldingAccounts(children: Children) -> impl IntoView {
    view! { <div class="mt-4 space-y-4">{children()}</div> }
}

#[component]
pub fn HoldingAccount(account: Option<String>, children: Children) -> impl IntoView {
    view! {
        <div>
            <p class="mb-2">
                {account.map_or_else(|| labels::unavailable_text(labels::UnavailableKind::Unassigned).into_any(), |label| {
                    view! { <badge::AccountBadge label=label /> }.into_any()
                })}
            </p>
            {children()}
        </div>
    }
}

#[component]
pub fn HoldingProfitLoss(
    text: String,
    negative: bool,
    positive: bool,
    rate: String,
    rate_negative: bool,
    rate_positive: bool,
) -> impl IntoView {
    view! {
        <amount::PnlPair
            amount=text
            amount_negative=negative
            amount_positive=positive
            rate=rate
            rate_negative=rate_negative
            rate_positive=rate_positive
            small_rate=true
        />
    }
}
