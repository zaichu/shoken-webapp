use crate::api::{ApiClient, ApiError};
#[cfg(test)]
mod tests;
use crate::session;
use crate::support::pagination;
use crate::ui::badge::{Badge, BadgeVariant};
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::confirm_modal::ConfirmDeleteModal;
use crate::ui::empty_state::EmptyState;
use crate::ui::labels;
use crate::ui::list_row::ListRowStatic;
use crate::ui::search_entry::ShowMoreButton;
use crate::ui::section_heading::SectionHeading;
use crate::ui::settings as settings_ui;
use crate::ui::state::{ListLoadError, ListSkeleton, ListSkeletonVariant};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct LoginHistoryEntry {
    occurred_at: String,
    result: String,
    country: Option<String>,
    region: Option<String>,
    browser: Option<String>,
    os: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct DeviceEntry {
    id: String,
    last_used_at: String,
    country: Option<String>,
    region: Option<String>,
    browser: Option<String>,
    os: Option<String>,
    is_current: bool,
}

impl DeviceEntry {
    fn description(&self) -> String {
        let place = self::format_place(self.country.as_deref(), self.region.as_deref());
        let agent = self::format_agent(self.browser.as_deref(), self.os.as_deref());
        format!("{place} · {agent}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct OperationLogEntry {
    occurred_at: String,
    operation: String,
    target: String,
    count: i64,
}

fn result_badge_variant(result: &str) -> BadgeVariant {
    match result {
        "failure" => BadgeVariant::Danger,
        _ => BadgeVariant::Positive,
    }
}

fn result_label(result: &str) -> &'static str {
    match result {
        "failure" => labels::LOGIN_RESULT_FAILURE,
        // 新しい端末・場所の変化もログイン自体は成功。注意は別の列に出す
        _ => labels::LOGIN_RESULT_SUCCESS,
    }
}

/// 注意の種類(バッジの文言・配色)。成否以外の記録だけ返す
pub(crate) fn attention_of(result: &str) -> Option<(&'static str, BadgeVariant)> {
    match result {
        "new_device" => Some((labels::LOGIN_RESULT_NEW_DEVICE, BadgeVariant::Info)),
        "location_changed" => Some((labels::LOGIN_RESULT_LOCATION_CHANGED, BadgeVariant::Accent)),
        _ => None,
    }
}

pub(crate) fn format_place(country: Option<&str>, region: Option<&str>) -> String {
    shared::login_display::format_place(country, region)
}

pub(crate) fn format_agent(browser: Option<&str>, os: Option<&str>) -> String {
    shared::login_display::format_agent_with_unknown_label(
        browser,
        os,
        labels::LOGIN_UNKNOWN_BROWSER,
    )
}

pub(crate) fn format_datetime(occurred_at: &str) -> String {
    shared::login_display::format_iso_utc_as_jst(occurred_at)
        .unwrap_or_else(|| occurred_at.to_string())
}

const HISTORY_PAGE_SIZE: i64 = 10;
const HISTORY_MAX_TOTAL: usize = 500;

fn history_page_size() -> usize {
    usize::try_from(HISTORY_PAGE_SIZE).unwrap_or(usize::MAX)
}

async fn fetch_history_page(limit: i64, offset: i64) -> Result<Vec<LoginHistoryEntry>, ApiError> {
    let limit_value = limit.to_string();
    let offset_value = offset.to_string();
    pagination::fetch_data_vec(
        "/api/v1/login-history",
        &[
            ("limit", limit_value.as_str()),
            ("offset", offset_value.as_str()),
        ],
    )
    .await
}

async fn fetch_devices() -> Result<Vec<DeviceEntry>, ApiError> {
    pagination::fetch_data_vec("/api/v1/devices", &[]).await
}

async fn fetch_operation_log_page(
    limit: i64,
    offset: i64,
) -> Result<Vec<OperationLogEntry>, ApiError> {
    let limit_value = limit.to_string();
    let offset_value = offset.to_string();
    pagination::fetch_data_vec(
        "/api/v1/operation-logs",
        &[
            ("limit", limit_value.as_str()),
            ("offset", offset_value.as_str()),
        ],
    )
    .await
}

fn operation_label(operation: &str) -> &'static str {
    match operation {
        "logout_all" => labels::OPERATION_LOG_LOGOUT_ALL,
        "device_revoke" => labels::OPERATION_LOG_DEVICE_REVOKE,
        _ => labels::OPERATION_LOG_CSV_DELETE,
    }
}

fn operation_target_label(target: &str) -> &'static str {
    match target {
        "dividends" => labels::OPERATION_LOG_TARGET_DIVIDENDS,
        "domestic_stocks" => labels::OPERATION_LOG_TARGET_DOMESTIC_STOCKS,
        "mutualfunds" => labels::OPERATION_LOG_TARGET_MUTUAL_FUNDS,
        "asset_balances" => labels::OPERATION_LOG_TARGET_ASSET_BALANCES,
        "fund_balances" => labels::OPERATION_LOG_TARGET_FUND_BALANCES,
        "sessions" => labels::OPERATION_LOG_TARGET_SESSIONS,
        "device" => labels::OPERATION_LOG_TARGET_DEVICE,
        _ => labels::OPERATION_LOG_TARGET_ACCOUNT,
    }
}

