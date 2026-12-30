use super::years::Years;
use super::{amounts, cards, dividends};
use crate::features::receipts::ReceiptsTab;
use crate::features::receipts::dividend_review;
use crate::features::receipts::kind::ReceiptRowData;
use crate::features::receipts::review::{Month, Year};
use crate::support::period;
use crate::ui::amount::{Amount, FittedAmount};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::detail_dialog::DetailListDialog;
use crate::ui::list_row::{self, ListGroupHeader, ListRowButtonWithDate};
use crate::ui::summary::SummaryTone;
use crate::ui::total_row::OrderedTotal;
use crate::ui::{format, labels};
use leptos::prelude::*;
use rust_decimal::Decimal;

fn display_amount(amount: Decimal) -> amounts::AmountDisplay {
    amounts::amount_display(
        labels::REALIZED_PROFIT_LOSS,
        &shared::format::format_row_amount(amount),
        amount,
    )
}

pub(super) fn money(amount: Decimal) -> impl IntoView {
    let (text, tone, kind) = display_amount(amount);
    view! { <FittedAmount text tone kind /> }
}

fn outcome(count: usize, total: Decimal) -> impl IntoView {
    view! {
        <span>
            {(count > 0).then(|| view! { <span class="review-count">{labels::count(count)}</span> })}
            {if count == 0 {
                view! { <span class="font-normal text-text-muted">{labels::MISSING}</span> }.into_any()
            } else {
                money(total).into_any()
            }}
        </span>
    }
}

fn month_row(month: &Month) -> impl IntoView + use<> {
    view! {
        {outcome(month.wins, month.profit)}
        {outcome(month.sales.len() - month.wins, month.loss)}
        <span class="review-net">{money(month.profit + month.loss)}</span>
    }
}

fn sale_list(month: &Month, selected_sale: RwSignal<Option<usize>>) -> impl IntoView + use<> {
    view! {
        <ul class="receipt-compact-list">
            {month.sales.iter().enumerate().map(|(index, sale)| view! {
                <li class="list-row-item">
                    <ListRowButtonWithDate
                        date=format::format_short_date(sale.date())
                        name=list_row::security_name(
                            Some(sale.code().to_owned()),
                            shared::normalize::normalize_display_name(sale.name()),
                        )
                        primary={
                            let (text, tone, kind) = display_amount(sale.realized_profit_and_loss);
                            view! { <Amount text tone kind /> }
                        }
                        testid="review-sale"
                        on_click=move |_| selected_sale.set(Some(index))
                    />
                </li>
            }).collect_view()}
        </ul>
    }
}

#[derive(Clone, Copy)]
pub(super) enum ReviewData {
    Sales(Memo<Year<Month>>),
    Dividends(Memo<Year<dividend_review::Month>>),
}

impl ReviewData {
    fn rows(self, years: Years, pc: bool) -> (Option<usize>, AnyView, [Option<AnyView>; 12]) {
        let year = years.selected.get();
        let preferred = years.month();
        match self {
            Self::Sales(report) => {
                let report = report.read();
                let header = view! {
                    <span class="text-left">{labels::TRADE_MONTH}</span>
                    <span>{labels::WINS}</span>
                    <span>{labels::LOSSES}</span>
                    <span>{if pc {labels::REALIZED_BEFORE_TAX} else {labels::REALIZED_PROFIT_LOSS}}</span>
                };
                (
                    report.selected(preferred),
                    header.into_any(),
                    report
                        .months
                        .each_ref()
                        .map(|m| m.as_ref().map(|m| month_row(m).into_any())),
                )
            }
            Self::Dividends(report) => {
                let report = report.read();
                let header = view! {
                    <span class="text-left">{labels::PAYMENT_MONTH}</span>
                    {dividends::columns(year)}
                };
                (
                    report.selected(preferred),
                    header.into_any(),
                    report.months.each_ref().map(|m| {
                        m.as_ref()
                            .map(|m| dividends::values(m.amounts, years).into_any())
                    }),
                )
            }
        }
    }

    pub fn count(self) -> usize {
        match self {
            Self::Sales(report) => report.read().count,
            Self::Dividends(report) => report.read().count,
        }
    }

    fn total(self, year: i32) -> impl IntoView {
        let delta = |label: String, amount: Decimal| {
            let (text, tone, _) = display_amount(amount);
            (label, text, tone)
        };
        let items = match self {
            Self::Sales(report) => {
                let totals = report.read().totals();
                [
                    delta(
                        labels::outcome_count(labels::WINS, totals.wins),
                        totals.profit,
                    ),
                    delta(
                        labels::outcome_count(labels::LOSSES, totals.losses),
                        totals.loss,
                    ),
                    delta(
                        labels::REALIZED_BEFORE_TAX.into(),
                        totals.profit + totals.loss,
                    ),
                ]
            }
            Self::Dividends(report) => {
                let totals = report.read().totals();
                let amount = |year: i32, value: Option<Decimal>| {
                    (
                        labels::receipt_year_label(&year.to_string()),
                        value.map_or_else(
                            || labels::MISSING.into(),
                            shared::format::format_row_amount,
                        ),
                        SummaryTone::Neutral,
                    )
                };
                [
                    amount(year - 1, totals.previous),
                    amount(year, totals.current),
                    match totals.change {
                        dividend_review::Change::Amount(change) => {
                            delta(labels::YEAR_OVER_YEAR.into(), change)
                        }
                        _ => (
                            labels::YEAR_OVER_YEAR.into(),
                            labels::MISSING.into(),
                            SummaryTone::Neutral,
                        ),
                    },
                ]
            }
        };
        view! { <div class="receipt-list-surface review-total"><OrderedTotal items /></div> }
    }

