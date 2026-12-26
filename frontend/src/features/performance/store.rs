use crate::api::ApiClient;
use crate::app::{self, PageStates};
use crate::features::asset_balance::Holdings;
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

#[derive(Clone, Copy)]
pub(crate) struct PerformanceStore {
    response: RwSignal<Option<(Generation, State)>>,
    revision: RwSignal<u64>,
}

impl PerformanceStore {
    fn new(holdings: Holdings) -> Self {
        let store = Self {
            response: RwSignal::new(None),
            revision: RwSignal::new(0),
        };
        Effect::watch(
            move || holdings.balances_changed.track(),
            move |(), _, _| store.invalidate(),
            false,
        );
        store
    }

    pub(crate) fn invalidate(self) {
        self.revision.update(|rev| *rev += 1);
        self.response.set(None);
    }

    fn settle(self, generation: Generation, state: State) {
        let current = self
            .response
            .with_untracked(|slot| current_state(Some(generation), slot.as_ref()));
        if matches!(current, State::Ready(..))
            && (matches!(state, State::Failed(_)) || state == current)
        {
            return;
        }
        self.response.set(Some((generation, state)));
    }
}

fn today() -> String {
    format::today_jst().map_or_else(String::new, |(y, m, d)| format!("{y:04}-{m:02}-{d:02}"))
}

pub fn load() -> (Memo<State>, Trigger) {
    let session = session::use_session();
    let retry = Trigger::new();
    let pages = use_context::<PageStates>().unwrap_or_default();
    let holdings = app::page_state(pages.holdings, Holdings::default);
    let store = app::page_state(pages.performance, || PerformanceStore::new(holdings));
    let generation = Memo::new(move |_| {
        session
            .user
            .with(Option::is_some)
            .then(|| session.generation.get())
    });
    let date = RwSignal::new(today());
    let timer = gloo_timers::callback::Interval::new(60_000, move || {
        let next = today();
        if next != date.get_untracked() {
            date.set(next);
        }
    });
    let timer = send_wrapper::SendWrapper::new(timer);
    on_cleanup(move || drop(timer));
    Effect::new(move |_| {
        retry.track();
        let Some(request) = generation.get() else {
            return;
        };
        let revision = store.revision.get();
        if store
            .response
            .with_untracked(|slot| matches!(slot, Some((_, State::Failed(_)))))
        {
            store.response.set(None);
        }
        let day = date.get();
        leptos::task::spawn_local(async move {
            let result = ApiClient::read_client()
                .get_json("/api/v1/security-performance", &[])
                .await;
            if !session.is_current(request)
                || date.try_get_untracked().as_ref() != Some(&day)
                || store.revision.get_untracked() != revision
            {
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
            store.settle(request, state);
        });
    });
    let state = Memo::new(move |_| {
        let current = generation.get();
        store
            .response
            .with(|result| current_state(current, result.as_ref()))
    });
    (state, retry)
}

fn current_state(current: Option<Generation>, result: Option<&(Generation, State)>) -> State {
    result
        .filter(|(request, _)| Some(*request) == current)
        .map_or(State::Loading, |(_, state)| state.clone())
}

#[cfg(test)]
mod tests;
