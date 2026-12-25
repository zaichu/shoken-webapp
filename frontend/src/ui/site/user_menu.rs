use crate::api::dto::SessionUser;
use crate::session::SessionStore;
use crate::ui::avatar;
use crate::ui::avatar::UserAvatar;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::focus;
use crate::ui::labels;
use crate::ui::popup_menu::PopupMenu;
use leptos::ev;
use leptos::prelude::*;

const SETTINGS_ICON: &str = r#"<circle cx="12" cy="12" r="3"/><path d="M12 1v2M12 21v2M4.22 4.22l1.42 1.42M18.36 18.36l1.42 1.42M1 12h2M21 12h2M4.22 19.78l1.42-1.42M18.36 5.64l1.42-1.42"/>"#;
const CSV_ICON: &str = r#"<path d="M14 2H6a2 2 0 00-2 2v16a2 2 0 002 2h12a2 2 0 002-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="9" y1="13" x2="15" y2="13"/><line x1="9" y1="17" x2="15" y2="17"/>"#;
const EXPORT_ICON: &str = r#"<path d="M21 15v4a2 2 0 01-2 2H5a2 2 0 01-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/>"#;
const LOGOUT_ICON: &str = r#"<path d="M9 21H5a2 2 0 01-2-2V5a2 2 0 012-2h4"/><polyline points="16 17 21 12 16 7"/><line x1="21" y1="12" x2="9" y2="12"/>"#;
const CLOSE_ICON: &str = r#"<path d="M6 18L18 6M6 6l12 12"/>"#;

#[component]
pub(super) fn UserMenu(
    user: SessionUser,
    session: SessionStore,
    #[prop(optional)] hide_name: bool,
) -> impl IntoView {
    let menu_open = RwSignal::new(false);
    let menu = PopupMenu::new();
    // 項目でない所を押してフォーカスが外れても、矢印キーは直前の項目から続ける
    let last_index = StoredValue::new(0);
    let close = move || {
        menu_open.set(false);
        menu.focus_trigger();
    };
    menu.close_on_outside_press_or_escape(menu_open.into(), close);
    menu.focus_first_item_on_open(menu_open.into());
    let on_key_down = window_event_listener(ev::keydown, move |ev| {
        if menu_open.get_untracked() {
            self::move_focus_by_key(&menu.items(), last_index, &ev);
        }
    });
    on_cleanup(move || on_key_down.remove());

    let given_name = user.name.clone().filter(|name| !name.is_empty());
    let display_name = given_name.clone().unwrap_or_else(|| user.email.clone());
    let menu_label = labels::user_menu_button_label(
        &avatar::avatar_initials(user.name.as_deref(), Some(&user.email)),
        given_name.as_deref().unwrap_or(labels::USER_FALLBACK),
    );
    let user = StoredValue::new(user);

    view! {
        <div class="flex items-center gap-3">
            {(!hide_name)
                .then(|| view! {
                    <span class="header-user-name hidden max-w-64 truncate text-label font-normal lg:inline">
                        {display_name.clone()}
                    </span>
                })}
            <div class="relative" node_ref=menu.container>
                <button
                    type="button"
                    aria-label=menu_label
                    aria-haspopup="menu"
                    aria-expanded=move || menu_open.get().to_string()
                    aria-controls="user-menu"
                    class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full overflow-hidden focus:outline-none focus-visible:ring-2 focus-visible:ring-accent-bright/50 focus-visible:ring-offset-2 max-sm:h-11 max-sm:w-auto max-sm:gap-2 max-sm:pr-3"
                    node_ref=menu.trigger
                    on:click=move |_| {
                        last_index.set_value(0);
                        menu_open.update(bool::toggle);
                    }
                >
                    <span aria-hidden="true" class="contents">
                        {self::avatar_of(&user.get_value(), String::new())}
                    </span>
                    {" "}
                    <span class="header-user-name hidden text-label font-normal max-sm:inline">
                        {labels::ACCOUNT_BUTTON}
                    </span>
                </button>
                <Show when=move || menu_open.get()>
                    <ul
                        id="user-menu"
                        class="absolute right-0 z-40 mt-2 w-72 overflow-hidden rounded-lg border border-ink/10 bg-surface text-text-deep shadow-2xl"
                        role="menu"
                        aria-label=labels::USER_MENU_LABEL
                    >
                        <UserSummary user=user.get_value() display_name=display_name.clone() />
                        <MenuLink menu_open href="/settings" label=labels::SETTINGS_TITLE icon=SETTINGS_ICON />
                        <MenuLink menu_open href="/csv" label=labels::CSV_MANAGE_TITLE icon=CSV_ICON />
                        <MenuLink menu_open href="/settings#data" label=labels::USER_MENU_EXPORT icon=EXPORT_ICON />
                        <Show when=move || session.is_admin.get()>
                            <MenuLink menu_open href="/admin/logins" label=labels::ADMIN_LOGINS />
                        </Show>
                        <MenuButton
                            testid="logout"
                            label=labels::USER_MENU_LOGOUT
                            icon=LOGOUT_ICON
                            on_click=move || {
                                menu_open.set(false);
                                leptos::task::spawn_local(async move {
                                    session.logout().await;
                                });
                            }
                        />
                        <MenuButton
                            testid="user-menu-close"
                            label=labels::DIALOG_CLOSE
                            icon=CLOSE_ICON
                            on_click=close
                        />
                    </ul>
                </Show>
            </div>
        </div>
    }
}

