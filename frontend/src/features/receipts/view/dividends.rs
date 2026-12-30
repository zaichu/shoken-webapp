use super::years::Years;
use super::{cards, review};
use crate::api::dto::Dividend;
use crate::features::receipts::ReceiptsTab;
use crate::features::receipts::dividend_review::{Change, Comparison, Month};
use crate::ui::amount::{Amount, FittedAmount};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::{badge, format, labels, list_row};
use leptos::prelude::*;
use rust_decimal::Decimal;
use shared::normalize;

pub(super) fn columns(year: i32) -> impl IntoView {
    view! {
        <span>{labels::receipt_year_label(&(year-1).to_string())}</span>
        <span>{labels::receipt_year_label(&year.to_string())}</span>
        <span>{labels::YEAR_OVER_YEAR}</span>
    }
}

pub(super) fn values(amounts: Comparison, years: Years, copy: bool) -> impl IntoView {
    let note = |text| view! { <span class="review-note">{text}</span> }.into_any();
    let year = years.selected.get();
    let amount = |value: Option<Decimal>, year: i32| {
        value.map_or_else(
            || note(labels::MISSING.to_owned()),
            |v| view! { <FittedAmount copy=copy.then(|| (labels::receipt_year_label(&year.to_string()), v)) text=shared::format::format_row_amount(v) /> }.into_any(),
        )
    };
    let change = match amounts.change {
        Change::Amount(value) => {
            review::money(value, copy.then_some(labels::YEAR_OVER_YEAR)).into_any()
        }
        Change::Missing => note(labels::MISSING.to_owned()),
        Change::Shifted((year, month)) => note(labels::shifted_payment(
            year,
            month,
            years.selected.get(),
            years.current.get(),
        )),
    };
    view! {
        {amount(amounts.previous, year - 1)}
        {amount(amounts.current, year)}
        <span class="font-bold">{change}</span>
    }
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
                {values(month.amounts, years, true)}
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
                            {values(amounts, years, false)}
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
