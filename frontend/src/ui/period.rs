use crate::support::list_search::SearchOption;
use crate::support::period::{DateSegment, Period};
use crate::ui::button::ButtonSize;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::labels;
use crate::ui::receipts::{PeriodDateField, PeriodNativeSelect};
use crate::ui::search_controls::ConditionPanel;
use crate::ui::segmented::Segmented;
use leptos::prelude::*;

#[derive(Clone, Copy)]
pub(crate) struct PeriodFilter {
    pub years: Memo<Vec<SearchOption>>,
    pub applied: Memo<String>,
    pub changing: Memo<bool>,
    pub show_spinner: ReadSignal<bool>,
}

impl PeriodFilter {
    pub fn new(
        years: Memo<Vec<SearchOption>>,
        applied: Memo<String>,
        requested: Memo<String>,
    ) -> Self {
        let changing = Memo::new(move |_| *applied.read() != *requested.read());
        let (show_spinner, set_spinner) = signal(false);
        Effect::new(move |_| {
            set_spinner.set(false);
            changing
                .get()
                .then(|| gloo_timers::callback::Timeout::new(100, move || set_spinner.set(true)))
        });
        Self {
            years,
            applied,
            changing,
            show_spinner,
        }
    }
}

#[component]
pub(crate) fn PeriodPopover(
    period: Period,
    years: Memo<Vec<SearchOption>>,
    on_apply: impl Fn(Period) + 'static + Send + Sync,
    on_close: impl Fn() + Copy + 'static + Send + Sync,
) -> impl IntoView {
    let draft = RwSignal::new(period);
    view! {
        <ConditionPanel title=labels::pick_title(labels::PERIOD) on_close=on_close>
            <PeriodDraftContent draft=draft years=years has_years=move || !years.read().is_empty() />
            <div class="condition-panel-actions">
                <Button variant=ButtonVariant::Primary(ButtonSize::Md) on_click=move |_| {
                    let mut period = draft.get_untracked();
                    period.normalize_for_apply(&years.read_untracked());
                    on_apply(period);
                    on_close();
                }>
                    {labels::RECEIPT_APPLY_PERIOD}
                </Button>
            </div>
        </ConditionPanel>
    }
}

#[component]
pub(crate) fn PeriodDraftContent(
    draft: RwSignal<Period>,
    years: Memo<Vec<SearchOption>>,
    has_years: impl Fn() -> bool + Copy + 'static + Send + Sync,
) -> impl IntoView {
    if draft.with_untracked(|p| p.follows_current_year) {
        let year = crate::support::clock::use_clock().year;
        Effect::new(move |_| {
            let current = year.get();
            if draft.with_untracked(|p| p.follows_current_year) {
                draft.set(Period::current_year(current));
            }
        });
    }
    let segment = Memo::new(move |_| draft.with(|s| (!s.date_all).then_some(s.date_segment)));
    view! {
        <PeriodSegmentButtons draft=draft has_years=has_years />
        <div class="period-inputs">
            {move || match segment.get() {
                None => ().into_any(),
                Some(DateSegment::Year) => view! { <YearPicker search=draft years=years /> }.into_any(),
                Some(DateSegment::Month) => view! {
                    <YearPicker search=draft years=years />
                    <MonthPicker search=draft years=years />
                }.into_any(),
                Some(DateSegment::Date) => view! { <DatePicker search=draft /> }.into_any(),
                Some(DateSegment::Range) => view! { <RangePicker search=draft /> }.into_any(),
            }}
        </div>
    }
}

