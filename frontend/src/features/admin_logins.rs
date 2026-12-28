#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterField {
    Email,
    Place,
}

impl FilterField {
    const ALL: [Self; 2] = [Self::Email, Self::Place];

    const fn label(self) -> &'static str {
        match self {
            Self::Email => labels::ADMIN_LOGIN_EMAIL,
            Self::Place => labels::LOGIN_HISTORY_COL_PLACE,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct ListQuery {
    page: i64,
    q: String,
    email: String,
    place: String,
    sort_by: &'static str,
    descending: bool,
}

impl Default for ListQuery {
    fn default() -> Self {
        Self {
            page: 1,
            q: String::new(),
            email: String::new(),
            place: String::new(),
            sort_by: "occurred_at",
            descending: true,
        }
    }
}

impl ListQuery {
    fn select_sort(&mut self, column: &'static str) {
        self.descending = if self.sort_by == column {
            !self.descending
        } else {
            true
        };
        self.sort_by = column;
        self.page = 1;
    }

    fn set_keyword(&mut self, value: String) {
        self.q = value;
        self.page = 1;
    }

    fn filter(&self, field: FilterField) -> &str {
        match field {
            FilterField::Email => &self.email,
            FilterField::Place => &self.place,
        }
    }

    fn set_filter(&mut self, field: FilterField, value: String) {
        match field {
            FilterField::Email => self.email = value,
            FilterField::Place => self.place = value,
        }
        self.page = 1;
    }

    const fn has_no_condition(&self) -> bool {
        self.q.is_empty() && self.email.is_empty() && self.place.is_empty()
    }

    fn clear_conditions(&mut self) {
        self.q.clear();
        self.email.clear();
        self.place.clear();
        self.page = 1;
    }

    const fn order_value(&self) -> &'static str {
        if self.descending { "desc" } else { "asc" }
    }

    fn pairs(&self) -> Vec<(&'static str, String)> {
        vec![
            ("page", self.page.to_string()),
            ("per_page", "50".into()),
            ("q", self.q.clone()),
            ("email", self.email.clone()),
            ("place", self.place.clone()),
            ("sort_by", self.sort_by.into()),
            ("sort_order", self.order_value().into()),
        ]
    }
}

const SORT_COLUMNS: [(&str, &str); 4] = [
    ("occurred_at", labels::LOGIN_HISTORY_COL_DATETIME),
    ("email", labels::ADMIN_LOGIN_EMAIL),
    ("result", labels::LOGIN_HISTORY_COL_RESULT),
    ("place", labels::LOGIN_HISTORY_COL_PLACE),
];

/// 並べ替え対象ごとの順序の言葉。日時は新しい順・古い順、
/// 文字の列はあいうえお順・逆順にし、ほかの画面と同じ考え方にそろえる
fn sort_order_label(sort_by: &str, descending: bool) -> &'static str {
    match (sort_by == "occurred_at", descending) {
        (true, true) => labels::SORT_NEWEST_FIRST,
        (true, false) => labels::SORT_OLDEST_FIRST,
        (false, true) => labels::SORT_ALPHA_LAST,
        (false, false) => labels::SORT_ALPHA_FIRST,
    }
}

#[component]
fn AdminDialogSort(draft: RwSignal<ListQuery>) -> impl IntoView {
    let target = SortSelect {
        testid: "admin-login-dialog-sort-target",
        value: Signal::derive(move || draft.with(|query| query.sort_by.to_string())),
        options: SORT_COLUMNS
            .map(|(column, label)| (column, label.into()))
            .into(),
        on_change: Callback::new(move |next: String| {
            if let Some((column, _)) = SORT_COLUMNS.iter().find(|(column, _)| *column == next) {
                draft.update(|query| query.sort_by = column);
            }
        }),
    };
    let order_label = move |descending| {
        Signal::derive(move || {
            draft.with(|query| self::sort_order_label(query.sort_by, descending))
        })
    };
    let order = SortSelect {
        testid: "admin-login-dialog-sort-order",
        value: Signal::derive(move || draft.with(|query| query.order_value().to_string())),
        options: vec![("desc", order_label(true)), ("asc", order_label(false))],
        on_change: Callback::new(move |next: String| {
            draft.update(|query| query.descending = next != "asc");
        }),
    };
    view! { <SearchDialogSortSection target=target order=order /> }
}

