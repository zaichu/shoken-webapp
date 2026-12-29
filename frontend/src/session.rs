mod cross_tab;
mod idle;
mod pending_logout;
mod probe;

use crate::api::dto::{MessageResponse, SessionUser};
use crate::api::{ApiClient, ApiError};
use leptos::prelude::*;
use std::cell::Cell;

thread_local! {
    // spawn_local の中では Leptos のコンテキストを参照できない。
    static SESSION: Cell<Option<SessionStore>> = const { Cell::new(None) };
}

pub(crate) fn current_user_id() -> Option<String> {
    SESSION
        .get()?
        .user
        .with_untracked(|user| user.as_ref().map(|user| user.id.clone()))
}

pub(crate) fn on_user_mismatch(expected: &str) {
    if let Some(session) = SESSION.get()
        && session
            .user
            .with_untracked(|user| user.as_ref().is_some_and(|user| user.id == expected))
    {
        session.reload();
    }
}

#[derive(serde::Deserialize)]
pub(crate) struct SessionResponse {
    #[serde(flatten)]
    user: SessionUser,
    #[serde(default)]
    is_admin: bool,
}

pub(crate) fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|window| window.local_storage().ok().flatten())
}

fn oauth_authorize_url() -> String {
    format!("{}/api/v1/oauth/google/authorize", ApiClient::base_url())
}

const DELETE_ACCOUNT_MAX_RETRIES: u32 = 3;
const DELETE_ACCOUNT_RETRY_DELAY_MS: u32 = 1_000;

// プローブ(3秒で打ち切り)に続く撃ち直しの時間予算
const PROBE_FOLLOWUP_TIMEOUT_MS: u64 = 7_000;

