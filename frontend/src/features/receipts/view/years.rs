use super::amounts;
use crate::app;
use crate::features::receipts::{ReceiptRow, ReceiptsTab, TabState, review};
use crate::ui::amount::{AmountKind, FittedAmount};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::labels;
use crate::ui::year_chart::YearChart;
use leptos::prelude::*;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) struct SavedReview {
    scope: u64,
    year: i32,
    month: Option<usize>,
    manual: bool,
}

pub(super) fn provide_selection(saved: Option<SavedReview>) -> RwSignal<Option<SavedReview>> {
    let scope = crate::session::use_session().history_scope;
    let choice = RwSignal::new(saved.filter(|saved| saved.scope == scope.get_untracked()));
    provide_context(choice);
    choice
}

#[derive(Clone, Copy)]
pub(crate) struct Years {
    pub selected: Memo<i32>,
    history: Memo<review::History>,
    choice: RwSignal<Option<SavedReview>>,
    scope: Memo<u64>,
}

impl Years {
    pub(super) fn new(
        tab: ReceiptsTab,
        state: Memo<TabState>,
        filtered: Memo<Vec<ReceiptRow>>,
        reviewing: Memo<bool>,
    ) -> Self {
        let choice = expect_context::<RwSignal<Option<SavedReview>>>();
        let scope = crate::session::use_session().history_scope;
        let clock = crate::support::clock::use_clock();
        let history = Memo::new(move |_| match &*state.read() {
            TabState::Ready(data) => review::History::new(tab, &data.rows, clock.year_month.get()),
            _ => review::History::default(),
        });
        let selected = Memo::new(move |_| {
            let saved = choice.get().filter(|saved| saved.scope == scope.get());
            let history = history.read();
            let last = history.current;
            let first = history.first();
            if reviewing.get() {
                return saved.map_or_else(
                    || history.years.keys().next_back().copied().unwrap_or(last),
                    |s| s.year.clamp(first, last),
                );
            }
            let manual = saved.filter(|s| s.manual).map(|s| s.year);
            review::entry_year(&filtered.read(), manual, first, last)
        });
        Self {
            selected,
            history,
            choice,
            scope,
        }
    }

    pub(super) fn month(self) -> Option<usize> {
        self.choice
            .get()
            .filter(|s| s.scope == self.scope.get())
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
    }
}

pub(super) fn rate(value: Option<Decimal>, signed: bool) -> impl IntoView {
    let Some(value) = value else {
        return view! { <span class="review-note">{labels::MISSING}</span> }.into_any();
    };
    let mut text = shared::format::format_percentage_value(value, 1);
    if signed && value > Decimal::ZERO {
        text.insert(0, '+');
    }
    let kind = if signed {
        AmountKind::Delta
    } else {
        AmountKind::Plain
    };
    view! { <FittedAmount text kind /> }.into_any()
}

fn cells(
    annual: Option<review::Annual>,
    dividend: bool,
    previous: Option<Decimal>,
    year: Option<i32>,
) -> impl IntoView {
    let period = year.map_or_else(
        || labels::DIVIDEND_CUMULATIVE.to_owned(),
        |year| labels::receipt_year_label(&year.to_string()),
    );
    let count = annual.map_or_else(|| labels::MISSING.to_owned(), |a| labels::count(a.count));
    let values = [labels::BEFORE_TAX, labels::TAX, labels::AFTER_TAX]
        .into_iter()
        .enumerate()
        .map(|(i, label)| {
            let value = annual.map(|a| a.amounts[i]);
            let amount = value.map(|v| {
                let (text, tone, kind) =
                    amounts::amount_display(label, &amounts::format_subtotal(v), v);
                let yen = if amounts::is_tax_label(label) { -v } else { v };
                view! { <FittedAmount text tone kind copy=Some((format!("{period} {label}"),yen)) /> }
            });
            view! {
                <td class:font-bold=(i==2 && value.is_some()) class:review-note=value.is_none()>
                    {amount}
                    {value.is_none().then_some(labels::MISSING)}
                </td>
            }
        })
        .collect_view();
    view! {
        <td class="max-lg:hidden" class:review-note=annual.is_none()>{count}</td>
        {values}
        {dividend.then(||view! {
            <td class="font-bold">{year.is_some().then(|| rate(review::growth(annual.map(|a|a.amounts[2]),previous),true))}</td>
        })}
    }
}

#[component]
pub(super) fn ReviewYears(years: Years, dividend: bool) -> impl IntoView {
    let select = Callback::new(move |y| years.save(y, None, true));
    let chart = move || {
        // 選択年が変わらない月替わりも検知できるよう、選択年の依存元を先に読む。
        let history = years.history.read();
        let year = years.selected.get();
        let first = history.first();
        view! {
            <YearChart year first dividend values=history.window(year)
                format=amounts::format_subtotal on_select=select />
        }
    };
    let table = move || {
        let history = years.history.read();
        let rows = (history.first()..=history.current).rev().map(|year| {
            let active = move || years.selected.get() == year;
            view! {
                <tr class:year-selected=active>
                    <th scope="row">
                        <Button variant=ButtonVariant::ReviewYear
                            attr:aria-current=move || active().then_some("true")
                            on_click=move |_| select.run(year)>
                            {labels::receipt_year_label(&year.to_string())}
                        </Button>
                    </th>
                    {cells(history.years.get(&year).copied(), dividend, history.net(year-1),Some(year))}
                </tr>
            }
        }).collect_view();
        view! {
            <table class="year-table">
                <thead><tr>
                    <th>{labels::PERIOD_YEAR}</th>
                    <th class="max-lg:hidden">{labels::RECEIPT_COUNT}</th>
                    <th>{labels::BEFORE_TAX}</th>
                    <th>{labels::TAX}</th>
                    <th>{labels::AFTER_TAX}</th>
                    {dividend.then(||view! {<th>{labels::YEAR_OVER_YEAR}</th>})}
                </tr></thead>
                <tbody>{rows}</tbody>
                <tfoot><tr>
                    <th scope="row">{labels::DIVIDEND_CUMULATIVE}</th>
                    {cells(Some(history.total),dividend,None,None)}
                </tr></tfoot>
            </table>
        }
    };
    view! { <div class="review-years">{chart}{table}</div> }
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
            years.save(
                years.selected.get_untracked(),
                untrack(|| years.month()),
                false,
            );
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