#[component]
pub fn SectionOperationLog() -> impl IntoView {
    let entries = RwSignal::new(Vec::<OperationLogEntry>::new());
    let initial = RwSignal::new(Option::<Result<(), String>>::None);
    let has_more = RwSignal::new(false);
    let loading_more = RwSignal::new(false);
    let more_error = RwSignal::new(Option::<String>::None);
    let load = move || {
        initial.set(None);
        has_more.set(false);
        more_error.set(None);
        leptos::task::spawn_local(async move {
            match fetch_operation_log_page(HISTORY_PAGE_SIZE, 0).await {
                Ok(rows) => {
                    has_more.set(pagination::page_is_full(rows.len(), history_page_size()));
                    entries.set(rows);
                    initial.set(Some(Ok(())));
                }
                Err(error) => initial.set(Some(Err(error.user_message()))),
            }
        });
    };
    let load_more = move || {
        if loading_more.get_untracked() {
            return;
        }
        loading_more.set(true);
        more_error.set(None);
        leptos::task::spawn_local(async move {
            let offset = i64::try_from(entries.with_untracked(Vec::len)).unwrap_or(i64::MAX);
            match fetch_operation_log_page(HISTORY_PAGE_SIZE, offset).await {
                Ok(rows) => {
                    has_more.set(pagination::page_is_full(rows.len(), history_page_size()));
                    entries.update(|all| all.extend(rows));
                }
                Err(error) => more_error.set(Some(error.user_message())),
            }
            loading_more.set(false);
        });
    };
    Effect::new(move |_| load());

    view! {
        <settings_ui::SettingsSection id="operation-log" labelledby="operation-log-heading">
            <settings_ui::SettingsPanel>
                <SectionHeading id="operation-log-heading">{labels::OPERATION_LOG_SECTION}</SectionHeading>
                {move || match initial.get() {
                    None => view! { <ListSkeleton variant=ListSkeletonVariant::Table /> }.into_any(),
                    Some(Err(message)) => view! { <ListLoadError message=message on_retry=move || load() /> }.into_any(),
                    Some(Ok(())) if entries.with(Vec::is_empty) => view! { <EmptyState title=labels::OPERATION_LOG_EMPTY.to_string() /> }.into_any(),
                    Some(Ok(())) => view! {
                        <ul class="asset-compact-list operation-log-list" role="list">
                            {entries.with(std::clone::Clone::clone).into_iter().map(|entry| {
                                let title = format!("{} · {}", operation_label(&entry.operation), operation_target_label(&entry.target));
                                let datetime = self::format_datetime(&entry.occurred_at);
                                let count = labels::operation_log_count(&entry.operation, entry.count);
                                view! {
                                    <li class="list-row-item">
                                        <ListRowStatic name=move || datetime.clone()
                                            primary=move || view! { {title.clone()} }
                                            meta=move || count.clone() secondary=move || String::new() />
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        {move || more_error.get().map(|message| view! { <settings_ui::SettingsRetry><ListLoadError message=message on_retry=move || load_more() /></settings_ui::SettingsRetry> })}
                        {move || has_more.get().then(|| view! { <ShowMoreButton testid="operation-log-more" disabled=Signal::derive(move || loading_more.get()) on_click=load_more /> })}
                    }.into_any(),
                }}
            </settings_ui::SettingsPanel>
        </settings_ui::SettingsSection>
    }
}

#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub(crate) fn ResultBadge(result: String) -> impl IntoView {
    let label = self::result_label(&result);
    let variant = self::result_badge_variant(&result);
    view! { <Badge variant=variant>{label}</Badge> }
}

/// 注意の列。該当しない記録は「—」にする
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub(crate) fn AttentionCell(result: String) -> impl IntoView {
    match self::attention_of(&result) {
        Some((label, variant)) => view! {
            <Badge variant=variant>{label}</Badge>
        }
        .into_any(),
        None => view! { {labels::MISSING} }.into_any(),
    }
}

/// スマホ行の primary に付ける注意のバッジ。該当しない記録は何も出さない
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub(crate) fn AttentionBadge(result: String) -> impl IntoView {
    match self::attention_of(&result) {
        Some((label, variant)) => view! { <Badge variant=variant>{label}</Badge> }.into_any(),
        None => ().into_any(),
    }
}

#[derive(Clone, Copy)]
struct LoginHistory {
    entries: RwSignal<Vec<LoginHistoryEntry>>,
    initial: RwSignal<Option<Result<(), String>>>,
    has_more: RwSignal<bool>,
    loading_more: RwSignal<bool>,
    more_error: RwSignal<Option<String>>,
}

impl LoginHistory {
    fn new() -> Self {
        Self {
            entries: RwSignal::new(Vec::new()),
            initial: RwSignal::new(None),
            has_more: RwSignal::new(false),
            loading_more: RwSignal::new(false),
            more_error: RwSignal::new(None),
        }
    }

    fn load(self) {
        self.initial.set(None);
        self.more_error.set(None);
        self.has_more.set(false);
        leptos::task::spawn_local(async move {
            match fetch_history_page(HISTORY_PAGE_SIZE, 0).await {
                Ok(rows) => {
                    self.has_more
                        .set(pagination::page_is_full(rows.len(), history_page_size()));
                    self.entries.set(rows);
                    self.initial.set(Some(Ok(())));
                }
                Err(error) => self.initial.set(Some(Err(error.user_message()))),
            }
        });
    }

    fn load_more(self) {
        if self.loading_more.get_untracked() {
            return;
        }
        self.loading_more.set(true);
        self.more_error.set(None);
        leptos::task::spawn_local(async move {
            let offset = i64::try_from(self.entries.with_untracked(Vec::len)).unwrap_or(i64::MAX);
            match fetch_history_page(HISTORY_PAGE_SIZE, offset).await {
                Ok(rows) => {
                    let exhausted = !pagination::page_is_full(rows.len(), history_page_size());
                    let Some(total) = self.entries.try_update(|all| {
                        all.extend(rows);
                        all.truncate(HISTORY_MAX_TOTAL);
                        all.len()
                    }) else {
                        return;
                    };
                    if exhausted || total >= HISTORY_MAX_TOTAL {
                        self.has_more.set(false);
                    }
                }
                Err(error) => self.more_error.set(Some(error.user_message())),
            }
            self.loading_more.set(false);
        });
    }
}

#[component]
pub fn SectionLoginHistory() -> impl IntoView {
    let history = LoginHistory::new();
    Effect::new(move |_| history.load());

    view! {
        <settings_ui::SettingsSection id="login-history" labelledby="login-history-heading">
            <settings_ui::SettingsPanel>
                <SectionHeading id="login-history-heading">
                    {labels::LOGIN_HISTORY_SECTION}
                </SectionHeading>
                {move || match history.initial.get() {
                    None => view! { <ListSkeleton variant=ListSkeletonVariant::Table /> }.into_any(),
                    Some(Err(message)) => {
                        view! { <ListLoadError message=message on_retry=move || history.load() /> }
                            .into_any()
                    }
                    Some(Ok(())) => {
                        let entries = history.entries.get();
                        if entries.is_empty() {
                            view! { <EmptyState title=labels::LOGIN_HISTORY_EMPTY.to_string() /> }
                                .into_any()
                        } else {
                            view! {
                                <LoginHistoryTable entries=entries.clone() />
                                <LoginHistoryCompactList entries=entries />
                                {move || {
                                    history
                                        .more_error
                                        .get()
                                        .map(|message| {
                                            view! {
                                                <settings_ui::SettingsRetry>
                                                    <ListLoadError
                                                        message=message
                                                        on_retry=move || history.load_more()
                                                    />
                                                </settings_ui::SettingsRetry>
                                            }
                                        })
                                }}
                                {move || {
                                    history
                                        .has_more
                                        .get()
                                        .then(|| {
                                            view! {
                                                <ShowMoreButton
                                                    testid="login-history-more"
                                                    disabled=history.loading_more.into()
                                                    on_click=move || history.load_more()
                                                />
                                            }
                                        })
                                }}
                            }
                                .into_any()
                        }
                    }
                }}
            </settings_ui::SettingsPanel>
        </settings_ui::SettingsSection>
    }
}

#[component]
fn LoginHistoryTable(entries: Vec<LoginHistoryEntry>) -> impl IntoView {
    view! {
        <div class="table-card max-sm:hidden">
            <table class="asset-table login-history-table">
                <thead>
                    <tr>
                        <th scope="col">{labels::LOGIN_HISTORY_COL_DATETIME}</th>
                        <th scope="col">{labels::LOGIN_HISTORY_COL_RESULT}</th>
                        <th scope="col">{labels::LOGIN_HISTORY_COL_ATTENTION}</th>
                        <th scope="col">{labels::LOGIN_HISTORY_COL_PLACE}</th>
                        <th scope="col">{labels::LOGIN_HISTORY_COL_AGENT}</th>
                    </tr>
                </thead>
                <tbody>
                    {entries
                        .into_iter()
                        .map(|entry| {
                            let place = self::format_place(entry.country.as_deref(), entry.region.as_deref());
                            let agent = self::format_agent(entry.browser.as_deref(), entry.os.as_deref());
                            view! {
                                <tr>
                                    <td class="login-history-datetime tabular-nums">
                                        {self::format_datetime(&entry.occurred_at)}
                                    </td>
                                    <td class="login-history-result">
                                        <ResultBadge result=entry.result.clone() />
                                    </td>
                                    <td class="login-history-result">
                                        <AttentionCell result=entry.result />
                                    </td>
                                    <td class="login-history-place">{place}</td>
                                    <td class="login-history-agent">{agent}</td>
                                </tr>
                            }
                        })
                        .collect_view()}
                </tbody>
            </table>
        </div>
    }
}

#[component]
fn LoginHistoryCompactList(entries: Vec<LoginHistoryEntry>) -> impl IntoView {
    view! {
        <ul class="asset-compact-list login-history-compact sm:hidden" role="list">
            {entries
                .into_iter()
                .map(|entry| {
                    let place = self::format_place(entry.country.as_deref(), entry.region.as_deref());
                    let agent = self::format_agent(entry.browser.as_deref(), entry.os.as_deref());
                    let datetime = self::format_datetime(&entry.occurred_at);
                    view! {
                        <li class="list-row-item">
                            <ListRowStatic
                                name=move || datetime.clone()
                                primary=move || view! {
                                    <ResultBadge result=entry.result.clone() />
                                    {" "}
                                    <AttentionBadge result=entry.result.clone() />
                                }
                                meta=move || place.clone()
                                secondary=move || agent.clone()
                            />
                        </li>
                    }
                })
                .collect_view()}
        </ul>
    }
}

#[component]
pub fn SectionDevices() -> impl IntoView {
    let devices = RwSignal::new(Option::<Result<Vec<DeviceEntry>, String>>::None);
    let load = move || {
        devices.set(None);
        leptos::task::spawn_local(async move {
            devices.set(Some(
                fetch_devices().await.map_err(|error| error.user_message()),
            ));
        });
    };
    Effect::new(move |_| load());
    let pending_revoke = RwSignal::new(Option::<DeviceEntry>::None);
    let logout_confirm_open = RwSignal::new(false);

    view! {
        <settings_ui::SettingsSection id="devices" labelledby="devices-heading">
            <settings_ui::SettingsPanel>
                <SectionHeading id="devices-heading">
                    {labels::REGISTERED_DEVICES_SECTION}
                </SectionHeading>
                {move || match devices.get() {
                    None => view! { <ListSkeleton variant=ListSkeletonVariant::Table /> }.into_any(),
                    Some(Err(message)) => {
                        view! { <ListLoadError message=message on_retry=load /> }.into_any()
                    }
                    Some(Ok(entries)) if entries.is_empty() => {
                        view! { <EmptyState title=labels::DEVICE_EMPTY.to_string() /> }.into_any()
                    }
                    Some(Ok(entries)) => {
                        view! { <DeviceRows entries=entries pending_revoke=pending_revoke /> }
                            .into_any()
                    }
                }}
                <settings_ui::DeviceDangerActions>
                    <Button
                        variant=ButtonVariant::SecondaryDanger(ButtonSize::Sm)
                        testid="device-logout-all"
                        on_click=move |_| logout_confirm_open.set(true)
                    >
                        {labels::DEVICE_LOGOUT_ALL}
                    </Button>
                </settings_ui::DeviceDangerActions>
            </settings_ui::SettingsPanel>
            {move || {
                pending_revoke.get().map(|entry| {
                    view! {
                        <DeviceRevokeConfirm
                            entry=entry
                            on_revoked=load
                            on_close=move || pending_revoke.set(None)
                        />
                    }
                })
            }}
            {move || {
                logout_confirm_open.get().then(|| {
                    view! { <LogoutAllConfirm on_close=move || logout_confirm_open.set(false) /> }
                })
            }}
        </settings_ui::SettingsSection>
    }
}

#[component]
fn DeviceRows(
    entries: Vec<DeviceEntry>,
    pending_revoke: RwSignal<Option<DeviceEntry>>,
) -> impl IntoView {
    view! {
        <settings_ui::DeviceList>
            {entries
                .into_iter()
                .map(|entry| {
                    view! {
                        <settings_ui::DeviceRow
                            datetime=self::format_datetime(&entry.last_used_at)
                            description=entry.description()
                            current=entry.is_current
                        >
                            <Button
                                variant=ButtonVariant::Secondary(ButtonSize::Sm)
                                testid="device-revoke"
                                on_click=move |_| pending_revoke.set(Some(entry.clone()))
                            >
                                {labels::DEVICE_REVOKE}
                            </Button>
                        </settings_ui::DeviceRow>
                    }
                })
                .collect_view()}
        </settings_ui::DeviceList>
    }
}

/// 確認ダイアログから送る削除要求の状態
#[derive(Clone, Copy)]
struct DeleteRequest {
    running: RwSignal<bool>,
    failed: RwSignal<Option<String>>,
}

impl DeleteRequest {
    fn new() -> Self {
        Self {
            running: RwSignal::new(false),
            failed: RwSignal::new(None),
        }
    }

    /// 成功時は `on_success` がダイアログごとこの状態を破棄するため、その後は signal に触れない
    fn send(self, path: String, on_success: impl FnOnce() + 'static) {
        self.running.set(true);
        self.failed.set(None);
        leptos::task::spawn_local(async move {
            match ApiClient::default_client().delete_empty(&path).await {
                Ok(()) => on_success(),
                Err(error) => {
                    self.failed.set(Some(error.user_message()));
                    self.running.set(false);
                }
            }
        });
    }
}

#[component]
fn DeviceRevokeConfirm(
    entry: DeviceEntry,
    on_revoked: impl Fn() + Copy + 'static,
    on_close: impl Fn() + Copy + 'static,
) -> impl IntoView {
    let session = session::use_session();
    let request = DeleteRequest::new();
    let description = labels::device_revoke_description(
        &self::format_datetime(&entry.last_used_at),
        entry.is_current,
        &entry.description(),
    );
    let confirm = move || {
        request.send(format!("/api/v1/devices/{}", entry.id), move || {
            on_close();
            if entry.is_current {
                session.logout_all_tabs();
            } else {
                on_revoked();
            }
        });
    };
    view! {
        <ConfirmDeleteModal
            title=labels::REGISTERED_DEVICES_SECTION.to_string()
            description=description
            warn_data_loss=false
            confirm_label=labels::DEVICE_REVOKE_CONFIRM.to_string()
            loading=Memo::new(move |_| request.running.get())
            error=request.failed
            on_confirm=confirm
            on_cancel=on_close
        />
    }
}

#[component]
fn LogoutAllConfirm(on_close: impl Fn() + Copy + 'static) -> impl IntoView {
    let session = session::use_session();
    let request = DeleteRequest::new();
    let confirm = move || {
        request.send("/api/v1/sessions".to_string(), move || {
            on_close();
            session.logout_all_tabs();
        });
    };
    view! {
        <ConfirmDeleteModal
            title=labels::DEVICE_LOGOUT_ALL.to_string()
            description=labels::OPERATION_LOG_TARGET_SESSIONS.to_string()
            warn_data_loss=false
            confirm_label=labels::DEVICE_LOGOUT_ALL.to_string()
            loading=Memo::new(move |_| request.running.get())
            error=request.failed
            on_confirm=confirm
            on_cancel=on_close
        />
    }
}
