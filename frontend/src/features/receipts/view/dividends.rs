use super::{cards, review};
use crate::api::dto::Dividend;
use crate::app;
use crate::features::receipts::dividend_review::{Change, Comparison, Month, Review};
use crate::features::receipts::{ReceiptsTab, TabState};
use crate::ui::amount::Amount;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::receipts::PeriodNativeSelect;
use crate::ui::{badge, format, labels, list_row};
use leptos::prelude::*;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared::normalize;

#[derive(Clone, Copy, Serialize, Deserialize)]
struct SavedReview {
    scope: u64,
    year: i32,
    month: Option<u32>,
}

#[derive(Clone, Copy)]
pub(crate) struct Years {
    pub selected: Memo<i32>,
    choice: RwSignal<Option<SavedReview>>,
    current: Memo<i32>,
    first: Memo<Option<i32>>,
    scope: Memo<u64>,
}

impl Years {
    pub(super) fn new(state: Memo<TabState>, current: Memo<i32>) -> Self {
        let scope = crate::session::use_session().history_scope;
        let saved = app::list_state()
            .and_then(|value| serde_json::from_str::<SavedReview>(&value).ok())
            .filter(|saved| saved.scope == scope.get_untracked());
        let choice = RwSignal::new(saved);
        let first = Memo::new(move |_| match &*state.read() {
            TabState::Ready(data) => data
                .rows
                .iter()
                .filter_map(|r| format::date_parts(r.date()).map(|d| d.0))
                .min(),
            _ => None,
        });
        Effect::new(move |_| {
            let scope = scope.get();
            let state = state.read();
            let Some(saved) = choice.get_untracked() else {
                return;
            };
            let missing = match &*state {
                TabState::Ready(data) => !data
                    .rows
                    .iter()
                    .any(|row| format::date_parts(row.date()).is_some_and(|d| d.0 == saved.year)),
                _ => false,
            };
            if saved.scope != scope || missing {
                choice.set(None);
            }
        });
        Self {
            selected: Memo::new(move |_| {
                choice
                    .get()
                    .map_or_else(|| current.get(), |saved| saved.year)
            }),
            choice,
            current,
            first,
            scope,
        }
    }

    pub(super) fn save(self, year: i32, month: Option<u32>) {
        let saved = SavedReview {
            scope: self.scope.get_untracked(),
            year,
            month,
        };
        self.choice.set(Some(saved));
        if let Ok(value) = serde_json::to_string(&saved) {
            app::save_list_state(value);
        }
    }
}

#[component]
pub(super) fn ReviewYear(years: Years) -> impl IntoView {
    let value = Memo::new(move |_| years.selected.get().to_string());
    view! {
        <label class="review-year-picker">
            {labels::COMPARISON_YEAR}
            <span class="w-25">
                <PeriodNativeSelect aria_label=labels::COMPARISON_YEAR value
                    on_change=move |value| if let Ok(year) = value.parse() {
                        years.save(year, None);
                    }
                >
                    {move || {
                        let current = years.current.get();
                        let first = years.first.get().unwrap_or(current).min(current);
                        (first..=current).rev().map(|year| view! {
                            <option value=year.to_string() selected=move || year == years.selected.get()>
                                {labels::receipt_year_label(&year.to_string())}
                            </option>
                        }).collect_view()
                    }}
                </PeriodNativeSelect>
            </span>
        </label>
    }
}

fn columns(year: i32) -> impl IntoView {
    view! {
        <span>{labels::receipt_year_label(&(year-1).to_string())}</span>
        <span>{labels::receipt_year_label(&year.to_string())}</span>
        <span>{labels::YEAR_OVER_YEAR}</span>
    }
}

fn values(amounts: Comparison, years: Years) -> impl IntoView {
    let note = |text| view! { <span class="review-note">{text}</span> }.into_any();
    let amount = |value: Option<Decimal>| {
        value.map_or_else(
            || note(labels::MISSING.to_owned()),
            |v| view! { <Amount text=shared::format::format_row_amount(v) /> }.into_any(),
        )
    };
    let change = match amounts.change {
        Change::Amount(value) => review::money(value).into_any(),
        Change::Missing => note(labels::MISSING.to_owned()),
        Change::Shifted((year, month)) => note(labels::shifted_payment(
            year,
            month,
            years.selected.get(),
            years.current.get(),
        )),
    };
    view! {
        {amount(amounts.previous)}
        {amount(amounts.current)}
        <span class="font-bold">{change}</span>
    }
}

