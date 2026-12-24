use crate::api::dto::SessionUser;
use crate::app;
use crate::app::CurrentPath;
use crate::session;
use crate::session::SessionStore;
use crate::ui::avatar::UserAvatar;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::confirm_modal::ConfirmDeleteModal;
use crate::ui::labels;
use leptos::ev;
use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

pub const NAV_ITEMS: &[(&str, &str)] = &[
    ("/", labels::HOME_TITLE),
    ("/assetbalance", labels::ASSET_BALANCE_TITLE),
    ("/receipts", labels::RECEIPTS_TITLE),
    ("/search", labels::STOCK_SEARCH_TITLE),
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
    let path = app::pathname_of(path);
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

/// 線画アイコン付きの下部ナビ。主要4ページへ1タップで移動できる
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
                        <UserMenu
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
                    confirm_label=labels::ACCOUNT_DELETE_CONFIRM.to_string()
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

fn collect_menu_items(ul: &web_sys::HtmlUListElement) -> Vec<web_sys::HtmlElement> {
    (0..ul.children().length())
        .filter_map(|i| ul.children().item(i))
        .filter_map(|li| li.query_selector("[role=\"menuitem\"]").ok().flatten())
        .filter_map(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
        .collect()
}

fn focus_menu_item(items: &[web_sys::HtmlElement], index: usize) {
    if let Some(item) = items.get(index) {
        let _ = item.focus();
    }
}

fn close_user_menu(
    menu_open: RwSignal<bool>,
    focused_index: RwSignal<i32>,
    trigger: NodeRef<html::Button>,
) {
    menu_open.set(false);
    focused_index.set(-1);
    if let Some(trigger) = trigger.get() {
        let _ = trigger.focus();
    }
}

fn next_menu_index(current: i32, len: usize, delta: i32) -> i32 {
    let last = i32::try_from(len).unwrap_or(i32::MAX) - 1;
    (current + delta).clamp(0, last.max(0))
}

fn focused_menu_position(items: &[web_sys::HtmlElement]) -> Option<usize> {
    let active = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.active_element())
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())?;
    items
        .iter()
        .position(|item| item.is_same_node(Some(&active)))
}

fn step_menu_focus(items_ref: NodeRef<html::Ul>, focused_index: RwSignal<i32>, delta: i32) {
    let Some(ul) = items_ref.get() else {
        return;
    };
    let items = collect_menu_items(&ul);
    if items.is_empty() {
        return;
    }
    let start = focused_menu_position(&items)
        .and_then(|pos| i32::try_from(pos).ok())
        .unwrap_or_else(|| focused_index.get());
    let next = next_menu_index(start, items.len(), delta);
    focused_index.set(next);
    focus_menu_item(&items, usize::try_from(next).unwrap_or(usize::MAX));
}

fn cycle_menu_tab(
    items_ref: NodeRef<html::Ul>,
    focused_index: RwSignal<i32>,
    ev: &web_sys::KeyboardEvent,
) {
    let Some(ul) = items_ref.get() else {
        return;
    };
    let items = collect_menu_items(&ul);
    if items.is_empty() {
        return;
    }
    let Some(pos) = focused_menu_position(&items) else {
        return;
    };
    if ev.shift_key() && pos == 0 {
        ev.prevent_default();
        if let Some(last) = items.last() {
            let _ = last.focus();
            focused_index.set(i32::try_from(items.len() - 1).unwrap_or(i32::MAX));
        }
    } else if !ev.shift_key() && pos == items.len() - 1 {
        ev.prevent_default();
        let _ = items[0].focus();
        focused_index.set(0);
    }
}

fn press_inside_menu(container: NodeRef<html::Div>, target: Option<web_sys::EventTarget>) -> bool {
    container
        .get()
        .zip(target.and_then(|target| target.dyn_into::<web_sys::Node>().ok()))
        .is_some_and(|(container, target)| container.contains(Some(&target)))
}

fn trigger_is_active(trigger: NodeRef<html::Button>) -> bool {
    trigger.get_untracked().is_some_and(|trigger| {
        web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.active_element())
            .is_some_and(|active| active.is_same_node(Some(&trigger)))
    })
}

