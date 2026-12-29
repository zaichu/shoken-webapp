use super::{amounts, cards, dividends};
use crate::features::receipts::ReceiptsTab;
use crate::features::receipts::dividend_review;
use crate::features::receipts::kind::ReceiptRowData;
use crate::features::receipts::review::Month;
use crate::support::period;
use crate::ui::amount::Amount;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::detail_dialog::DetailListDialog;
use crate::ui::empty_state::EmptyState;
use crate::ui::list_row::{self, ListGroupHeader, ListRowButtonWithDate};
use crate::ui::segmented::Segmented;
use crate::ui::{dialog, format, labels};
use leptos::prelude::*;
use rust_decimal::Decimal;

#[component]
pub(super) fn ReviewSwitch(tab: ReceiptsTab, review: RwSignal<bool>) -> impl IntoView {
    view! {
        <Segmented
            options=&[("details", labels::RECEIPT_DETAILS), ("review", labels::TRADE_REVIEW)]
            value=Signal::derive(move || if review.get() { "review" } else { "details" }.to_owned())
            on_change=move |value| {
                let next = value == "review";
                review.set(next);
                tab.sync_tab_url(next);
            }
            aria_label=labels::RECEIPTS_TITLE
        />
    }
}

pub(super) fn period_label(months: &[Month]) -> String {
    match months {
        [] => String::new(),
        [one] => period::group_label(&one.key),
        [last, .., first] => labels::receipt_range_between(
            &period::group_label(&first.key),
            &period::group_label(&last.key),
        ),
    }
}

fn display_amount(amount: Decimal) -> amounts::AmountDisplay {
    amounts::amount_display(
        labels::REALIZED_PROFIT_LOSS,
        &shared::format::format_row_amount(amount),
        amount,
    )
}

pub(super) fn money(amount: Decimal) -> impl IntoView {
    let (text, tone, kind) = display_amount(amount);
    view! { <Amount text tone kind /> }
}

fn outcome(count: usize, total: Decimal) -> impl IntoView {
    view! {
        <span>
            <span class="review-count">{labels::count(count)}</span>
            {if count == 0 {
                view! { <span class="font-normal text-text-muted">{labels::MISSING}</span> }.into_any()
            } else {
                money(total).into_any()
            }}
        </span>
    }
}

fn month_row(month: &Month) -> impl IntoView + use<> {
    let (year, number) = month.key.split_once('-').unwrap_or_default();
    view! {
        <span class="text-left">
            <span class="review-year">{labels::receipt_year_label(year)}</span>
            {labels::receipt_month_label(number.parse().unwrap_or_default())}
        </span>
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
                        primary=money(sale.realized_profit_and_loss)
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
    Sales(Memo<Vec<Month>>),
    Dividends(Memo<dividend_review::Review>, dividends::Years),
}

impl ReviewData {
    fn list(
        self,
        index: usize,
        pc: bool,
        selected_item: RwSignal<Option<usize>>,
    ) -> Option<(String, AnyView)> {
        Some(match self {
            Self::Sales(months) => {
                let months = months.read();
                let month = months.get(index)?;
                let heading =
                    labels::sales_heading(&period::group_label(&month.key), month.sales.len());
                let list = sale_list(month, selected_item);
                let body = view! {
                    {pc.then(|| view! { <ListGroupHeader label=heading.clone() summary=None /> })}
                    {list}
                };
                (heading, body.into_any())
            }
            Self::Dividends(report, years) => {
                dividends::security_list(report.read().months.get(index)?, years, pc, selected_item)
            }
        })
    }

    fn detail(self, index: usize, selected_item: RwSignal<Option<usize>>) -> Option<AnyView> {
        let item = selected_item.get()?;
        let close = move || selected_item.set(None);
        Some(match self {
            Self::Sales(months) => {
                let months = months.read();
                let sale = months.get(index)?.sales.get(item)?;
                let tab = ReceiptsTab::DomesticStock;
                let card = cards::card_for(tab, sale);
                cards::receipt_detail(tab, Signal::stored(card), ViewFnOnce::default(), close)
                    .into_any()
            }
            Self::Dividends(report, _) => {
                let report = report.read();
                let security = report.months.get(index)?.securities.get(item)?;
                dividends::payment_detail(&security.payments, close).into_any()
            }
        })
    }
}

#[component]
pub(super) fn TradeReview(data: ReviewData) -> impl IntoView {
    let desktop = RwSignal::new(dialog::is_pc_width());
    let resize = window_event_listener(leptos::ev::resize, move |_| {
        let next = dialog::is_pc_width();
        if desktop.get_untracked() != next {
            desktop.set(next);
        }
    });
    on_cleanup(move || resize.remove());

    move || {
        let pc = desktop.get();
        let (first, header, rows) = match data {
            ReviewData::Sales(months) => {
                if months.with(Vec::is_empty) {
                    return view! { <EmptyState title=labels::NO_SALES framed=true /> }.into_any();
                }
                let header = view! {
                    <span class="text-left">{labels::TRADE_MONTH}</span>
                    <span>{labels::WINS}</span>
                    <span>{labels::LOSSES}</span>
                    <span>{if pc {labels::REALIZED_BEFORE_TAX} else {labels::REALIZED_PROFIT_LOSS}}</span>
                };
                (
                    0,
                    header.into_any(),
                    months
                        .read()
                        .iter()
                        .map(|m| month_row(m).into_any())
                        .collect::<Vec<_>>(),
                )
            }
            ReviewData::Dividends(report, years) => dividends::month_rows(&report.read(), years),
        };
        let selected = RwSignal::new(pc.then_some(first));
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
            if pc && let ReviewData::Dividends(report, years) = data {
                let month = report.read_untracked().months[index].number;
                years.save(years.selected.get_untracked(), Some(month));
            }
            selected.set(Some(index));
        };
        let rows = rows.into_iter().enumerate().map(|(index, row)| {
                view! {
                    <li class="list-row-item">
                        <Button variant=ButtonVariant::RowButton class="review-columns review-month"
                            attr:aria-current=move || (selected.get() == Some(index)).then_some("true")
                            attr:aria-haspopup=(!pc).then_some("dialog")
                            on_click=move |_| select(index)
                        >
                            {row}
                        </Button>
                    </li>
                }
            })
            .collect_view();
        let list = move || {
            let index = selected.get()?;
            if !pc && selected_item.get().is_some() {
                return None;
            }
            let (heading, list) = data.list(index, pc, selected_item)?;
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
        }.into_any()
    }
}