#[derive(Clone, Copy)]
struct AdminLogins {
    session: SessionStore,
    query: RwSignal<ListQuery>,
    entries: RwSignal<Vec<AdminLoginEntry>>,
    total: RwSignal<Option<i64>>,
    initial: RwSignal<Option<Result<(), String>>>,
    loading_more: RwSignal<bool>,
    more_error: RwSignal<Option<String>>,
    request_id: RwSignal<u64>,
}

impl AdminLogins {
    fn new(session: SessionStore) -> Self {
        Self {
            session,
            query: RwSignal::new(ListQuery::default()),
            entries: RwSignal::new(Vec::new()),
            total: RwSignal::new(None),
            initial: RwSignal::new(None),
            loading_more: RwSignal::new(false),
            more_error: RwSignal::new(None),
            request_id: RwSignal::new(0),
        }
    }

    fn fetch_page(self, params: ListQuery, is_first: bool) {
        let session = self.session;
        let generation = session.generation.get_untracked();
        if !session.is_admin.get_untracked() || session.user.get_untracked().is_none() {
            return;
        }
        let id = self.request_id.get_untracked() + 1;
        self.request_id.set(id);
        if is_first {
            self.initial.set(None);
            self.loading_more.set(false);
        } else {
            self.loading_more.set(true);
        }
        self.more_error.set(None);
        let loaded_page = params.page;
        leptos::task::spawn_local(async move {
            let pairs = params.pairs();
            let refs: Vec<_> = pairs
                .iter()
                .map(|(key, value)| (*key, value.as_str()))
                .collect();
            let response = ApiClient::read_client()
                .get_json::<LoginList>("/api/v1/admin/logins", &refs)
                .await;
            if !session.is_current(generation)
                || !session.is_admin.get_untracked()
                || self.request_id.try_get_untracked() != Some(id)
            {
                return;
            }
            if matches!(response, Err(ApiError::Http { status: 403, .. })) {
                session.is_admin.set(false);
                return;
            }
            match response {
                Ok(response) => {
                    self.total.set(Some(response.total));
                    if is_first {
                        self.entries.set(response.data);
                        self.initial.set(Some(Ok(())));
                    } else {
                        self.query.update(|query| query.page = loaded_page);
                        self.entries.update(|all| all.extend(response.data));
                    }
                }
                Err(error) => {
                    if is_first {
                        self.entries.set(Vec::new());
                        self.initial.set(Some(Err(error.user_message())));
                    } else {
                        self.more_error.set(Some(error.user_message()));
                    }
                }
            }
            if !is_first {
                self.loading_more.set(false);
            }
        });
    }

    fn load_first(self) {
        self.entries.set(Vec::new());
        self.query.update(|query| query.page = 1);
        self.fetch_page(self.query.get_untracked(), true);
    }

    fn sort(self, column: &'static str) {
        self.query.update(|query| query.select_sort(column));
        self.fetch_page(self.query.get_untracked(), true);
    }

    fn load_more(self) {
        if self.loading_more.get_untracked() {
            return;
        }
        let mut params = self.query.get_untracked();
        params.page += 1;
        self.fetch_page(params, false);
    }

    fn change_query(self, change: impl FnOnce(&mut ListQuery)) {
        self.query.update(change);
        self.load_first();
    }

    fn clear_conditions(self) {
        self.change_query(ListQuery::clear_conditions);
    }

    fn first_page_loaded(self) -> bool {
        self.initial.with(|state| matches!(state, Some(Ok(()))))
    }

    fn no_records(self) -> bool {
        self.first_page_loaded()
            && self.total.get() == Some(0)
            && self.query.with(ListQuery::has_no_condition)
    }

    fn has_more(self) -> bool {
        pagination::has_more_by_total(
            self.first_page_loaded(),
            self.entries.with(Vec::len),
            self.total.get_untracked(),
        )
    }

    fn total_count(self) -> usize {
        usize::try_from(self.total.get().unwrap_or(0).max(0)).unwrap_or(usize::MAX)
    }
}

