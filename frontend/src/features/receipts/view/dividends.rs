use super::years::Years;
use super::{amounts, review};
use crate::features::receipts::dividend_review::{
    Change, Comparison, Month, PaymentTotal, Security,
};
use crate::ui::amount::FittedAmount;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::detail_dialog::DetailDialogShell;
use crate::ui::{badge, format, labels, list_row};
use leptos::prelude::*;
use rust_decimal::Decimal;
use shared::normalize;
use std::collections::BTreeSet;

pub(super) fn columns(year: i32) -> impl IntoView {
    view! {
        <span>{labels::receipt_year_label(&(year-1).to_string())}</span>
        <span>{labels::receipt_year_label(&year.to_string())}</span>
        <span>{labels::YEAR_OVER_YEAR}</span>
    }
}

pub(super) fn values(amounts: Comparison, years: Years, copy: bool) -> impl IntoView {
    comparison(amounts, years, copy, amounts::format_subtotal)
}

fn comparison(
    amounts: Comparison,
    years: Years,
    copy: bool,
    format: fn(Decimal) -> String,
) -> impl IntoView {
    let note = |text| view! { <span class="review-note">{text}</span> }.into_any();
    let year = years.selected.get();
    let amount = |value: Option<Decimal>, year: i32| {
        value.map_or_else(
            || note(labels::MISSING.to_owned()),
            |v| view! { <FittedAmount copy=copy.then(|| (labels::receipt_year_label(&year.to_string()), v)) text=format(v) /> }.into_any(),
        )
    };
    let change = match amounts.change {
        Change::Amount(value) => {
            review::money(value, copy.then_some(labels::YEAR_OVER_YEAR), format).into_any()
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
                            {comparison(amounts, years, false, shared::format::format_row_amount)}
                        </Button>
                    </li>
                }
            }).collect_view()}
        </ul>
    };
    (heading, list.into_any())
}

pub(super) fn comparison_price_text(price: Option<Decimal>, prices: &[Decimal]) -> String {
    let Some(price) = price else {
        return labels::MISSING.to_owned();
    };
    let rounded = |value| shared::format::format_currency_with_options(value, "¥", 0, 2);
    let text = rounded(price);
    if prices
        .iter()
        .any(|&other| other != price && rounded(other) == text)
    {
        shared::format::format_currency_with_options(price, "¥", 0, price.scale())
    } else {
        text
    }
}

fn comparison_cells(
    total: Option<PaymentTotal<'_>>,
    prices: &[Decimal],
    year: i32,
    unit: &str,
) -> [AnyView; 6] {
    let Some(total) = total else {
        return std::array::from_fn(|_| labels::MISSING.into_any());
    };
    let year = labels::receipt_year_label(&year.to_string());
    let copy = |label: &str, value| (format!("{year} {label}"), value);
    let money = |label, value| {
        let (text, tone, kind) =
            amounts::amount_display(label, &shared::format::format_row_amount(value), value);
        let yen = if amounts::is_tax_label(label) {
            -value
        } else {
            value
        };
        view! { <FittedAmount text tone kind copy=Some(copy(label, yen)) /> }.into_any()
    };
    [
        total
            .dates
            .into_iter()
            .map(|date| {
                view! {
                    <span class="block">{format::format_iso_date(date)}</span>
                }
            })
            .collect_view()
            .into_any(),
        view! { <FittedAmount text=shared::format::format_number(total.shares, 2) /> }.into_any(),
        total
            .prices
            .into_iter()
            .map(|price| {
                let text = comparison_price_text(price, prices);
                view! { <FittedAmount text copy=price.map(|value| copy(unit, value)) /> }
            })
            .collect_view()
            .into_any(),
        money(labels::BEFORE_TAX, total.gross),
        money(labels::TAX, total.tax),
        money(labels::AFTER_TAX, total.net),
    ]
}

pub(super) fn comparison_detail<F: Fn() + Clone + Send + 'static>(
    security: &Security,
    year: i32,
    close: F,
) -> impl IntoView + use<F> {
    let latest = &security.payments[0];
    let accounts = security
        .payments
        .iter()
        .map(|payment| badge::account_display_name(payment.account.as_str()))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect();
    let unit = labels::dividend_unit(&latest.product);
    let labels = [
        labels::PAYMENT_DATE,
        labels::QUANTITY,
        unit,
        labels::BEFORE_TAX,
        labels::TAX,
        labels::AFTER_TAX,
    ];
    let totals = security.totals(year);
    let prices: Vec<_> = totals
        .iter()
        .flatten()
        .flat_map(|total| total.prices.iter().flatten().copied())
        .collect();
    let [previous, current] = totals;
    let previous = comparison_cells(previous, &prices, year - 1, unit);
    let current = comparison_cells(current, &prices, year, unit);
    let rows = labels
        .into_iter()
        .zip(previous)
        .zip(current)
        .map(|((label, a), b)| {
            view! {
                <tr>
                    <th scope="row" class="detail-dialog-label">{label}</th>
                    <td>{a}</td>
                    <td>{b}</td>
                </tr>
            }
        })
        .collect_view();
    view! {
        <DetailDialogShell
            name=normalize::normalize_display_name(&latest.security_name)
            code=normalize::normalize_security_code(&latest.security_code)
            product=latest.product.clone()
            accounts
            on_close=close
            testid="receipt-detail-dialog"
        >
            <table class="dividend-comparison">
                <thead>
                    <tr>
                        <td></td>
                        <th scope="col">{labels::receipt_year_label(&(year-1).to_string())}</th>
                        <th scope="col">{labels::receipt_year_label(&year.to_string())}</th>
                    </tr>
                </thead>
                <tbody>{rows}</tbody>
            </table>
        </DetailDialogShell>
    }
}
