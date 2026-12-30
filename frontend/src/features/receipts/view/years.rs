use crate::app;
use crate::features::receipts::{ReceiptRow, ReceiptsTab, TabState, review};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::{format, labels};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize)]
struct SavedReview {
    scope: u64,
    year: i32,
    month: Option<usize>,
    manual: bool,
}

pub(super) fn provide_selection() {
    let scope = crate::session::use_session().history_scope;
    let saved = app::list_state()
        .and_then(|value| serde_json::from_str::<SavedReview>(&value).ok())
        .filter(|saved| saved.scope == scope.get_untracked());
    provide_context(RwSignal::new(saved));
}

#[derive(Clone, Copy)]
pub(crate) struct Years {
    pub selected: Memo<i32>,
    pub current: Memo<i32>,
    first: Memo<i32>,
    choice: RwSignal<Option<SavedReview>>,
    scope: Memo<u64>,
}

impl Years {
    pub(super) fn new(
        state: Memo<TabState>,
        filtered: Memo<Vec<ReceiptRow>>,
        reviewing: Memo<bool>,
    ) -> Self {
        let choice = expect_context::<RwSignal<Option<SavedReview>>>();
        let scope = crate::session::use_session().history_scope;
        let current = crate::support::clock::use_clock().year;
        let first = Memo::new(move |_| {
            let current = current.get();
            match &*state.read() {
                TabState::Ready(data) => data
                    .rows
                    .iter()
                    .filter_map(|r| format::date_parts(r.date()).map(|d| d.0))
                    .min()
                    .unwrap_or(current)
                    .min(current),
                _ => current,
            }
        });
        let selected = Memo::new(move |_| {
            let saved = choice.get().filter(|saved| saved.scope == scope.get());
            if reviewing.get()
                && let Some(saved) = saved
            {
                return saved.year.clamp(first.get(), current.get());
            }
            let manual = saved.filter(|s| s.manual).map(|s| s.year);
            review::entry_year(&filtered.read(), manual, first.get(), current.get())
        });
        Self {
            selected,
            current,
            first,
            choice,
            scope,
        }
    }

    pub(super) fn month(self) -> Option<usize> {
        self.choice
            .get_untracked()
            .filter(|s| s.scope == self.scope.get_untracked())
            .and_then(|s| s.month)
    }

    pub(super) fn save(self, year: i32, month: Option<usize>, moved: bool) {
        let scope = self.scope.get_untracked();
        let manual = moved
            || self
                .choice
                .get_untracked()
                .is_some_and(|s| s.scope == scope && s.manual);
        let saved = SavedReview {
            scope,
            year,
            month,
            manual,
        };
        self.choice.set(Some(saved));
        if let Ok(value) = serde_json::to_string(&saved) {
            app::save_list_state(value);
        }
    }
}

#[component]
pub(super) fn ReviewYear(years: Years) -> impl IntoView {
    let year = years.selected;
    let step = move |delta, label: &'static str, arrow| {
        view! {
            <Button variant=ButtonVariant::YearStep
                aria_label=label.to_string()
                disabled=move || !(years.first.get()..=years.current.get()).contains(&(year.get()+delta))
                on_click=move |_| years.save(year.get_untracked()+delta, years.month(), true)
            >{arrow}</Button>
        }
    };
    view! {
        <div class="review-period">
            {step(-1, labels::PREVIOUS_YEAR, "‹")}
            <span role="status" aria-atomic="true">{move || labels::receipt_year_label(&year.get().to_string())}</span>
            {step(1, labels::NEXT_YEAR, "›")}
        </div>
    }
}

#[component]
pub(super) fn ReviewLink(tab: ReceiptsTab, years: Years, reviewing: Memo<bool>) -> impl IntoView {
    let path = expect_context::<app::CurrentPath>();
    let navigate = move |_| {
        if reviewing.get_untracked() {
            if app::back_origin().is_some_and(|(url, _)| app::pathname_of(&url) == "/receipts")
                && web_sys::window()
                    .and_then(|w| w.history().ok())
                    .is_some_and(|h| h.back().is_ok())
            {
                return;
            }
            path.replace(tab.href(false));
        } else {
            let url = tab.href(true);
            app::push_url(&url, Some(app::current_location()));
            years.save(years.selected.get_untracked(), years.month(), false);
            path.url.set(url);
        }
    };
    view! {
        <Button variant=ButtonVariant::ReviewLink on_click=navigate>
            {move || if reviewing.get() {
                labels::BACK_TO_RECEIPTS.to_owned()
            } else {
                labels::review_year(years.selected.get())
            }}
            <Show when=move || !reviewing.get()><span aria-hidden="true">" ›"</span></Show>
        </Button>
    }
}