#[component]
pub fn AdminLoginsPage() -> impl IntoView {
    let session = session::use_session();
    let logins = AdminLogins::new(session);
    // 管理者と利用者が確定したら初回を取得する。以後の絞り込み・並べ替えは
    // 各操作から change_query を呼ぶ(Effect で query を追わない)
    Effect::new(move |_| {
        if !session.is_admin.get() || session.user.get().is_none() {
            return;
        }
        let _ = session.generation.get();
        logins.load_first();
    });

    view! {
        <PageFrame title=labels::ADMIN_LOGINS>
            <AdminPcSearch logins=logins />
            <AdminMobileSearch logins=logins />
            <AdminLoginList logins=logins />
        </PageFrame>
    }
}

/// 適用中のメール・場所の札。PC・スマホ共通
#[component]
fn FilterTags(logins: AdminLogins) -> impl IntoView {
    FilterField::ALL.map(|field| {
        let value = Memo::new(move |_| logins.query.with(|query| query.filter(field).to_string()));
        view! {
            <SearchTag
                label=field.label()
                value=value
                on_clear=move || {
                    logins.change_query(|query| query.set_filter(field, String::new()));
                }
            />
        }
    })
}

#[component]
fn AdminSearchCount(logins: AdminLogins, testid: &'static str) -> impl IntoView {
    view! {
        <span class="flex" role="status">
            <Show when=move || logins.first_page_loaded()>
                <SearchCount total=move || logins.total_count() testid=testid />
            </Show>
        </span>
    }
}

#[component]
fn AdminPcSearch(logins: AdminLogins) -> impl IntoView {
    let query = logins.query;
    let panel_open = RwSignal::new(Option::<FilterField>::None);
    let email_ref = NodeRef::<leptos::html::Button>::new();
    let place_ref = NodeRef::<leptos::html::Button>::new();
    let trigger = move |field| match field {
        FilterField::Email => email_ref,
        FilterField::Place => place_ref,
    };
    let close_panel = move |field| {
        panel_open.set(None);
        if let Some(button) = trigger(field).get() {
            let _ = button.focus();
        }
    };

    view! {
        <admin_logins_ui::AdminPcSearchArea>
            <SearchBox>
                <FilterTags logins=logins />
                <SearchTextInput
                    placeholder=labels::ADMIN_LOGIN_SEARCH
                    value=move || query.with(|query| query.q.clone())
                    on_input=move |value| logins.change_query(|query| query.set_keyword(value))
                />
            </SearchBox>
            <AddConditionRow show_label=true>
                {FilterField::ALL.map(|field| view! {
                    <AddConditionButton
                        label=field.label()
                        expanded=move || panel_open.get() == Some(field)
                        node_ref=trigger(field)
                        on_click=move || panel_open.set(Some(field))
                    />
                })}
                {move || panel_open.get().map(|field| {
                    let applied = query.with(|query| query.filter(field).to_string());
                    view! {
                        <FilterPanel
                            field=field
                            applied=applied
                            on_apply=move |value| logins.change_query(|query| query.set_filter(field, value))
                            on_close=move || close_panel(field)
                        />
                    }
                })}
                <ConditionRowEnd>
                    <AdminSearchCount logins=logins testid="admin-login-search-count-pc" />
                    <Show when=move || !logins.no_records()>
                        <SearchClearButton
                            disabled=move || query.with(ListQuery::has_no_condition)
                            on_clear=move || logins.clear_conditions()
                        />
                    </Show>
                </ConditionRowEnd>
            </AddConditionRow>
        </admin_logins_ui::AdminPcSearchArea>
    }
}

#[component]
fn FilterPanel(
    field: FilterField,
    applied: String,
    on_apply: impl Fn(String) + Copy + 'static + Send + Sync,
    on_close: impl Fn() + Copy + 'static + Send + Sync,
) -> impl IntoView {
    let draft = RwSignal::new(applied);
    view! {
        <ConditionPanel title=field.label() on_close=on_close>
            <form on:submit=move |event| {
                event.prevent_default();
                let value = draft.get_untracked();
                on_close();
                on_apply(value);
            }>
                <SearchTextInput
                    placeholder=labels::search_placeholder(field.label())
                    value=move || draft.get()
                    on_input=move |value| draft.set(value)
                />
                <div class="condition-panel-actions">
                    <Button variant=ButtonVariant::Primary(ButtonSize::Md) submit=true on_click=move |_| {}>
                        {labels::ADMIN_FILTER_APPLY}
                    </Button>
                </div>
            </form>
        </ConditionPanel>
    }
}

