mod user_menu;

use crate::app;
use crate::app::CurrentPath;
use crate::session;
use crate::session::SessionStore;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::confirm_modal::ConfirmDeleteModal;
use crate::ui::labels;
use leptos::prelude::*;

pub const NAV_ITEMS: &[(&str, &str)] = &[
    ("/", labels::HOME_TITLE),
    ("/assetbalance", labels::ASSET_BALANCE_TITLE),
    ("/receipts", labels::RECEIPTS_TITLE),
    ("/performance", labels::PERFORMANCE_TITLE),
    ("/search", labels::STOCK_SEARCH_TITLE),
    ("/csv", labels::CSV_MANAGE_TITLE),
];

const FOOTER_LINKS: &[(&str, &str)] = &[
    (
        labels::FOOTER_PRIVACY,
        "https://github.com/zaichu/shoken-webapp/blob/main/docs/privacy-policy.md",
    ),
    (
        labels::FOOTER_TERMS,
        "https://github.com/zaichu/shoken-webapp/blob/main/docs/terms.md",
    ),
    (
        labels::FOOTER_COOKIE,
        "https://github.com/zaichu/shoken-webapp/blob/main/docs/cookie-policy.md",
    ),
];

fn is_nav_active(path: &str, to: &str) -> bool {
    let path = app::nav_path(path);
    if to == "/" {
        return path == "/";
    }
    path == to || path.starts_with(&format!("{to}/"))
}

fn current_path() -> RwSignal<String> {
    use_context::<CurrentPath>().map_or_else(
        || RwSignal::new(app::current_location()),
        |current| current.url,
    )
}

/// ナビのリンク。現在ページを指すものだけ aria-current を付ける
#[component]
pub fn NavLink(
    #[prop(into)] to: String,
    #[prop(into)] label: String,
    class: &'static str,
) -> impl IntoView {
    let path = current_path();
    let href = to.clone();
    view! {
        <a
            href=href
            class=class
            aria-current=move || is_nav_active(&path.get(), &to).then_some("page")
        >
            {label}
        </a>
    }
}

/// 下部ナビの線画アイコン。24px・stroke 2・currentColor で描く
fn nav_icon_inner(to: &str) -> &'static str {
    match to {
        "/csv" => r#"<path d="M5 3h9l5 5v13H5zM14 3v5h5M12 18v-6m-3 3 3-3 3 3"/>"#,
        "/performance" => r#"<path d="M3 18l6-7 4 4 8-10M14 5h7v7"/>"#,
        "/" => {
            "<path d=\"M3 9l9-7 9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z\"/><polyline points=\"9 22 9 12 15 12 15 22\"/>"
        }
        "/assetbalance" => {
            "<path d=\"M21.21 15.89A10 10 0 1 1 8 2.83\"/><path d=\"M22 12A10 10 0 0 0 12 2v10z\"/>"
        }
        "/receipts" => {
            "<line x1=\"8\" y1=\"6\" x2=\"21\" y2=\"6\"/><line x1=\"8\" y1=\"12\" x2=\"21\" y2=\"12\"/><line x1=\"8\" y1=\"18\" x2=\"21\" y2=\"18\"/><line x1=\"3\" y1=\"6\" x2=\"3.01\" y2=\"6\"/><line x1=\"3\" y1=\"12\" x2=\"3.01\" y2=\"12\"/><line x1=\"3\" y1=\"18\" x2=\"3.01\" y2=\"18\"/>"
        }
        _ => {
            "<circle cx=\"11\" cy=\"11\" r=\"8\"/><line x1=\"21\" y1=\"21\" x2=\"16.65\" y2=\"16.65\"/>"
        }
    }
}

fn nav_icon(to: &str) -> impl IntoView {
    let path = nav_icon_inner(to);
    view! {
        <svg
            class="bottom-nav-icon"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
            inner_html=path
        />
    }
}

#[component]
pub fn BottomNav(#[prop(optional, into)] class: Option<String>) -> impl IntoView {
    let path = current_path();
    let base_class = "app-bottom-nav no-print";
    let class = move || format!("{} {}", base_class, class.clone().unwrap_or_default());
    view! {
        <nav class=class aria-label=labels::PAGE_MAIN_NAV>
            {NAV_ITEMS
                .iter()
                .map(|(to, label)| {
                    let to = *to;
                    let active = move || is_nav_active(&path.get(), to);
                    view! {
                        <a
                            href=to
                            class="bottom-nav-link"
                            aria-current=move || active().then_some("page")
                        >
                            {nav_icon(to)}
                            <span class="bottom-nav-label">{*label}</span>
                        </a>
                    }
                })
                .collect_view()}
        </nav>
    }
}

/// 削除確認の開閉をページをまたいで共有する。メニューはページ枠内で遷移ごとに
/// 作り直されるため、結果表示中にアンマウントされないようダイアログはシェルが持つ
#[derive(Clone, Copy)]
pub(crate) struct AccountDeleteConfirm(pub(crate) RwSignal<Option<(String, session::Generation)>>);

