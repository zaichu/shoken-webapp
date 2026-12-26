use crate::app;
use crate::ui::header_scroll;
use crate::ui::labels;
use crate::ui::site;
use crate::ui::site::{AccountMenu, NavLink};
use crate::urls;
use leptos::prelude::*;

/// PC 用ヘッダー: ロゴ・グローバルナビ・アカウントメニュー。
/// グローバルナビはログイン中だけ出す(未ログインでは行き先が開けず、
/// ログイン画面の主操作と競合するため)
#[component]
fn PcHeader() -> impl IntoView {
    let session = crate::session::use_session();
    view! {
        <header class="pc-header no-print hidden lg:flex">
            <div class="page-gutter flex items-center gap-8 h-14">
                <a href="/" class="flex hit-area-44-y items-center gap-2.5 no-underline" aria-label=labels::page_frame_top_label()>
                    <div class="header-logo" aria-hidden="true">
                        <svg width="28" height="28" viewBox="0 0 28 28" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
                            <rect width="28" height="28" rx="7" fill="var(--color-design-header-logo)"/>
                            <rect x="7" y="17" width="4" height="6" rx="1" fill="var(--color-design-header-logo-mark)"/>
                            <rect x="12" y="12" width="4" height="11" rx="1" fill="var(--color-design-header-logo-mark)"/>
                            <rect x="17" y="7" width="4" height="16" rx="1" fill="var(--color-design-header-logo-mark)"/>
                        </svg>
                    </div>
                    <span class="header-wordmark text-body font-bold">{labels::APP_NAME}</span>
                </a>
                {move || {
                    session
                        .user
                        .get()
                        .is_some()
                        .then(|| {
                            view! {
                                <nav class="flex gap-1 h-14" aria-label=labels::PAGE_MAIN_NAV>
                                    {site::NAV_ITEMS.iter().map(|(to, label)| {
                                        view! { <NavLink to=*to label=*label class="pc-nav-link" /> }
                                    }).collect_view()}
                                </nav>
                            }
                        })
                }}
                <div class="ml-auto flex items-center gap-2">
                    <AccountMenu />
                </div>
            </div>
        </header>
    }
}

/// 来た画面が分からないときの戻り先。取引明細の下にあった CSV管理の旧 URL は取引明細へ戻す
fn default_back(url: &str) -> (String, &'static str) {
    if url.starts_with("/receipts")
        || urls::tab_query_value(url, "from").as_deref() == Some("receipts")
    {
        ("/receipts".to_string(), labels::RECEIPTS_TITLE)
    } else {
        ("/assetbalance".to_string(), labels::ASSET_BALANCE_TITLE)
    }
}

#[component]
fn BackLink() -> impl IntoView {
    let origin = app::back_origin();
    let from_history = origin.is_some();
    let (href, title) = origin.unwrap_or_else(|| self::default_back(&app::current_location()));
    view! {
        <div class="page-gutter">
            <a class="page-back-link" href=href data-history-back=from_history.then_some("")>
                {labels::back_to(title)}
            </a>
        </div>
    }
}

/// 全ページ共通の型(ページ名・戻る・本文)。下部ナビは App が描く。
/// ページ名は幅によらず 1 つだけ出し、PC はヘッダーの下・モバイルは各ページの内容の直前に出る
#[component]
pub fn PageFrame(
    /// ページ名(h1)
    #[prop(into)]
    title: String,
    /// true のとき、来た画面へ戻る文字リンクを出す(来た画面が分からなければ資産管理)
    #[prop(into, optional)]
    back: Signal<bool>,
    /// ページ名の右に置く低頻度操作への文字リンク([CSV管理] など)
    #[prop(optional)]
    links: Option<Children>,
    /// true のとき本文の余白を各部品に任せる(ワークスペース系ページ)
    #[prop(optional)]
    full_bleed: bool,
    #[prop(optional)] hide_guest_header: bool,
    children: Children,
) -> impl IntoView {
    let body = children();
    let head = NodeRef::<leptos::html::Header>::new();
    let head_hidden = header_scroll::use_header_hidden(head);
    let session = crate::session::use_session();
    let guest_header_hidden = move || {
        hide_guest_header
            && session.user.get().is_none()
            && session.connection_error.get().is_none()
    };

    view! {
        <div class="page-frame">
            <Show when=move || !guest_header_hidden()>
                <PcHeader />
            </Show>
            <header
                class="page-frame-head no-print"
                class:is-scrolled-away=move || head_hidden.get()
                class:hidden=move || guest_header_hidden()
                node_ref=head
            >
                <div class="page-gutter flex min-h-11 flex-wrap items-center gap-x-4 gap-y-2">
                    <Show when=move || !guest_header_hidden()>
                        <h1 class="page-frame-title order-1 min-w-0 break-words">{title.clone()}</h1>
                    </Show>
                    <div class="order-2 ml-auto flex shrink-0 items-center gap-3 lg:order-3">
                        {links.map(|links| links())}
                        <div class="lg:hidden">
                            <Show when=move || !guest_header_hidden()>
                                <AccountMenu hide_name=true />
                            </Show>
                        </div>
                    </div>
                </div>
            </header>
            {move || back.get().then(|| view! { <BackLink /> })}
            {if full_bleed {
                // lg 以上では高さを内容に任せる。basis 0 のままだとページ枠が画面高で
                // 打ち切られ、sticky な上部ヘッダー・表見出しの固定範囲が失われる
                view! { <div class="flex min-h-0 flex-1 flex-col lg:flex-none lg:pb-4">{body}</div> }.into_any()
            } else {
                view! { <div class="page-gutter flex flex-1 flex-col py-4">{body}</div> }.into_any()
            }}
        </div>
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn unknown_origin_goes_back_to_the_list_that_owns_the_url() {
        for url in [
            "/receipts/csv",
            "/receipts/csv/delete",
            "/csv?from=receipts",
        ] {
            assert_eq!(super::default_back(url).0, "/receipts", "{url}");
        }
        for url in ["/csv", "/assetbalance/csv", "/assetbalance/composition"] {
            assert_eq!(super::default_back(url).0, "/assetbalance", "{url}");
        }
    }
}