// 応答喪失はセッションの生死で再送可否を分ける(HTTP拒否は確定失敗)
async fn delete_with_verification(
    client: &ApiClient,
    session: SessionStore,
    generation: Generation,
    expected_user_id: &str,
) -> Result<(), ApiError> {
    let mut retries = 0;
    loop {
        if !session.is_current(generation) {
            return Err(ApiError::Cancelled);
        }
        let error = match client.delete_empty("/api/v1/account").await {
            Ok(()) => return Ok(()),
            Err(error) => error,
        };
        if !matches!(error, ApiError::Network | ApiError::Timeout) {
            return Err(error);
        }
        match ApiClient::auth_client()
            .get_json::<SessionUser>("/api/v1/session", &[])
            .await
        {
            Ok(user) if user.id != expected_user_id => return Err(ApiError::Cancelled),
            // セッション失効は削除済みか通常の失効か区別できないため、成功とはみなさない
            Err(error) if error.is_unauthorized() => return Err(error),
            _ => {}
        }
        if retries >= DELETE_ACCOUNT_MAX_RETRIES {
            return Err(error);
        }
        gloo_timers::future::TimeoutFuture::new(DELETE_ACCOUNT_RETRY_DELAY_MS << retries).await;
        retries += 1;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Generation(u64);

impl Generation {
    pub const fn next(self) -> Self {
        Self(self.0 + 1)
    }

    const fn advance(&mut self) {
        *self = self.next();
    }
}

#[derive(Clone, Copy)]
pub struct SessionStore {
    pub user: RwSignal<Option<SessionUser>>,
    pub is_admin: RwSignal<bool>,
    pub loaded: RwSignal<bool>,
    pub generation: RwSignal<Generation>,
    pub(crate) history_scope: Memo<u64>,
    pub connection_error: RwSignal<Option<ApiError>>,
    logout_epoch: RwSignal<u64>,
}

impl SessionStore {
    pub fn new() -> Self {
        let generation = RwSignal::new(Generation::default());
        Self {
            user: RwSignal::new(None),
            is_admin: RwSignal::new(false),
            loaded: RwSignal::new(false),
            generation,
            // 履歴は再読み込み後も残るが、世代番号は同じ値から始まる。
            history_scope: Memo::new(move |_| {
                generation.track();
                js_sys::Math::random().to_bits()
            }),
            connection_error: RwSignal::new(None),
            logout_epoch: RwSignal::new(0),
        }
    }

    pub fn is_current(&self, generation: Generation) -> bool {
        self.generation.get_untracked() == generation
    }

    fn same_identity(old: Option<&SessionUser>, new: Option<&SessionUser>) -> bool {
        match (old, new) {
            (Some(a), Some(b)) => a.id == b.id,
            (None, None) => true,
            _ => false,
        }
    }

    fn set_user(&self, user: Option<SessionUser>) {
        let previous = self.user.get_untracked();
        if user.is_none() || !Self::same_identity(previous.as_ref(), user.as_ref()) {
            self.is_admin.set(false);
        }
        if previous.is_some() && !Self::same_identity(previous.as_ref(), user.as_ref()) {
            self.generation.update(Generation::advance);
        }
        self.user.set(user);
    }

    pub async fn check(&self) {
        self.refresh(true).await;
    }

    fn reload(self) {
        self.loaded.set(false);
        self.mark_unauthenticated();
        leptos::task::spawn_local(async move {
            self.refresh(false).await;
        });
    }

    async fn refresh(&self, notify_login: bool) {
        let epoch = self.logout_epoch.get_untracked();
        let client = ApiClient::auth_client();
        // プローブの結果は起動時の1回だけ使う。4xx の確定した拒否以外は撃ち直す
        let fetched: Result<Option<SessionResponse>, ApiError> = match probe::take().await {
            probe::Probe::Authenticated(user) => Ok(Some(user)),
            probe::Probe::Anonymous => Ok(None),
            probe::Probe::Retry => client
                .with_timeout_ms(PROBE_FOLLOWUP_TIMEOUT_MS)
                .with_max_retries(0)
                .get_json::<SessionResponse>("/api/v1/session", &[])
                .await
                .map(Some),
            probe::Probe::Missing => client
                .get_json::<SessionResponse>("/api/v1/session", &[])
                .await
                .map(Some),
        };
        let (response, error) = match fetched {
            Ok(response) => (
                response.filter(|response| !response.user.id.is_empty()),
                None,
            ),
            Err(error) => (None, Some(error)),
        };
        let pending = pending_logout::is_pending();
        batch(|| {
            if self.check_result_applies(epoch, pending) {
                if notify_login && let Some(response) = &response {
                    cross_tab::notify_login(&response.user.id);
                }
                self.apply_fetched(response, error);
            } else if pending {
                self.set_user(None);
                self.connection_error.set(None);
            } else {
                // 別タブの通知で取り直したセッションを古い応答で消さない
                return;
            }
            self.loaded.set(true);
        });
    }

    fn check_result_applies(&self, epoch: u64, pending_logout: bool) -> bool {
        !pending_logout && self.logout_epoch.get_untracked() == epoch
    }

    pub fn mark_unauthenticated(&self) {
        self.logout_epoch.update(|epoch| *epoch += 1);
        self.connection_error.set(None);
        self.set_user(None);
    }

    pub fn apply_fetched(&self, response: Option<SessionResponse>, error: Option<ApiError>) {
        if let Some(error) = error {
            if error.is_server_error() {
                self.connection_error.set(Some(error));
            } else {
                self.connection_error.set(None);
                self.set_user(None);
            }
            return;
        }
        self.connection_error.set(None);
        if let Some(response) = response.filter(|response| !response.user.id.is_empty()) {
            let is_admin = response.is_admin;
            self.set_user(Some(response.user));
            self.is_admin.set(is_admin);
        } else {
            self.set_user(None);
            self.is_admin.set(false);
        }
    }

    pub fn logout_all_tabs(&self) {
        self.mark_unauthenticated();
        self.loaded.set(true);
        cross_tab::notify_logout();
    }

    pub async fn logout(&self) {
        // 送信途中で閉じられても起動時に再送できるよう、結果を待たず先に記録する
        let recorded = pending_logout::mark();
        self.logout_all_tabs();
        pending_logout::send(recorded).await;
    }

    pub async fn delete_account(
        &self,
        expected_user_id: &str,
        generation: Generation,
    ) -> Result<(), ApiError> {
        if !self.is_current(generation)
            || !self
                .user
                .with_untracked(|user| user.as_ref().is_some_and(|u| u.id == expected_user_id))
        {
            return Err(ApiError::Cancelled);
        }
        let client = ApiClient::default_client().with_max_retries(0);
        let result = match client
            .post_json::<serde_json::Value, MessageResponse>(
                "/api/v1/account-deletion-confirmations",
                &serde_json::json!({"expected_user_id": expected_user_id}),
            )
            .await
        {
            Err(ApiError::Http { status: 403, .. }) => Err(ApiError::Cancelled),
            Err(error) => Err(error),
            Ok(_) => delete_with_verification(&client, *self, generation, expected_user_id).await,
        };
        if self.is_current(generation) {
            match &result {
                Ok(()) | Err(ApiError::Http { status: 401, .. }) => self.logout_all_tabs(),
                // 切り替え先の利用者のタブにはログアウトを通知しない
                Err(ApiError::Cancelled) => self.mark_unauthenticated(),
                Err(_) => {}
            }
        }
        result
    }

    pub fn login() {
        leptos::task::spawn_local(cross_tab::with_session_lock(async {
            pending_logout::finish_before_login().await;
            Self::redirect_to(&oauth_authorize_url());
        }));
    }

    fn redirect_to(path: &str) {
        if let Some(window) = web_sys::window() {
            let _ = window.location().set_href(path);
        }
    }
}

impl Default for SessionStore {
    fn default() -> Self {
        Self::new()
    }
}

pub fn provide_session(idle_minutes: RwSignal<u32>) -> SessionStore {
    let session = SessionStore::new();
    SESSION.set(Some(session));
    provide_context(session);
    idle::watch_idle_logout(session, idle_minutes);
    cross_tab::watch_notifications(session);
    let startup = session;
    leptos::task::spawn_local(async move {
        // 保留中はセッション確認を行わず、先にログアウトを完了させる
        if pending_logout::is_pending() {
            startup.logout_all_tabs();
            pending_logout::send(true).await;
            return;
        }
        startup.check().await;
    });
    session
}

pub fn use_session() -> SessionStore {
    expect_context::<SessionStore>()
}

#[cfg(test)]
mod tests;