/// ページ枠の右上に置くアカウント導線(ログイン/メニュー)。アカウント削除の確認だけを扱う
#[component]
pub fn AccountMenu(
    /// 表示名を出さない(2箇所に描画するときの DOM 重複を避ける)
    #[prop(optional)]
    hide_name: bool,
) -> impl IntoView {
    let session = session::use_session();
    let path = current_path();
    let on_login_page = move || app::pathname_of(&path.get()) == "/login";
    view! {
        <div class="flex shrink-0 items-center gap-3">
            {move || {
                if !session.loaded.get() {
                    view! {
                        <span class="text-label font-normal text-brand-muted">{labels::LOADING}</span>
                    }
                        .into_any()
                } else if let Some(user) = session.user.get() {
                    view! {
                        <user_menu::UserMenu
                            user=user
                            session=session
                            hide_name=hide_name
                        />
                    }
                        .into_any()
                } else if on_login_page() {
                    ().into_any()
                } else {
                    view! {
                        <Button
                            variant=ButtonVariant::Header(ButtonSize::Sm)
                            on_click=move |_| SessionStore::login()
                        >
                            {labels::LOGIN_TITLE}
                        </Button>
                    }
                        .into_any()
                }
            }}
        </div>
    }
}

/// 削除確認ダイアログ本体。ログイン画面への遷移でメニューが消えても結果表示を残すため、
/// App がシェル直下に1つだけ描く
#[component]
pub fn AccountDeleteDialog() -> impl IntoView {
    let delete_target = expect_context::<AccountDeleteConfirm>().0;
    let session = session::use_session();
    let delete_error = RwSignal::new(Option::<crate::api::ApiError>::None);
    let error_message =
        Signal::derive(move || delete_error.get().map(|error| error.user_message()));
    let deleting = RwSignal::new(false);
    let deleting_memo = Memo::new(move |_| deleting.get());
    let confirm_ready = Memo::new(move |_| {
        delete_target
            .get()
            .is_some_and(|(_, generation)| session.generation.get() == generation)
    });
    Effect::new(move |_| {
        if delete_target.get().is_none() {
            delete_error.set(None);
            deleting.set(false);
        } else if !confirm_ready.get() {
            let show_auth_error = session.user.get().is_none()
                && delete_error
                    .get()
                    .is_some_and(|error| error.is_unauthorized());
            if !show_auth_error {
                delete_target.set(None);
            }
        }
    });
    let confirm = move || {
        let Some((user_id, generation)) = delete_target.get_untracked() else {
            return;
        };
        deleting.set(true);
        delete_error.set(None);
        leptos::task::spawn_local(async move {
            let result = session.delete_account(&user_id, generation).await;
            if delete_target.get_untracked() != Some((user_id, generation)) {
                return;
            }
            deleting.set(false);
            match result {
                Ok(()) => delete_target.set(None),
                Err(error) => delete_error.set(Some(error)),
            }
        });
    };
    let content = view! {
        {move || {
            if delete_target.get().is_none() {
                return ().into_any();
            }
            view! {
                <ConfirmDeleteModal
                    title=labels::ACCOUNT_DELETE_TITLE.to_string()
                    description=labels::ACCOUNT_DELETE_DESCRIPTION
                        .to_string()
                    warning=|| view! {
                        <strong>{labels::CONFIRM_IRREVERSIBLE}</strong>
                        {labels::CONFIRM_UNRECOVERABLE}
                    }
                    confirm_label=labels::DELETE_CONFIRM.to_string()
                    loading=deleting_memo
                    confirm_ready=confirm_ready
                    error=error_message
                    on_confirm=confirm
                    on_cancel=move || delete_target.set(None)
                />
            }
                .into_any()
        }}
    };
    content.into_any()
}

#[component]
pub fn SiteFooter(#[prop(optional)] compact: bool) -> impl IntoView {
    let (footer, content) = if compact {
        (
            "login-footer",
            "flex flex-wrap items-center justify-center gap-x-3 text-eyebrow text-text-subtle sm:gap-x-6 sm:text-label",
        )
    } else {
        (
            "mt-auto border-t border-border-subtle bg-surface sm:py-4",
            "page-gutter flex flex-wrap items-center justify-center gap-x-5 gap-y-1 text-eyebrow text-text-subtle max-sm:px-2 sm:gap-x-6 sm:text-label",
        )
    };
    view! {
        <footer class=footer>
            <div class=content>
                {FOOTER_LINKS
                    .iter()
                    .map(|(label, href)| {
                        view! {
                            <a
                                href={*href}
                                target="_blank"
                                rel="noopener noreferrer"
                                class="inline-flex hit-area-44-y min-h-6 items-center hover:text-text-soft hover:underline max-sm:min-h-11"
                                aria-label=labels::stock_search_new_tab(label)
                            >
                                {*label}
                            </a>
                        }
                    })
                    .collect_view()}
                {(!compact).then(|| view! { <span class="max-sm:hidden">{format!("© 2026 {}", labels::APP_NAME)}</span> })}
            </div>
        </footer>
    }
}

#[cfg(test)]
mod tests;