#[component]
fn AdminMobileSearch(logins: AdminLogins) -> impl IntoView {
    let query = logins.query;
    let dialog_open = RwSignal::new(false);
    view! {
        <MobileSearchEntryShell
            entry_testid="admin-login-search-entry"
            search_label=labels::ADMIN_LOGIN_SEARCH.to_string()
            placeholder=labels::ADMIN_LOGIN_SEARCH
            value=Signal::derive(move || query.with(|query| query.q.clone()))
            on_input=Callback::new(move |value| logins.change_query(|query| query.set_keyword(value)))
            search_input_testid="admin-login-search-input"
            open=dialog_open
        >
            <FilterTags logins=logins />
            <AdminSearchCount logins=logins testid="admin-login-search-count" />
        </MobileSearchEntryShell>
        {move || {
            dialog_open.get().then(|| {
                let draft = RwSignal::new(query.get_untracked());
                let do_search = move || {
                    let next = draft.get_untracked();
                    dialog_open.set(false);
                    logins.change_query(|query| *query = next);
                };
                view! {
                    <SearchDialog
                        on_close=move || dialog_open.set(false)
                        on_search=do_search
                        on_clear=move || draft.update(ListQuery::clear_conditions)
                        hide_clear=move || logins.no_records() && draft.with(ListQuery::has_no_condition)
                        testid="admin-login-search-sheet"
                        extra=move || FilterField::ALL.map(|field| view! {
                            <SearchDialogTextField
                                label=field.label()
                                value=move || draft.with(|query| query.filter(field).to_string())
                                on_input=move |value| draft.update(|query| query.set_filter(field, value))
                            />
                        })
                        sort=move || view! { <AdminDialogSort draft=draft /> }
                    />
                }
            })
        }}
    }
}

#[component]
fn AdminLoginList(logins: AdminLogins) -> impl IntoView {
    let status = move || match logins.initial.get() {
        None => view! { <ListSkeleton variant=ListSkeletonVariant::Cards /> }.into_any(),
        Some(Err(message)) => {
            view! { <ListLoadError message=message on_retry=move || logins.load_first() /> }
                .into_any()
        }
        Some(Ok(())) if logins.no_records() => {
            view! { <EmptyState title=labels::LOGIN_HISTORY_EMPTY /> }.into_any()
        }
        Some(Ok(())) => view! {
            <AssetFilteredEmpty
                title=labels::ADMIN_LOGIN_EMPTY
                in_gutter=true
                on_clear=move || logins.clear_conditions()
            />
        }
        .into_any(),
    };
    view! {
        <div aria-busy=move || logins.initial.with(Option::is_none).to_string()>
            <Show when=move || !logins.entries.with(Vec::is_empty) fallback=move || status>
                <LoginEntries logins=logins />
            </Show>
        </div>
        {move || {
            logins
                .more_error
                .get()
                .map(|message| {
                    view! {
                        <admin_logins_ui::AdminListMoreError
                            message=message
                            on_retry=move || logins.load_more()
                        />
                    }
                })
        }}
        {move || {
            logins
                .has_more()
                .then(|| {
                    view! {
                        <ShowMoreButton
                            testid="admin-login-more"
                            disabled=logins.loading_more.into()
                            on_click=move || logins.load_more()
                        />
                    }
                })
        }}
    }
}

