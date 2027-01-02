use super::years::Years;
use super::{amounts, cards, dividends};
use crate::features::receipts::ReceiptsTab;
use crate::features::receipts::fills::Sale;
use crate::features::receipts::kind::{ReceiptRowData, TableRow};
use crate::features::receipts::review::{Month, Year};
use crate::features::receipts::{dividend_review, review};
use crate::support::period;
use crate::ui::amount::{Amount, FittedAmount};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::detail_dialog::DetailListDialog;
use crate::ui::empty_state::CsvEmptyState;
use crate::ui::list_row::{self, ListGroupHeader, ListRowButtonWithDate};
use crate::ui::receipts;
use crate::ui::{format, labels};
use leptos::prelude::*;
use rust_decimal::Decimal;

pub(super) fn money(
    amount: Decimal,
    label: Option<&'static str>,
    format: fn(Decimal) -> String,
) -> impl IntoView {
    let (text, tone, kind) =
        amounts::amount_display(labels::REALIZED_PROFIT_LOSS, &format(amount), amount);
    view! { <FittedAmount text tone kind copy=label.map(|label| (label.to_owned(), amount)) /> }
}

fn optional_money(amount: Option<Decimal>, label: Option<&'static str>) -> impl IntoView {
    amount.map_or_else(
        || view! { <span class="font-normal text-text-muted">{labels::MISSING}</span> }.into_any(),
        |value| money(value, label, amounts::format_subtotal).into_any(),
    )
}

fn outcome(count: usize, total: Decimal, label: Option<&'static str>) -> impl IntoView {
    view! {
        <span>
            {(count > 0).then(|| view! { <span class="review-count">{labels::count(count)}</span> })}
            {optional_money((count > 0).then_some(total), label)}
        </span>
    }
}

fn month_row(month: &Month) -> impl IntoView + use<> {
    view! {
        {outcome(month.wins, month.profit, None)}
        {outcome(month.sales.len() - month.wins, month.loss, None)}
        <span class="review-net">{money(month.profit + month.loss, None, amounts::format_subtotal)}</span>
    }
}

