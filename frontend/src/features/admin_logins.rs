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

    fn set_filter(&mut self, field: &'static str, value: String) {
        match field {
            "email" => self.email = value,
            "place" => self.place = value,
            _ => self.q = value,
        }
        self.page = 1;
    }

    fn pairs(&self) -> Vec<(&'static str, String)> {
        vec![
            ("page", self.page.to_string()),
            ("per_page", "50".into()),
            ("q", self.q.clone()),
            ("email", self.email.clone()),
            ("place", self.place.clone()),
            ("sort_by", self.sort_by.into()),
            (
                "sort_order",
                if self.descending { "desc" } else { "asc" }.into(),
            ),
        ]
    }
}

const SORT_COLUMNS: [(&str, &str); 4] = [
    ("occurred_at", labels::LOGIN_HISTORY_COL_DATETIME),
    ("email", labels::ADMIN_LOGIN_EMAIL),
    ("result", labels::LOGIN_HISTORY_COL_RESULT),
    ("place", labels::LOGIN_HISTORY_COL_PLACE),
];

fn sort_label(sort_by: &str) -> &'static str {
    SORT_COLUMNS
        .iter()
        .find(|(column, _)| *column == sort_by)
        .map_or(labels::LOGIN_HISTORY_COL_DATETIME, |(_, label)| *label)
}

/// 並べ替え対象ごとの順序の言葉(降順・昇順の順)。日時は新しい順・古い順、
/// 文字の列はあいうえお順・逆順にし、ほかの画面と同じ考え方にそろえる
fn order_labels(sort_by: &str) -> (&'static str, &'static str) {
    if sort_by == "occurred_at" {
        (labels::SORT_NEWEST_FIRST, labels::SORT_OLDEST_FIRST)
    } else {
        (labels::SORT_ALPHA_LAST, labels::SORT_ALPHA_FIRST)
    }
}

fn sort_order_label(sort_by: &str, descending: bool) -> &'static str {
    let (descending_label, ascending_label) = order_labels(sort_by);
    if descending {
        descending_label
    } else {
        ascending_label
    }
}

/// スマホのダイアログの中身。キーワードの入力と並べ替えの選択を
/// 下書きの上で編集し、検索で一覧へ反映する。メール・場所の絞り込みは
/// キーワード(メール・場所の両方に当たる)1つにまとめ、欄は作らない
#[component]
fn AdminDialogFields(
    draft: RwSignal<ListQuery>,
    on_search: impl Fn() + Copy + 'static + Send + Sync,
) -> impl IntoView {
    let search_callback = Callback::new(move |()| on_search());
    let draft_text = move || draft.with(|query| query.q.clone());
    let set_draft_text = move |value: String| draft.update(|query| query.q = value);
    view! {
        <DialogStack>
            <section aria-label=labels::SEARCH>
                <p class="search-dialog-section-title">{labels::SEARCH}</p>
                <div class="search-dialog-field">
                    <SearchBox>
                        <SearchTextInput
                            placeholder=labels::search_placeholder(labels::ADMIN_LOGIN_SEARCH)
                            testid="admin-login-search-input"
                            value=draft_text
                            on_input=set_draft_text
                            on_enter=search_callback
                        />
                    </SearchBox>
                    <p class="search-dialog-hint">{labels::search_placeholder(labels::ADMIN_LOGIN_SEARCH)}</p>
                </div>
            </section>
            <section aria-label=labels::SORT_BY.to_string()>
                <p class="search-dialog-section-title">{labels::SORT_BY}</p>
                <div class="search-dialog-sort-row">
                    <div>
                        <DialogField label=labels::SORT_TARGET>
                            <Select
                                value=Signal::derive(move || draft.with(|query| query.sort_by.to_string()))
                                aria_label=labels::SORT_TARGET.to_string()
                                testid="admin-login-dialog-sort-target"
                                class="search-dialog-select".to_string()
                                on_change=move |next: String| {
                                    let next: &'static str = SORT_COLUMNS
                                        .iter()
                                        .find(|(column, _)| *column == next)
                                        .map_or("occurred_at", |(column, _)| *column);
                                    draft.update(|query| query.sort_by = next);
                                }
                            >
                                {SORT_COLUMNS
                                    .iter()
                                    .map(|(column, label)| {
                                        view! { <option value=*column>{*label}</option> }
                                    })
                                    .collect_view()}
                            </Select>
                        </DialogField>
                    </div>
                    <div>
                        <DialogField label=labels::SORT_ORDER_LABEL>
                            <Select
                                value=Signal::derive(move || if draft.with(|query| query.descending) { "desc".to_string() } else { "asc".to_string() })
                                aria_label=labels::SORT_ORDER_LABEL.to_string()
                                testid="admin-login-dialog-sort-order"
                                class="search-dialog-select".to_string()
                                on_change=move |next: String| {
                                    draft.update(|query| query.descending = next != "asc");
                                }
                            >
                                // option 自体は固定し文言だけ追随させる。要素を作り直すと
                                // ブラウザが先頭を選び直す一方 prop:value は当て直されず、
                                // 表示と draft.descending が食い違う
                                <option value="desc">
                                    {move || order_labels(draft.with(|query| query.sort_by)).0}
                                </option>
                                <option value="asc">
                                    {move || order_labels(draft.with(|query| query.sort_by)).1}
                                </option>
                            </Select>
                        </DialogField>
                    </div>
                </div>
            </section>
        </DialogStack>
    }
}

