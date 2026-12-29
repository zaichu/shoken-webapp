use crate::api::{ApiClient, ApiError};
use crate::app::{self, PageStates};
use crate::features::asset_balance::Holdings;
use crate::session::{self, Generation, SessionStore};
use crate::support::clock;
use leptos::prelude::*;
use shared::security_performance::SecurityPerformanceResponse;
use std::sync::Arc;

#[derive(Clone, PartialEq)]
pub enum State {
    Loading,
    Failed(String, String),
    Ready(Arc<SecurityPerformanceResponse>, String, String),
}

impl State {
    fn for_date(self, today: &str) -> Self {
        let Self::Ready(mut data, fetched, period) = self else {
            return self;
        };
        if fetched == today {
            return Self::Ready(data, fetched, period);
        }
        let year = |date: &str| shared::format::date_parts(date).map(|(year, _, _)| year);
        match (year(&fetched), year(today)) {
            (Some(from), Some(to)) if from == to => {}
            (Some(from), Some(to)) if to == from + 1 => {
                // 年明けの再取得を待つ間だけ、取得時の翌年分を今年分として使う。
                let (Some(pnl), Some(dividends)) = (
                    data.next_year_taxable_realized_pnl,
                    data.next_year_taxable_dividends,
                ) else {
                    return Self::Ready(data, String::new(), period);
                };
                let report = Arc::make_mut(&mut data);
                report.current_year_taxable_realized_pnl = pnl;
                report.current_year_taxable_dividends = dividends;
                report.next_year_taxable_realized_pnl = None;
                report.next_year_taxable_dividends = None;
            }
            _ => return Self::Ready(data, String::new(), period),
        }
        Self::Ready(data, today.to_owned(), period)
    }
}

struct Request {
    generation: Generation,
    day: String,
    period: String,
}

#[derive(Clone, Copy)]
pub(crate) struct PerformanceStore {
    response: RwSignal<Option<(Generation, State)>>,
    pending: StoredValue<Option<Arc<Request>>>,
    invalidated: Trigger,
}

impl PerformanceStore {
    fn new(holdings: Holdings) -> Self {
        let store = Self {
            response: RwSignal::new(None),
            pending: StoredValue::new(None),
            invalidated: Trigger::new(),
        };
        Effect::watch(
            move || holdings.balances_changed.track(),
            move |(), _, _| store.invalidate(),
            false,
        );
        store
    }

    pub(crate) fn invalidate(self) {
        self.pending.set_value(None);
        self.response.set(None);
        self.invalidated.notify();
    }

    fn begin(self, generation: Generation, day: String, period: String) -> Option<Arc<Request>> {
        if self.pending.with_value(|slot| {
            slot.as_ref().is_some_and(|req| {
                req.generation == generation && req.day == day && req.period == period
            })
        }) {
            return None;
        }
        let request = Arc::new(Request {
            generation,
            day,
            period,
        });
        self.pending.set_value(Some(request.clone()));
        if self
            .response
            .with_untracked(|slot| matches!(slot, Some((_, State::Failed(..)))))
        {
            self.response.set(None);
        }
        Some(request)
    }

    fn finish(
        self,
        request: &Arc<Request>,
        session: SessionStore,
        today: &str,
        result: Result<SecurityPerformanceResponse, ApiError>,
    ) {
        if !self.pending.with_value(|slot| {
            slot.as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, request))
        }) {
            return;
        }
        self.pending.set_value(None);
        if !session.is_current(request.generation) || request.day != today {
            return;
        }
        let state = match result {
            Ok(report) => State::Ready(
                Arc::new(report),
                request.day.clone(),
                request.period.clone(),
            ),
            Err(error) if error.is_unauthorized() => {
                session.mark_unauthenticated();
                return;
            }
            Err(error) => State::Failed(error.user_message(), request.period.clone()),
        };
        self.settle(request.generation, state);
    }

    fn settle(self, generation: Generation, state: State) {
        let current = self
            .response
            .with_untracked(|slot| current_state(Some(generation), slot.as_ref()));
        if state == current
            || matches!((&current, &state), (State::Ready(_, _, previous),State::Failed(_, next)) if previous == next)
        {
            return;
        }
        self.response.set(Some((generation, state)));
    }
}

fn sale_date((y, m, d): clock::Date) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

fn period_params(query: &str) -> Vec<(&'static str, &str)> {
    if let Some((from, to)) = query.split_once("..") {
        return [("date_from", from), ("date_to", to)]
            .into_iter()
            .filter(|(_, value)| !value.is_empty())
            .collect();
    }
    match query.len() {
        0 => vec![],
        4 => vec![("year", query)],
        7 => vec![("year_month", query)],
        _ => vec![("date", query)],
    }
}

pub fn load(period: Memo<String>, today: RwSignal<clock::Date>) -> (Memo<State>, Trigger) {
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
    let date = Memo::new(move |_| sale_date(today.get()));
    Effect::new(move |_| {
        retry.track();
        let Some(current) = generation.get() else {
            return;
        };
        store.invalidated.track();
        let Some(request) = store.begin(current, date.get(), period.get()) else {
            return;
        };
        let client = ApiClient::read_client();
        leptos::task::spawn_local(async move {
            let result = client
                .get_json(
                    "/api/v1/security-performance",
                    &period_params(&request.period),
                )
                .await;
            store.finish(&request, session, &sale_date(clock::now().0), result);
        });
    });
    let state = Memo::new(move |_| {
        let current = generation.get();
        let cached = store
            .response
            .with(|result| current_state(current, result.as_ref()));
        date.with(|today| cached.for_date(today))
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
