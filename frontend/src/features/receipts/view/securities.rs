use super::review::ReviewData;
use super::{cards, dividends, review, years};
use crate::features::receipts::ReceiptsTab;
use crate::features::receipts::kind::TableRow;
use crate::features::receipts::review as model;
use crate::ui::amount::FittedAmount;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::detail_dialog::DetailListDialog;
use crate::ui::{labels, list_row};
use leptos::prelude::*;
use shared::normalize;

fn rows(data: ReviewData, selected: RwSignal<Option<usize>>) -> (usize, AnyView) {
    let row = |index, code: &str, name: &str, cells: AnyView| {
        let name = list_row::security_name(
            Some(code.to_owned()),
            normalize::normalize_display_name(name),
        );
        view! {
            <li class="list-row-item">
                <Button variant=ButtonVariant::RowButton class="security-columns"
                    testid="annual-security" attr:aria-haspopup="dialog" on_click=move |_| selected.set(Some(index))>
                    <span class="dividend-name">{name}</span>
                    {cells}
                </Button>
            </li>
        }
    };
    match data {
        ReviewData::Sales(report) => {
            let report = report.read_untracked();
            let rows = report.securities.iter().enumerate().map(|(i,security)| {
                let stock = &security.sales[0].total;
                let cells = view! {
                    <span>{labels::count(security.sales.len())}</span>
                    <span class="font-bold">{review::money(security.profit,None,shared::format::format_row_amount)}</span>
                };
                row(i,stock.security_code.as_str(),&stock.security_name,cells.into_any())
            }).collect_view();
            (report.securities.len(), rows.into_any())
        }
        ReviewData::Dividends(report) => {
            let report = report.read_untracked();
            let total = report.totals().current;
            let rows = report.securities.iter().enumerate().map(|(i,security)| {
                let payment = &security.payments[0];
                let a = security.amounts;
                let cells = view! {
                    { [a.previous,a.current].map(|v| v.map_or_else(
                        ||view! {<span class="review-note">{labels::MISSING}</span>}.into_any(),
                        |v|view! {<FittedAmount text=shared::format::format_row_amount(v) />}.into_any(),
                    ))}
                    <span class="font-bold">{years::rate(model::growth(a.current,a.previous),true)}</span>
                    {years::rate(model::percentage(a.current,total),false)}
                };
                row(i,&payment.security_code,&payment.security_name,cells.into_any())
            }).collect_view();
            (report.securities.len(), rows.into_any())
        }
    }
}

fn detail(data: ReviewData, year: i32, selected: RwSignal<Option<usize>>) -> Option<AnyView> {
    let index = selected.get()?;
    let close = move || selected.set(None);
    Some(match data {
        ReviewData::Sales(report) => {
            let item = RwSignal::new(None::<usize>);
            (move || {
                let report = report.read();
                let security = report.securities.get(index)?;
                Some(if let Some(i) = item.get() {
                    let sale = security.sales.get(i)?;
                    let tab = ReceiptsTab::DomesticStock;
                    let card = cards::card_row_data(tab, &TableRow::sale(sale.clone()));
                    cards::receipt_detail(tab, card, move || item.set(None)).into_any()
                } else {
                    let title =
                        normalize::normalize_display_name(&security.sales[0].total.security_name);
                    let sales = review::sale_list(&security.sales, item);
                    view! {
                        <DetailListDialog title on_close=close>
                            {sales}
                        </DetailListDialog>
                    }
                    .into_any()
                })
            })
            .into_any()
        }
        ReviewData::Dividends(report) => {
            let report = report.read();
            dividends::comparison_detail(report.securities.get(index)?, year, close).into_any()
        }
    })
}

#[component]
pub(super) fn AnnualSecurities(data: ReviewData, year: i32) -> impl IntoView {
    let selected = RwSignal::new(None);
    let (count, rows) = rows(data, selected);
    let heading = labels::annual_heading(year, count);
    let columns = match data {
        ReviewData::Sales(_) => view! {
            <span>{labels::RECEIPT_COUNT}</span>
            <span>{labels::REALIZED_BEFORE_TAX}</span>
        }
        .into_any(),
        ReviewData::Dividends(_) => view! {
            {dividends::columns(year)}
            <span>{labels::PROPORTION}</span>
        }
        .into_any(),
    };
    view! {
        <section class="receipt-list-surface review-sales year-securities" aria-label=heading>
            <div class="list-group-header security-columns">
                <span class="list-group-title">{heading.clone()}</span>
                {columns}
            </div>
            <ul class="receipt-compact-list">{rows}</ul>
            {move || detail(data,year,selected)}
        </section>
    }
}
