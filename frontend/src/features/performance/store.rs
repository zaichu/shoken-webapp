use crate::api::ApiClient;
use crate::session::{self, Generation};
use crate::ui::format;
use leptos::prelude::*;
use shared::security_performance::SecurityPerformanceResponse;
use std::sync::Arc;

#[derive(Clone, PartialEq)]
pub enum State {
    Loading,
    Failed(String),
    Ready(Arc<SecurityPerformanceResponse>, String),
}

fn sale_time() -> (String, bool) {
    let now = js_sys::Date::new_0();
    let date = format::jst_date(&String::from(now.to_iso_string()))
        .map_or_else(String::new, |(y, m, d)| format!("{y:04}-{m:02}-{d:02}"));
    let time = ((now.get_utc_hours() + 9) % 24, now.get_utc_minutes());
    (date, time >= (15, 30))
}

pub fn load() -> (Memo<State>, Trigger, ReadSignal<bool>) {
    let session = session::use_session();
    let retry = Trigger::new();
    let response = RwSignal::new(None::<(Generation, State)>);
    let generation = Memo::new(move |_| {
        session
            .user
            .with(Option::is_some)
            .then(|| session.generation.get())
    });
    let (day, closed) = sale_time();
    let date = RwSignal::new(day);
    let (after_close, set_after_close) = signal(closed);
    let timer = gloo_timers::callback::Interval::new(1_000, move || {
        let (next, closed) = sale_time();
        if closed != after_close.get_untracked() {
            set_after_close.set(closed);
        }
        if next != date.get_untracked() {
            date.set(next);
        }
    });
    let timer = send_wrapper::SendWrapper::new(timer);
    on_cleanup(move || drop(timer));
    Effect::new(move |_| {
        retry.track();
        response.set(None);
        let Some(request) = generation.get() else {
            return;
        };
        let day = date.get();
        leptos::task::spawn_local(async move {
            let result = ApiClient::read_client()
                .get_json("/api/v1/security-performance", &[])
                .await;
            if !session.is_current(request) || date.try_get_untracked().as_ref() != Some(&day) {
                return;
            }
            let state = match result {
                Ok(report) => State::Ready(Arc::new(report), day),
                Err(error) if error.is_unauthorized() => {
                    session.mark_unauthenticated();
                    return;
                }
                Err(error) => State::Failed(error.user_message()),
            };
            response.set(Some((request, state)));
        });
    });
    let state = Memo::new(move |_| {
        let current = generation.get();
        response.with(|result| current_state(current, result.as_ref()))
    });
    (state, retry, after_close)
}

fn current_state(current: Option<Generation>, result: Option<&(Generation, State)>) -> State {
    result
        .filter(|(request, _)| Some(*request) == current)
        .map_or(State::Loading, |(_, state)| state.clone())
}

#[cfg(test)]
mod tests;