pub(super) fn sale_list(
    sales: &[Sale],
    selected_sale: RwSignal<Option<usize>>,
) -> impl IntoView + use<> {
    view! {
        <ul class="receipt-compact-list">
            {sales.iter().enumerate().map(|(index, sale)| view! {
                <li class="list-row-item">
                    <ListRowButtonWithDate
                        date=format::format_short_date(sale.total.date())
                        name=receipts::sale_name(
                            Some(sale.total.code().to_owned()),
                            shared::normalize::normalize_display_name(sale.total.name()),
                            sale.fills.len(),
                        )
                        primary={
                            let value = sale.total.realized_profit_and_loss;
                            let (text, tone, kind) = amounts::amount_display(
                                labels::REALIZED_PROFIT_LOSS, &shared::format::format_row_amount(value), value,
                            );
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
    Sales(Memo<Year<Month, review::Security>>),
    Dividends(Memo<Year<dividend_review::Month, dividend_review::Security>>),
}

impl ReviewData {
    fn rows(self, years: Years) -> (AnyView, [Option<AnyView>; 12]) {
        let year = years.selected.get();
        match self {
            Self::Sales(report) => {
                let report = report.read();
                let header = view! {
                    <span class="text-left">{labels::TRADE_MONTH}</span>
                    <span>{labels::WINS}</span>
                    <span>{labels::LOSSES}</span>
                    <span class="max-sm:tracking-tighter">{labels::REALIZED_BEFORE_TAX}</span>
                };
                (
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
                    header.into_any(),
                    report.months.each_ref().map(|m| {
                        m.as_ref()
                            .map(|m| dividends::values(m.amounts, years, false).into_any())
                    }),
                )
            }
        }
    }

    fn selected(self, years: Years) -> Option<usize> {
        let preferred = years.month();
        match self {
            Self::Sales(report) => report.read().selected(preferred),
            Self::Dividends(report) => report.read().selected(preferred),
        }
    }

    pub fn count(self) -> usize {
        match self {
            Self::Sales(report) => report.read().count,
            Self::Dividends(report) => report.read().count,
        }
    }

    fn annual_values(self, years: Years) -> impl IntoView {
        match self {
            Self::Sales(report) => {
                let totals = report.read().totals();
                view! {
                    {outcome(totals.wins, totals.profit.unwrap_or_default(), Some(labels::WINS))}
                    {outcome(totals.losses, totals.loss.unwrap_or_default(), Some(labels::LOSSES))}
                    <span class:review-net=(totals.wins + totals.losses > 0)>{optional_money(totals.net, Some(labels::REALIZED_PROFIT_LOSS))}</span>
                }.into_any()
            }
            Self::Dividends(report) => {
                dividends::values(report.read().totals(), years, true).into_any()
            }
        }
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
                    labels::group_count(&period::group_label(&month.key), month.sales.len());
                let list = sale_list(&month.sales, selected_item);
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

    fn detail(
        self,
        year: i32,
        index: usize,
        selected_item: RwSignal<Option<usize>>,
    ) -> Option<AnyView> {
        let item = selected_item.get()?;
        let close = move || selected_item.set(None);
        Some(match self {
            Self::Sales(months) => {
                let months = months.read();
                let sale = months.months.get(index)?.as_ref()?.sales.get(item)?;
                let tab = ReceiptsTab::DomesticStock;
                let card = cards::card_row_data(tab, &TableRow::sale(sale.clone()));
                cards::receipt_detail(tab, card, close).into_any()
            }
            Self::Dividends(report) => {
                let report = report.read();
                let security = report.months.get(index)?.as_ref()?.securities.get(item)?;
                dividends::comparison_detail(security, year, close).into_any()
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
        let (header, rows) = data.rows(years);
        if rows.iter().all(Option::is_none) && data.count() == 0 {
            return view! { <CsvEmptyState title=labels::RECEIPT_EMPTY_TITLE /> }.into_any();
        }
        let mobile = RwSignal::new(None);
        let selected = Memo::new(move |_| {
            if pc {
                data.selected(years)
            } else {
                mobile.get()
            }
        });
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
            let next = (selected.get_untracked() != Some(index)).then_some(index);
            years.save(year, next, false);
            if !pc {
                mobile.set(next);
            }
        };
        let rows = (1..=12).zip(rows).enumerate().map(|(index, (number, row))| {
                let label = labels::receipt_month_label(number);
                let Some(row) = row else {
                    return view! {
                        <li class="list-row-item review-columns review-empty">
                            <span>{label}</span>
                            {std::array::from_fn::<_, 3, _>(|_| view! { <span>{labels::MISSING}</span> })}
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
                    <DetailListDialog title=heading on_close=move || mobile.set(None)>
                        {list}
                    </DetailListDialog>
                }
                .into_any()
            })
        };
        let detail = move || data.detail(year, selected.get()?, selected_item);
        view! {
            <div class="stock-split trade-review" class:dividend-review=matches!(data,ReviewData::Dividends(..)) node_ref=split>
                <div class="stock-side receipt-list-surface" node_ref=side>
                    <div class="stock-side-list">
                        <div class="review-columns review-head">{header}</div>
                        <div class="review-columns review-annual" role="group" aria-label=labels::ANNUAL_TOTAL>
                            <span aria-hidden="true">{labels::ANNUAL_TOTAL}</span>
                            {data.annual_values(years)}
                        </div>
                        <ul>{rows}</ul>
                    </div>
                </div>
                <Show when=move || !pc || selected.get().is_none()>
                    <super::securities::AnnualSecurities data year />
                </Show>
                {list}
                {detail}
            </div>
        }.into_any()
    }
}