#[component]
pub fn AdminLoginsPage() -> impl IntoView {
    let session = session::use_session();
    let query = RwSignal::new(ListQuery::default());
    let entries = RwSignal::new(Vec::<AdminLoginEntry>::new());
    let total = RwSignal::new(Option::<i64>::None);
    let initial = RwSignal::new(Option::<Result<(), String>>::None);
    let loading_more = RwSignal::new(false);
    let more_error = RwSignal::new(Option::<String>::None);
    let request_id = RwSignal::new(0u64);
    let panel_open = RwSignal::new(Option::<&'static str>::None);
    let dialog_open = RwSignal::new(false);
    let email_ref = NodeRef::<leptos::html::Button>::new();
    let place_ref = NodeRef::<leptos::html::Button>::new();
    let close_panel = move || {
        let field = panel_open.get_untracked();
        panel_open.set(None);
        let reference = if field == Some("email") {
            email_ref
        } else {
            place_ref
        };
        if let Some(button) = reference.get() {
            let _ = button.focus();
        }
    };

    let fetch_page = move |params: ListQuery, is_first: bool| {
        let generation = session.generation.get_untracked();
        if !session.is_admin.get_untracked() || session.user.get_untracked().is_none() {
            return;
        }
        let id = request_id.get_untracked() + 1;
        request_id.set(id);
        if is_first {
            initial.set(None);
            loading_more.set(false);
        } else {
            loading_more.set(true);
        }
        more_error.set(None);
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
                || request_id.try_get_untracked() != Some(id)
            {
                return;
            }
            if matches!(response, Err(ApiError::Http { status: 403, .. })) {
                session.is_admin.set(false);
                return;
            }
            match response {
                Ok(response) => {
                    total.set(Some(response.total));
                    if is_first {
                        entries.set(response.data);
                        initial.set(Some(Ok(())));
                    } else {
                        query.update(|query| query.page = loaded_page);
                        entries.update(|all| all.extend(response.data));
                    }
                }
                Err(error) => {
                    if is_first {
                        initial.set(Some(Err(error.user_message())));
                    } else {
                        more_error.set(Some(error.user_message()));
                    }
                }
            }
            if !is_first {
                loading_more.set(false);
            }
        });
    };
    let load_first = move || {
        query.update(|query| query.page = 1);
        fetch_page(query.get_untracked(), true);
    };
    let load_more = move || {
        if loading_more.get_untracked() {
            return;
        }
        let mut params = query.get_untracked();
        params.page += 1;
        fetch_page(params, false);
    };
    // 管理者と利用者が確定したら初回を取得する。以後の絞り込み・並べ替えは
    // 各操作から load_first を呼ぶ(Effect で query を追わない)
    Effect::new(move |_| {
        if !session.is_admin.get() || session.user.get().is_none() {
            return;
        }
        let _ = session.generation.get();
        load_first();
    });
    let has_more = move || {
        let ready = initial.with(|state| matches!(state, Some(Ok(()))));
        pagination::has_more_by_total(ready, entries.with(Vec::len), total.get_untracked())
    };
    let email_tag = Memo::new(move |_| query.with(|query| query.email.clone()));
    let place_tag = Memo::new(move |_| query.with(|query| query.place.clone()));
    let search_count_total =
        move || usize::try_from(total.get().unwrap_or(0).max(0)).unwrap_or(usize::MAX);
    let sort_summary = move || {
        format!(
            "{} {}",
            sort_label(query.with(|query| query.sort_by)),
            sort_order_label(
                query.with(|query| query.sort_by),
                query.with(|query| query.descending)
            ),
        )
    };
    let sort_summary = Signal::derive(sort_summary);

    view! {
        <PageFrame title=labels::ADMIN_LOGINS>
            <admin_logins_ui::AdminPcSearchArea>
                    <SearchBox>
                        <SearchTag label=labels::ADMIN_LOGIN_EMAIL value=Memo::new(move |_| query.with(|query| query.email.clone()))
                            on_clear=move || { query.update(|query| query.set_filter("email", String::new())); load_first(); } />
                        <SearchTag label=labels::LOGIN_HISTORY_COL_PLACE value=Memo::new(move |_| query.with(|query| query.place.clone()))
                            on_clear=move || { query.update(|query| query.set_filter("place", String::new())); load_first(); } />
                        <SearchTextInput placeholder=labels::search_placeholder(labels::ADMIN_LOGIN_SEARCH)
                            value=move || query.with(|query| query.q.clone())
                            on_input=move |value| { query.update(|query| query.set_filter("q", value)); load_first(); } />
                    </SearchBox>
                    <AddConditionRow show_label=true>
                        <AddConditionButton label=labels::ADMIN_LOGIN_EMAIL expanded=move || panel_open.get() == Some("email") node_ref=email_ref
                            on_click=move || panel_open.set(Some("email")) />
                        <AddConditionButton label=labels::LOGIN_HISTORY_COL_PLACE expanded=move || panel_open.get() == Some("place") node_ref=place_ref
                            on_click=move || panel_open.set(Some("place")) />
                        {move || panel_open.get().map(|field| {
                            let draft = RwSignal::new(query.with(|query| if field == "email" { query.email.clone() } else { query.place.clone() }));
                            let label = if field == "email" { labels::ADMIN_LOGIN_EMAIL } else { labels::LOGIN_HISTORY_COL_PLACE };
                            view! {
                                <ConditionPanel title=label on_close=close_panel>
                                    <form on:submit=move |event| {
                                        event.prevent_default();
                                        query.update(|query| query.set_filter(field, draft.get_untracked()));
                                        close_panel();
                                        load_first();
                                    }>
                                        <SearchTextInput placeholder=labels::search_placeholder(label) value=move || draft.get() on_input=move |value| draft.set(value) />
                                        <div class="condition-panel-actions">
                                            <Button variant=ButtonVariant::Primary(ButtonSize::Md) submit=true on_click=move |_| {}>{labels::ADMIN_FILTER_APPLY}</Button>
                                        </div>
                                    </form>
                                </ConditionPanel>
                            }
                        })}
                        <ConditionRowEnd>
                            <span role="status" aria-live="polite">
                                <SearchCount
                                    filtered=move || entries.with(Vec::len)
                                    total=search_count_total
                                    testid="admin-login-search-count-pc"
                                />
                            </span>
                            <SearchClearButton disabled=move || query.with(|query| query.q.is_empty() && query.email.is_empty() && query.place.is_empty())
                                on_clear=move || { query.update(|query| { query.q.clear(); query.email.clear(); query.place.clear(); query.page = 1; }); load_first(); } />
                        </ConditionRowEnd>
                    </AddConditionRow>
            </admin_logins_ui::AdminPcSearchArea>
            <MobileSearchEntryShell
                entry_testid="admin-login-search-entry"
                search_label=labels::ADMIN_LOGIN_SEARCH.to_string()
                sort_summary=sort_summary
                open=dialog_open
            >
                <SearchTag label=labels::ADMIN_LOGIN_EMAIL value=email_tag
                    on_clear=move || { query.update(|query| query.set_filter("email", String::new())); load_first(); } />
                <SearchTag label=labels::LOGIN_HISTORY_COL_PLACE value=place_tag
                    on_clear=move || { query.update(|query| query.set_filter("place", String::new())); load_first(); } />
                <SearchCount
                    filtered=move || entries.with(Vec::len)
                    total=search_count_total
                    testid="admin-login-search-count"
                />
            </MobileSearchEntryShell>
            {move || {
                dialog_open.get().then(|| {
                    let draft = RwSignal::new(query.get_untracked());
                    let do_search = move || {
                        query.set(draft.get_untracked());
                        dialog_open.set(false);
                        load_first();
                    };
                    let do_clear = move || {
                        draft.update(|query| query.q.clear());
                    };
                    view! {
                        <SearchDialog
                            title=labels::SEARCH_AND_SORT.to_string()
                            on_close=move || dialog_open.set(false)
                            on_search=do_search
                            on_clear=do_clear
                            testid="admin-login-search-sheet"
                        >
                            <AdminDialogFields draft=draft on_search=do_search />
                        </SearchDialog>
                    }
                })
            }}
            <admin_logins_ui::AdminTableNote>{labels::LOGIN_HISTORY_LEGEND}</admin_logins_ui::AdminTableNote>
            <div aria-busy=move || initial.with(std::option::Option::is_none).to_string()>
                {move || match initial.get() {
                    None => view! { <ListSkeleton variant=ListSkeletonVariant::Table /> }.into_any(),
                    Some(Err(message)) => view! { <ListLoadError message=message on_retry=load_first /> }.into_any(),
                    Some(Ok(())) if entries.with(Vec::is_empty) => view! {
                        <EmptyState title=labels::ADMIN_LOGIN_EMPTY.to_string()>
                            <div>
                                <Button
                                    variant=ButtonVariant::Secondary(ButtonSize::Sm)
                                    testid="admin-login-empty-clear"
                                    on_click=move |_| {
                                        query.update(|query| {
                                            query.q.clear();
                                            query.email.clear();
                                            query.place.clear();
                                            query.page = 1;
                                        });
                                        load_first();
                                    }
                                >
                                    {labels::SEARCH_CLEAR_ALL}
                                </Button>
                            </div>
                        </EmptyState>
                    }.into_any(),
                    Some(Ok(())) => view! { <LoginEntries entries=entries.get() query=query reload=load_first /> }.into_any(),
                }}
            </div>
            {move || {
                more_error
                    .get()
                    .map(|message| {
                        view! {
                            <admin_logins_ui::AdminListMoreError
                                message=message
                                on_retry=load_more
                            />
                        }
                    })
            }}
            {move || {
                has_more()
                    .then(|| {
                        view! {
                            <ShowMoreButton
                                testid="admin-login-more"
                                disabled=Signal::derive(move || loading_more.get())
                                on_click=load_more
                            />
                        }
                    })
            }}
        </PageFrame>
    }
}