pub(super) fn month_rows(report: &Review, years: Years) -> (usize, AnyView, Vec<AnyView>) {
    let year = years.selected.get();
    let month = years.choice.get_untracked().and_then(|saved| saved.month);
    let first = report
        .months
        .iter()
        .position(|m| Some(m.number) == month)
        .or_else(|| {
            report
                .months
                .iter()
                .position(|m| matches!(m.amounts.change, Change::Amount(_)))
        })
        .or_else(|| {
            report
                .months
                .iter()
                .position(|m| m.amounts.current.is_some())
        })
        .unwrap_or_default();
    let header = view! {
        <span class="text-left">{labels::PAYMENT_MONTH}</span>
        {columns(year)}
    };
    let rows = report
        .months
        .iter()
        .map(|month| {
            view! {
                <span class="text-left">{labels::receipt_month_label(month.number)}</span>
                {values(month.amounts, years)}
            }
            .into_any()
        })
        .collect();
    (first, header.into_any(), rows)
}

pub(super) fn security_list(
    month: &Month,
    years: Years,
    pc: bool,
    selected: RwSignal<Option<usize>>,
) -> (String, AnyView) {
    let heading = labels::dividend_heading(month.number, month.securities.len());
    let year = years.selected.get();
    let header = if pc {
        view! {
            <div class="list-group-header dividend-columns">
                <span class="list-group-title">{heading.clone()}</span>
                {columns(year)}
            </div>
        }
        .into_any()
    } else {
        view! {
            <div class="dividend-columns dividend-totals">
                {columns(year)}
                {values(month.amounts, years)}
            </div>
        }
        .into_any()
    };
    let list = view! {
        {header}
        <ul class="receipt-compact-list">
            {month.securities.iter().enumerate().map(|(index, security)| {
                let amounts = security.amounts;
                let payment = &security.payments[0];
                let code = if payment.security_code.is_empty() && payment.product == labels::MUTUAL_FUND {
                    labels::FUND_SHORT.to_owned()
                } else {
                    payment.security_code.clone()
                };
                let name = normalize::normalize_display_name(&payment.security_name);
                view! {
                    <li class="list-row-item">
                        <Button variant=ButtonVariant::RowButton class="dividend-columns dividend-security"
                            testid="review-security" on_click=move |_| selected.set(Some(index))
                        >
                            <span class="dividend-name">{list_row::security_name(Some(code), name)}</span>
                            {values(amounts, years)}
                        </Button>
                    </li>
                }
            }).collect_view()}
        </ul>
    };
    (heading, list.into_any())
}

pub(super) fn payment_detail<F: Fn() + Clone + Send + 'static>(
    payments: &[Dividend],
    close: F,
) -> impl IntoView + use<F> {
    let selected = RwSignal::new(0usize);
    let picker = (payments.len() > 1).then(|| view! {
        <ul class="review-payments">
            {payments.iter().enumerate().map(|(i, payment)| {
                let date = format::format_iso_date(&payment.settlement_date);
                let account = badge::account_display_name(payment.account.as_str()).to_string();
                let net = shared::format::format_row_amount(payment.net_amount_received);
                let button = NodeRef::<leptos::html::Button>::new();
                view! {
                    <li>
                        <Button variant=ButtonVariant::RowButton class="review-payment"
                            node_ref=button
                            aria_pressed=Signal::derive(move || (selected.get() == i).to_string())
                            on_click=move |_| {
                                selected.set(i);
                                if let Some(button) = button.get_untracked() {
                                    crate::ui::focus::focus_without_scroll(&button);
                                }
                            }>
                            <span>{date}</span>
                            <span>{account}</span>
                            <Amount text=net />
                        </Button>
                    </li>
                }
            }).collect_view()}
        </ul>
    });
    let tab = ReceiptsTab::Dividend;
    let payments = StoredValue::new(payments.to_vec());
    let card = Memo::new(move |_| {
        payments.with_value(|payments| cards::card_for(tab, &payments[selected.get()]))
    });
    cards::receipt_detail(tab, card.into(), (move || picker).into(), close)
}