#[component]
fn UserMenu(
    user: SessionUser,
    session: SessionStore,
    #[prop(optional)] hide_name: bool,
) -> impl IntoView {
    let menu_open = RwSignal::new(false);
    let menu_container = NodeRef::<html::Div>::new();
    let menu_items_ref = NodeRef::<html::Ul>::new();
    let focused_index = RwSignal::new(-1);
    let trigger_ref = NodeRef::<html::Button>::new();
    // メニュー開閉の世代番号。開くたびにインクリメントし、古い Effect のフォーカス試行を無効化する
    let menu_generation = RwSignal::new(0u32);

    let on_pointer_down = window_event_listener(ev::pointerdown, move |ev| {
        if !menu_open.get_untracked() {
            return;
        }
        if !press_inside_menu(menu_container, ev.target()) {
            close_user_menu(menu_open, focused_index, trigger_ref);
        }
    });

    let on_key_down = window_event_listener(ev::keydown, move |ev| {
        if !menu_open.get_untracked() {
            return;
        }

        match ev.key().as_str() {
            "Escape" => {
                close_user_menu(menu_open, focused_index, trigger_ref);
            }
            "ArrowDown" => {
                ev.prevent_default();
                step_menu_focus(menu_items_ref, focused_index, 1);
            }
            "ArrowUp" => {
                ev.prevent_default();
                step_menu_focus(menu_items_ref, focused_index, -1);
            }
            "Tab" => {
                cycle_menu_tab(menu_items_ref, focused_index, &ev);
            }
            _ => {}
        }
    });

    on_cleanup(move || {
        on_pointer_down.remove();
        on_key_down.remove();
    });

    // メニューが開かれたときに先頭項目（設定）へフォーカスを移す
    // Show コンポーネントの遅延描画を待つため Effect で実行
    // 世代番号を使って古い Effect のフォーカス試行を無効化
    Effect::new(move |_| {
        if menu_open.get() {
            let current_gen = menu_generation.get();
            focused_index.set(0);
            // 次のマイクロタスクでフォーカスを試行（Show の描画完了を待つ）
            leptos::task::spawn_local(async move {
                gloo_timers::future::TimeoutFuture::new(0).await;
                // 遅延描画の間に利用者が移動したフォーカスを奪わない
                if menu_open.try_get_untracked() == Some(true)
                    && menu_generation.try_get_untracked() == Some(current_gen)
                    && trigger_is_active(trigger_ref)
                    && let Some(ul) = menu_items_ref.get_untracked()
                {
                    focus_menu_item(&collect_menu_items(&ul), 0);
                }
            });
        }
    });

    let user_name = user.name.clone();
    let user_email = user.email.clone();
    let user_picture = user.picture_url.clone();
    let display_name = Memo::new({
        let user_name = user_name.clone();
        let user_email = user_email.clone();
        move |_| {
            user_name
                .clone()
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| user_email.clone())
        }
    });
    let aria_name = user_name
        .clone()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| labels::USER_FALLBACK.to_string());
    let initials = crate::ui::avatar::avatar_initials(user_name.as_deref(), Some(&user_email));
    let login_method_text = labels::SETTINGS_GOOGLE_LOGIN;
    let menu_label = labels::user_menu_button_label(&initials, &aria_name);

    view! {
        <div class="flex items-center gap-3">
            <Show when=move || !hide_name>
                <span class="header-user-name hidden max-w-64 truncate text-label font-normal lg:inline">
                    {display_name.get()}
                </span>
            </Show>
            <div class="relative" node_ref=menu_container>
                <button
                    type="button"
                    aria-label=menu_label.clone()
                    aria-haspopup="menu"
                    aria-expanded=move || menu_open.get().to_string()
                    aria-controls="user-menu"
                    class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full overflow-hidden focus:outline-none focus-visible:ring-2 focus-visible:ring-accent-bright/50 focus-visible:ring-offset-2 max-sm:h-11 max-sm:w-auto max-sm:gap-2 max-sm:pr-3"
                    node_ref=trigger_ref
                    on:click=move |_| {
                        menu_open.update(bool::toggle);
                        if menu_open.get() {
                            menu_generation.update(|g| *g = g.wrapping_add(1));
                        } else {
                            focused_index.set(-1);
                        }
                    }
                >
                    <span aria-hidden="true" class="contents">
                        <UserAvatar
                            picture_url=user_picture.clone()
                            name=user_name.clone()
                            email=user_email.clone()
                            alt=String::new()
                        />
                    </span>
                    {" "}
                    <span class="header-user-name hidden text-label font-normal max-sm:inline">
                        {labels::ACCOUNT_BUTTON}
                    </span>
                </button>
                <Show when=move || menu_open.get()>
                    <ul
                        id="user-menu"
                        node_ref=menu_items_ref
                        class="absolute right-0 z-40 mt-2 w-72 overflow-hidden rounded-lg border border-ink/10 bg-surface text-text-deep shadow-2xl"
                        role="menu"
                        aria-label=labels::USER_MENU_LABEL
                    >
                        <li role="none" class="p-3 border-b border-ink/10">
                            <div class="flex items-center gap-3">
                                <UserAvatar
                                    picture_url=user_picture.clone()
                                    name=user_name.clone()
                                    email=user_email.clone()
                                    alt=display_name.get()
                                />
                                <div class="min-w-0">
                                    <div class="font-bold text-body truncate">{display_name.get()}</div>
                                    <div class="text-cell text-text-muted truncate">{user_email.clone()}</div>
                                    <div class="text-cell text-text-muted">{login_method_text}</div>
                                </div>
                            </div>
                        </li>
                        <li role="none">
                            <a
                                href="/settings"
                                class="flex min-h-11 items-center gap-3 px-3 py-2 text-body font-bold text-text-deep hover:bg-surface-raised no-underline"
                                role="menuitem"
                                tabindex="0"
                                on:click=move |_| menu_open.set(false)
                            >
                                <svg class="shrink-0 w-5 h-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                                    <circle cx="12" cy="12" r="3"/>
                                    <path d="M12 1v2M12 21v2M4.22 4.22l1.42 1.42M18.36 18.36l1.42 1.42M1 12h2M21 12h2M4.22 19.78l1.42-1.42M18.36 5.64l1.42-1.42"/>
                                </svg>
                                <span>{labels::SETTINGS_TITLE}</span>
                            </a>
                        </li>
                        <li role="none">
                            <a
                                href="/csv"
                                class="flex min-h-11 items-center gap-3 px-3 py-2 text-body font-bold text-text-deep hover:bg-surface-raised no-underline"
                                role="menuitem"
                                tabindex="0"
                                on:click=move |_| menu_open.set(false)
                            >
                                <svg class="shrink-0 w-5 h-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                                    <path d="M14 2H6a2 2 0 00-2 2v16a2 2 0 002 2h12a2 2 0 002-2V8z"/>
                                    <polyline points="14 2 14 8 20 8"/>
                                    <line x1="9" y1="13" x2="15" y2="13"/>
                                    <line x1="9" y1="17" x2="15" y2="17"/>
                                </svg>
                                <span>{labels::CSV_MANAGE_TITLE}</span>
                            </a>
                        </li>
                        <li role="none">
                            <a
                                href="/settings#data"
                                class="flex min-h-11 items-center gap-3 px-3 py-2 text-body font-bold text-text-deep hover:bg-surface-raised no-underline"
                                role="menuitem"
                                tabindex="0"
                                on:click=move |_| menu_open.set(false)
                            >
                                <svg class="shrink-0 w-5 h-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                                    <path d="M21 15v4a2 2 0 01-2 2H5a2 2 0 01-2-2v-4"/>
                                    <polyline points="7 10 12 15 17 10"/>
                                    <line x1="12" y1="15" x2="12" y2="3"/>
                                </svg>
                                <span>{labels::USER_MENU_EXPORT}</span>
                            </a>
                        </li>
                        <Show when=move || session.is_admin.get()>
                            <li role="none">
                                <a href="/admin/logins" role="menuitem" tabindex="0"
                                    class="flex min-h-11 items-center gap-3 px-3 py-2 text-body font-bold text-text-deep hover:bg-surface-raised no-underline"
                                    on:click=move |_| menu_open.set(false)>
                                    {labels::ADMIN_LOGINS}
                                </a>
                            </li>
                        </Show>
                        <li role="none">
                            <Button
                                variant=ButtonVariant::MenuItem
                                attr:role="menuitem"
                                testid="logout"
                                class="w-full min-h-11 flex items-center gap-3"
                                on_click=move |_| {
                                    menu_open.set(false);
                                    leptos::task::spawn_local(async move {
                                        session.logout().await;
                                    });
                                }
                            >
                                <svg class="shrink-0 w-5 h-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                                    <path d="M9 21H5a2 2 0 01-2-2V5a2 2 0 012-2h4"/>
                                    <polyline points="16 17 21 12 16 7"/>
                                    <line x1="21" y1="12" x2="9" y2="12"/>
                                </svg>
                                <span>{labels::USER_MENU_LOGOUT}</span>
                            </Button>
                        </li>
                        <li role="none">
                            <Button
                                variant=ButtonVariant::MenuItem
                                attr:role="menuitem"
                                testid="user-menu-close"
                                class="w-full min-h-11 flex items-center gap-3"
                                on_click=move |_| {
                                    close_user_menu(menu_open, focused_index, trigger_ref);
                                }
                            >
                                <svg class="shrink-0 w-5 h-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                                    <path d="M6 18L18 6M6 6l12 12"/>
                                </svg>
                                <span>{labels::DIALOG_CLOSE}</span>
                            </Button>
                        </li>
                    </ul>
                </Show>
            </div>
        </div>
    }
}

#[component]
pub fn SiteFooter() -> impl IntoView {
    view! {
        <footer class="mt-auto border-t border-border-subtle bg-surface py-4">
            <div class="page-gutter flex flex-wrap items-center justify-center gap-x-6 gap-y-1 text-label text-text-subtle">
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
                <span>{format!("© 2026 {}", labels::APP_NAME)}</span>
            </div>
        </footer>
    }
}

#[cfg(test)]
mod tests;