    fn list(
        self,
        years: Years,
        index: usize,
        pc: bool,
        selected_item: RwSignal<Option<usize>>,
    ) -> Option<(String, AnyView)> {
        Some(match self {
            Self::Sales(months) => {
                let months = months.read();
                let month = months.months.get(index)?.as_ref()?;
                let heading =
                    labels::sales_heading(&period::group_label(&month.key), month.sales.len());
                let list = sale_list(month, selected_item);
                let body = view! {
                    {pc.then(|| view! { <ListGroupHeader label=heading.clone() summary=None /> })}
                    {list}
                };
                (heading, body.into_any())
            }
            Self::Dividends(report) => dividends::security_list(
                report.read().months.get(index)?.as_ref()?,
                years,
                pc,
                selected_item,
            ),
        })
    }

    fn detail(self, index: usize, selected_item: RwSignal<Option<usize>>) -> Option<AnyView> {
        let item = selected_item.get()?;
        let close = move || selected_item.set(None);
        Some(match self {
            Self::Sales(months) => {
                let months = months.read();
                let sale = months.months.get(index)?.as_ref()?.sales.get(item)?;
                let tab = ReceiptsTab::DomesticStock;
                let card = cards::card_for(tab, sale);
                cards::receipt_detail(tab, Signal::stored(card), ViewFnOnce::default(), close)
                    .into_any()
            }
            Self::Dividends(report) => {
                let report = report.read();
                let security = report.months.get(index)?.as_ref()?.securities.get(item)?;
                dividends::payment_detail(&security.payments, close).into_any()
            }
        })
    }
}

#[component]
pub(super) fn TradeReview(data: ReviewData, years: Years) -> impl IntoView {
    let desktop = list_row::use_table_layout();

    move || {
        let pc = desktop.get();
        let year = years.selected.get();
        let (first, header, rows) = data.rows(years, pc);
        let selected = RwSignal::new(first.filter(|_| pc));
        let selected_item = RwSignal::new(None);
        let split = NodeRef::<leptos::html::Div>::new();
        let side = NodeRef::<leptos::html::Div>::new();
        let select = move |index: usize| {
            if pc
                && let (Some(split), Some(side)) = (split.get(), side.get())
                && split.get_bounding_client_rect().top() < side.get_bounding_client_rect().top()
            {
                split.scroll_into_view();
            }
            years.save(year, Some(index), false);
            selected.set(Some(index));
        };
        let rows = (1..=12).zip(rows).enumerate().map(|(index, (number, row))| {
                let label = labels::receipt_month_label(number);
                let Some(row) = row else {
                    return view! {
                        <li class="list-row-item review-columns review-empty">
                            <span>{label}</span><span>{labels::MISSING}</span>
                        </li>
                    }.into_any();
                };
                view! {
                    <li class="list-row-item">
                        <Button variant=ButtonVariant::RowButton class="review-columns review-month hit-area-44-y"
                            attr:aria-current=move || (selected.get() == Some(index)).then_some("true")
                            attr:aria-haspopup=(!pc).then_some("dialog")
                            on_click=move |_| select(index)
                        >
                            <span class="text-left">{label}</span>
                            {row}
                        </Button>
                    </li>
                }.into_any()
            })
            .collect_view();
        let list = move || {
            let index = selected.get()?;
            if !pc && selected_item.get().is_some() {
                return None;
            }
            let (heading, list) = data.list(years, index, pc, selected_item)?;
            Some(if pc {
                view! {
                    <section class="receipt-list-surface review-sales" aria-label=heading>
                        {list}
                    </section>
                }
                .into_any()
            } else {
                view! {
                    <DetailListDialog title=heading on_close=move || selected.set(None)>
                        {list}
                    </DetailListDialog>
                }
                .into_any()
            })
        };
        let detail = move || data.detail(selected.get()?, selected_item);
        view! {
            {data.total(year)}
            <div class="stock-split trade-review" class:dividend-review=matches!(data,ReviewData::Dividends(..)) node_ref=split>
                <div class="stock-side receipt-list-surface" node_ref=side>
                    <div class="stock-side-list">
                        <div class="review-columns review-head">{header}</div>
                        <ul>{rows}</ul>
                    </div>
                </div>
                {list}
                {detail}
            </div>
        }
    }
}