#[component]
fn PeriodSegmentButtons(
    draft: RwSignal<Period>,
    has_years: impl Fn() -> bool + Copy + 'static + Send + Sync,
) -> impl IntoView {
    const OPTIONS: [(&str, &str); 5] = [
        (labels::ALL, labels::ALL),
        (labels::PERIOD_YEAR, labels::PERIOD_YEAR),
        (labels::PERIOD_YEAR_MONTH, labels::PERIOD_YEAR_MONTH),
        (labels::PERIOD_DAY, labels::PERIOD_DAY),
        (labels::PERIOD_RANGE, labels::PERIOD_RANGE),
    ];
    let value = Signal::derive(move || {
        if draft.with(|s| s.date_all) {
            labels::ALL.to_string()
        } else {
            draft.with(|s| s.date_segment.value().to_string())
        }
    });
    view! {
        <Segmented
            options=&OPTIONS
            value=value
            aria_label=labels::PERIOD_KIND_LABEL
            class="condition-segment"
            on_change=move |option: String| {
                draft.update(|s| {
                    if option == labels::ALL {
                        *s = Period::new(has_years());
                    } else if option == labels::PERIOD_YEAR {
                        s.change_date_segment(DateSegment::Year);
                    } else if option == labels::PERIOD_YEAR_MONTH {
                        s.change_date_segment(DateSegment::Month);
                    } else if option == labels::PERIOD_DAY {
                        s.change_date_segment(DateSegment::Date);
                    } else {
                        s.change_date_segment(DateSegment::Range);
                    }
                });
            }
        />
    }
}

#[component]
fn YearPicker(search: RwSignal<Period>, years: Memo<Vec<SearchOption>>) -> impl IntoView {
    let selected_year = Memo::new(move |_| search.with(|s| s.date_inputs.year_value.clone()));
    move || {
        let years = years.get();
        if years.is_empty() {
            return view! { <span class="text-label text-text-muted">{labels::RECEIPT_NO_YEARS}</span> }.into_any();
        }
        view! {
            <PeriodNativeSelect
                aria_label=labels::PERIOD_YEAR
                value=selected_year
                on_change=move |value| search.update(|s| s.select_year(value))
            >
                <option value="">{labels::RECEIPT_YEAR_SELECT}</option>
                {years.into_iter().map(|y| view! {
                    <option value=y.value>{y.label}</option>
                }).collect_view()}
            </PeriodNativeSelect>
        }
        .into_any()
    }
}

#[component]
fn MonthPicker(search: RwSignal<Period>, years: Memo<Vec<SearchOption>>) -> impl IntoView {
    let selected_month = Memo::new(move |_| search.with(|s| s.date_inputs.month_value.clone()));
    view! {
        <PeriodNativeSelect
            aria_label=labels::MONTH
            value=selected_month
            on_change=move |month| search.update(|s| s.select_month(month, &years.read_untracked()))
        >
            <option value="">{labels::RECEIPT_MONTH_SELECT}</option>
            {(1..=12).map(|m| {
                let m_str = format!("{m:02}");
                let m_label = labels::receipt_month_label(m);
                view! { <option value={m_str.clone()}>{m_label}</option> }
            }).collect_view()}
        </PeriodNativeSelect>
    }
}

#[component]
fn DatePicker(search: RwSignal<Period>) -> impl IntoView {
    let selected_date = Memo::new(move |_| search.with(|s| s.date_inputs.date_value.clone()));

    view! {
        <PeriodDateField
            label=labels::DATE
            value=selected_date
            on_input=move |value: String| {
                search.update(|s| {
                    s.date_inputs.date_value.clone_from(&value);
                    s.set_date_query(value);
                });
            }
        />
    }
}

#[component]
fn RangePicker(search: RwSignal<Period>) -> impl IntoView {
    let range_start = Memo::new(move |_| search.with(|s| s.date_inputs.range_start.clone()));
    let range_end = Memo::new(move |_| search.with(|s| s.date_inputs.range_end.clone()));

    view! {
        <PeriodDateField
            label=labels::START_DATE
            value=range_start
            on_input=move |value: String| {
                search.update(|s| {
                    s.date_inputs.range_start = value;
                    s.update_range_query();
                });
            }
        />
        <span aria-hidden="true" class="text-text-muted">{labels::RANGE_SEPARATOR}</span>
        <PeriodDateField
            label=labels::END_DATE
            value=range_end
            on_input=move |value: String| {
                search.update(|s| {
                    s.date_inputs.range_end = value;
                    s.update_range_query();
                });
            }
        />
    }
}