#[component]
fn LoginEntries(
    entries: Vec<AdminLoginEntry>,
    query: RwSignal<ListQuery>,
    reload: impl Fn() + Copy + 'static + Send + Sync,
) -> impl IntoView {
    let mobile = entries.clone();
    view! {
        <div class="table-card hidden lg:block">
            <table class="asset-table login-history-table table-fixed" data-testid="admin-login-table">
                <thead><tr>
                    {SORT_COLUMNS.map(|(column, label)| view! {
                        <th scope="col" aria-sort=move || query.with(|query| (query.sort_by == column).then_some(if query.descending { "descending" } else { "ascending" }))>
                            <SortColumnButton label=label
                                active=Signal::derive(move || query.with(|query| query.sort_by == column))
                                descending=Signal::derive(move || query.with(|query| query.descending))
                                on_click=move || { query.update(|query| query.select_sort(column)); reload(); } />
                        </th>
                        // 注意は結果から派生するため並べ替えは結果の列に寄せる
                        {(column == "result").then(|| view! {
                            <th scope="col">{labels::LOGIN_HISTORY_COL_ATTENTION}</th>
                        })}
                    })}
                    <th scope="col">{labels::LOGIN_HISTORY_COL_AGENT}</th>
                </tr></thead>
                <tbody>{entries.into_iter().map(|entry| {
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
                        <td>{settings::format_place(&entry.country, &entry.region)}</td>
                        <td>{settings::format_agent(&entry.browser, &entry.os)}</td>
                    </tr>
                    }
                }).collect_view()}</tbody>
            </table>
        </div>
        <ul class="asset-compact-list lg:hidden" data-testid="admin-login-list">
            {mobile.into_iter().map(|entry| {
                let attention_result = entry.result.clone();
                view! {
                <li class="list-row-item">
                    <ListRowStatic
                        name=move || entry.email.clone()
                        primary=move || view! {
                            <ResultBadge result=entry.result.clone() />
                            {" "}
                            <settings::AttentionBadge result=entry.result.clone() />
                        }
                        meta=move || view! {
                            {format!("{} · {}", settings::format_datetime(&entry.occurred_at), settings::format_place(&entry.country, &entry.region))}
                            <settings::AttentionNote result=attention_result.clone() />
                        }
                        secondary=move || settings::format_agent(&entry.browser, &entry.os)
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
use crate::session;
use crate::support::pagination;
use crate::ui::admin_logins as admin_logins_ui;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::dialog::{DialogField, DialogStack};
use crate::ui::empty_state::EmptyState;
use crate::ui::labels;
use crate::ui::list_row::ListRowStatic;
use crate::ui::page_frame::PageFrame;
use crate::ui::search_controls::{
    AddConditionButton, AddConditionRow, ConditionPanel, ConditionRowEnd, SearchBox,
    SearchClearButton, SearchCount, SearchTag, SearchTextInput, SortColumnButton,
};
use crate::ui::search_dialog::SearchDialog;
use crate::ui::search_entry::{MobileSearchEntryShell, ShowMoreButton};
use crate::ui::select::Select;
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
