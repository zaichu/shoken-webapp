use crate::api::{ApiClient, ApiError};
use crate::session::{self, cross_tab};
use gloo_timers::future::TimeoutFuture;
use std::cell::Cell;

const STORAGE_KEY: &str = "pending_logout";
const RETRY_DELAYS_MS: [u32; 3] = [10_000, 30_000, 60_000];

fn retry_delay_ms(attempt: u32) -> u32 {
    RETRY_DELAYS_MS[(attempt as usize).min(RETRY_DELAYS_MS.len() - 1)]
}

// 401(サーバー側でセッションが既に無い)も成功扱いにして再試行を止める
const fn is_finished(result: &Result<(), ApiError>) -> bool {
    match result {
        Ok(()) => true,
        Err(error) => error.is_unauthorized(),
    }
}

trait FlagStore {
    fn is_set(&self) -> bool;
    fn set(&self) -> bool;
    fn clear(&self);
}

// localStorage が使えない環境では読み書きを捨て、保留なしとして扱う
struct LocalStore;

impl FlagStore for LocalStore {
    fn is_set(&self) -> bool {
        session::local_storage()
            .and_then(|storage| storage.get_item(STORAGE_KEY).ok().flatten())
            .is_some()
    }

    fn set(&self) -> bool {
        session::local_storage().is_some_and(|storage| storage.set_item(STORAGE_KEY, "1").is_ok())
    }

    fn clear(&self) {
        if let Some(storage) = session::local_storage() {
            let _ = storage.remove_item(STORAGE_KEY);
        }
    }
}

fn is_pending_in(store: &impl FlagStore) -> bool {
    store.is_set()
}

fn mark_in(store: &impl FlagStore) -> bool {
    store.set()
}

fn clear_in(store: &impl FlagStore) {
    store.clear();
}

pub fn is_pending() -> bool {
    is_pending_in(&LocalStore)
}

pub fn mark() -> bool {
    mark_in(&LocalStore)
}

fn clear() {
    clear_in(&LocalStore);
}

thread_local! {
    static RETRY_RUNNING: Cell<bool> = const { Cell::new(false) };
}

pub async fn finish_before_login() {
    if is_pending() {
        let client = ApiClient::auth_client().with_max_retries(0);
        // 失敗しても消す。記録を残すと戻ってきたとき新しいセッションまで消える
        let _ = client.delete_empty("/api/v1/session").await;
        clear();
    }
}

async fn send_once(recorded: bool) {
    cross_tab::with_session_lock(async move {
        // 保存できなかった初回だけは保留フラグなしでも送る。
        if recorded && !is_pending() {
            return;
        }
        let client = ApiClient::default_client().with_max_retries(0);
        if is_finished(&client.delete_empty("/api/v1/session").await) {
            clear();
        }
    })
    .await;
}

pub async fn send(recorded: bool) {
    send_once(recorded).await;
    if !is_pending() || RETRY_RUNNING.with(|running| running.replace(true)) {
        return;
    }
    leptos::task::spawn_local(async move {
        let mut attempt = 0;
        while is_pending() {
            TimeoutFuture::new(retry_delay_ms(attempt)).await;
            send_once(true).await;
            attempt += 1;
        }
        RETRY_RUNNING.with(|running| running.set(false));
    });
}

#[cfg(test)]
mod tests;