#[component]
fn LoginEntries(logins: AdminLogins) -> impl IntoView {
    let query = logins.query;
    view! {
        <div class="table-card hidden lg:block">
            <table class="asset-table login-history-table table-fixed" data-testid="admin-login-table">
                <thead><tr>
                    {SORT_COLUMNS.map(|(column, label)| view! {
                        <th scope="col" class="col-text" aria-sort=move || query.with(|query| (query.sort_by == column).then_some(if query.descending { "descending" } else { "ascending" }))>
                            <SortColumnButton label=label
                                active=Signal::derive(move || query.with(|query| query.sort_by == column))
                                descending=Signal::derive(move || query.with(|query| query.descending))
                                on_click=move || logins.sort(column) />
                        </th>
                        // 注意は結果から派生するため並べ替えは結果の列に寄せる
                        {(column == "result").then(|| view! {
                            <th scope="col">{labels::LOGIN_HISTORY_COL_ATTENTION}</th>
                        })}
                    })}
                    <th scope="col">{labels::LOGIN_HISTORY_COL_AGENT}</th>
                </tr></thead>
                <tbody>{move || logins.entries.get().into_iter().map(|entry| {
                    let email_for_copy = entry.email.clone();
                    let email_aria = labels::copy_aria_label(&entry.email);
                    view! {
                    <tr>
                        <td class="tabular-nums">{settings::format_datetime(&entry.occurred_at)}</td>
                        <td class="admin-login-email">
                            <Button
                                variant=ButtonVariant::CopyName
                                class="group flex w-full min-w-0"
                                aria_label=email_aria
                                on_click=move |_| {
                                    crate::ui::security_link::copy_to_clipboard(email_for_copy.clone());
                                }
                            >
                                <span class="min-w-0 truncate" title=entry.email.clone()>{entry.email.clone()}</span>
                                <svg
                                    xmlns="http://www.w3.org/2000/svg"
                                    width="12"
                                    height="12"
                                    viewBox="0 0 24 24"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="2"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    aria-hidden="true"
                                    class="copy-icon shrink-0"
                                >
                                    <rect x="9" y="9" width="13" height="13" rx="2" ry="2" />
                                    <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
                                </svg>
                            </Button>
                        </td>
                        <td><ResultBadge result=entry.result.clone() /></td>
                        <td><settings::AttentionCell result=entry.result /></td>
                        <td>{settings::format_place(entry.country.as_deref(), entry.region.as_deref())}</td>
                        <td>{settings::format_agent(entry.browser.as_deref(), entry.os.as_deref())}</td>
                    </tr>
                    }
                }).collect_view()}</tbody>
            </table>
        </div>
        <ul class="asset-compact-list admin-login-list lg:hidden" data-testid="admin-login-list">
            {move || logins.entries.get().into_iter().map(|entry| {
                view! {
                <li class="list-row-item">
                    <ListRowStatic
                        name=move || entry.email.clone()
                        primary=move || view! {
                            <ResultBadge result=entry.result.clone() />
                            {" "}
                            <settings::AttentionBadge result=entry.result.clone() />
                        }
                        meta=move || format!("{} · {}", settings::format_datetime(&entry.occurred_at), settings::format_place(entry.country.as_deref(), entry.region.as_deref()))
                        secondary=move || settings::format_agent(entry.browser.as_deref(), entry.os.as_deref())
                    />
                </li>
            }}).collect_view()}
        </ul>
    }
}

#[cfg(test)]
mod tests;
use crate::api::dto::PaginatedSearchResponse;
use crate::api::{ApiClient, ApiError};
use crate::features::settings;
use crate::features::settings::ResultBadge;
use crate::session::{self, SessionStore};
use crate::support::pagination;
use crate::ui::admin_logins as admin_logins_ui;
use crate::ui::asset_balance::AssetFilteredEmpty;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::empty_state::EmptyState;
use crate::ui::labels;
use crate::ui::list_row::ListRowStatic;
use crate::ui::page_frame::PageFrame;
use crate::ui::search_controls::{
    AddConditionButton, AddConditionRow, ConditionPanel, ConditionRowEnd, SearchBox,
    SearchClearButton, SearchCount, SearchTag, SearchTextInput, SortColumnButton,
};
use crate::ui::search_dialog::{
    SearchDialog, SearchDialogSortSection, SearchDialogTextField, SortSelect,
};
use crate::ui::search_entry::{MobileSearchEntryShell, ShowMoreButton};
use crate::ui::state::{ListLoadError, ListSkeleton, ListSkeletonVariant};
use leptos::prelude::*;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
struct AdminLoginEntry {
    occurred_at: String,
    email: String,
    result: String,
    country: Option<String>,
    region: Option<String>,
    browser: Option<String>,
    os: Option<String>,
}

type LoginList = PaginatedSearchResponse<AdminLoginEntry, ()>;