/// 上下キーは端で止まり、Tab は端で反対側へ回る
fn move_focus_by_key(
    items: &[web_sys::HtmlElement],
    last_index: StoredValue<usize>,
    event: &web_sys::KeyboardEvent,
) {
    let focused = focus::active_element().and_then(|active| {
        items
            .iter()
            .position(|item| focus::same_element(item, &active))
    });
    if let Some(next) = self::next_menu_index(
        &event.key(),
        event.shift_key(),
        focused,
        last_index.get_value(),
        items.len(),
    ) {
        event.prevent_default();
        last_index.set_value(next);
        let _ = items[next].focus();
    }
}

/// 移動先の項目。ブラウザの動きに任せるキーは None
pub(super) fn next_menu_index(
    key: &str,
    shift: bool,
    focused: Option<usize>,
    last_index: usize,
    len: usize,
) -> Option<usize> {
    let end = len.checked_sub(1)?;
    let current = focused.unwrap_or(last_index);
    match key {
        "ArrowDown" => Some((current + 1).min(end)),
        "ArrowUp" => Some(current.saturating_sub(1)),
        "Tab" if shift && focused == Some(0) => Some(end),
        "Tab" if !shift && focused == Some(end) => Some(0),
        _ => None,
    }
}

fn avatar_of(user: &SessionUser, alt: String) -> impl IntoView + use<> {
    view! {
        <UserAvatar
            picture_url=user.picture_url.clone()
            name=user.name.clone()
            email=user.email.clone()
            alt
        />
    }
}

#[component]
fn UserSummary(user: SessionUser, display_name: String) -> impl IntoView {
    view! {
        <li role="none" class="p-3 border-b border-ink/10">
            <div class="flex items-center gap-3">
                {self::avatar_of(&user, display_name.clone())}
                <div class="min-w-0">
                    <div class="font-bold text-body truncate">{display_name}</div>
                    <div class="text-cell text-text-muted truncate">{user.email}</div>
                    <div class="text-cell text-text-muted">{labels::SETTINGS_GOOGLE_LOGIN}</div>
                </div>
            </div>
        </li>
    }
}

fn menu_icon(path: &'static str) -> impl IntoView {
    view! {
        <svg
            class="shrink-0 w-5 h-5"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            aria-hidden="true"
            inner_html=path
        />
    }
}

#[component]
fn MenuLink(
    menu_open: RwSignal<bool>,
    href: &'static str,
    label: &'static str,
    #[prop(optional)] icon: Option<&'static str>,
) -> impl IntoView {
    view! {
        <li role="none">
            <a
                href=href
                class="flex min-h-11 items-center gap-3 px-3 py-2 text-body font-bold text-text-deep hover:bg-surface-raised no-underline"
                role="menuitem"
                tabindex="0"
                on:click=move |_| menu_open.set(false)
            >
                {icon.map(self::menu_icon)}
                <span>{label}</span>
            </a>
        </li>
    }
}

#[component]
fn MenuButton(
    testid: &'static str,
    label: &'static str,
    icon: &'static str,
    on_click: impl Fn() + 'static,
) -> impl IntoView {
    view! {
        <li role="none">
            <Button
                variant=ButtonVariant::MenuItem
                attr:role="menuitem"
                testid=testid
                class="w-full min-h-11 flex items-center gap-3"
                on_click=move |_| on_click()
            >
                {self::menu_icon(icon)}
                <span>{label}</span>
            </Button>
        </li>
    }
}
