use super::amounts;
use crate::features::receipts::ReceiptsTab;
use crate::features::receipts::review::{Month, Sale};
use crate::support::period;
use crate::ui::amount::Amount;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::detail_dialog::{DetailCell, DetailDialog, DetailListDialog};
use crate::ui::empty_state::EmptyState;
use crate::ui::list_row::{self, ListGroupHeader, ListRowButtonWithDate};
use crate::ui::segmented::Segmented;
use crate::ui::{dialog, format, labels};
use leptos::prelude::*;
use rust_decimal::Decimal;

#[component]
pub(super) fn ReviewSwitch(review: RwSignal<bool>) -> impl IntoView {
    view! {
        <Segmented
            options=&[("details", labels::RECEIPT_DETAILS), ("review", labels::TRADE_REVIEW)]
            value=Signal::derive(move || if review.get() { "review" } else { "details" }.to_owned())
            on_change=move |value| {
                let next = value == "review";
                review.set(next);
                ReceiptsTab::DomesticStock.sync_tab_url(next);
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

fn money(amount: Decimal) -> impl IntoView {
    let (text, tone, kind) = display_amount(amount);
    view! { <Amount text tone kind /> }
}

fn outcome(count: usize, total: Decimal) -> impl IntoView {
    view! {
        <span class="review-pair">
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
                        date=format::format_short_date(&sale.date)
                        name=list_row::security_name(Some(sale.code.clone()), sale.name.clone())
                        primary=money(sale.amount)
                        testid="review-sale"
                        on_click=move |_| selected_sale.set(Some(index))
                    />
                </li>
            }).collect_view()}
        </ul>
    }
}

fn sale_detail(sale: &Sale, selected_sale: RwSignal<Option<usize>>) -> impl IntoView + use<> {
    let (text, tone, _) = display_amount(sale.amount);
    view! {
        <DetailDialog
            name=sale.name.clone()
            code=sale.code.clone()
            account=sale.account.clone()
            left=vec![DetailCell::plain(labels::TRADE_DATE, format::format_iso_date(&sale.date))]
            right=vec![DetailCell::delta(labels::REALIZED_BEFORE_TAX, (text, tone))]
            on_close=move || selected_sale.set(None)
        />
    }
}

#[component]
pub(super) fn TradeReview(months: Memo<Vec<Month>>) -> impl IntoView {
    let desktop = RwSignal::new(dialog::is_pc_width());
    let resize = window_event_listener(leptos::ev::resize, move |_| {
        let next = dialog::is_pc_width();
        if desktop.get_untracked() != next {
            desktop.set(next);
        }
    });
    on_cleanup(move || resize.remove());

    move || {
        if months.with(Vec::is_empty) {
            return view! { <EmptyState title=labels::NO_SALES framed=true /> }.into_any();
        }
        let pc = desktop.get();
        let selected = RwSignal::new(pc.then_some(0));
        let selected_sale = RwSignal::new(None);
        let split = NodeRef::<leptos::html::Div>::new();
        let side = NodeRef::<leptos::html::Div>::new();
        let select = move |index| {
            if pc
                && let (Some(split), Some(side)) = (split.get(), side.get())
                && split.get_bounding_client_rect().top() < side.get_bounding_client_rect().top()
            {
                split.scroll_into_view();
            }
            selected.set(Some(index));
        };
        let rows = months
            .read()
            .iter()
            .enumerate()
            .map(|(index, month)| {
                let row = month_row(month);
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
        let sales = move || {
            let months = months.read();
            let month = months.get(selected.get()?)?;
            if !pc && selected_sale.get().is_some() {
                return None;
            }
            let heading =
                labels::sales_heading(&period::group_label(&month.key), month.sales.len());
            let list = sale_list(month, selected_sale);
            Some(if pc {
                view! {
                    <section class="receipt-list-surface review-sales" aria-label=heading.clone()>
                        <ListGroupHeader label=heading.clone() summary=None />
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
        let detail = move || {
            let months = months.read();
            let sale = months
                .get(selected.get()?)?
                .sales
                .get(selected_sale.get()?)?;
            Some(sale_detail(sale, selected_sale))
        };
        view! {
            <div class="stock-split trade-review" node_ref=split>
                <div class="stock-side receipt-list-surface" node_ref=side>
                    <div class="stock-side-list">
                        <div class="review-columns review-head">
                            <span class="text-left">{labels::TRADE_MONTH}</span>
                            <span class="review-pair">{labels::WINS}<span class="max-lg:hidden">{labels::GROSS_PROFIT}</span></span>
                            <span class="review-pair">{labels::LOSSES}<span class="max-lg:hidden">{labels::GROSS_LOSS}</span></span>
                            <span>{if pc {labels::REALIZED_BEFORE_TAX} else {labels::REALIZED_PROFIT_LOSS}}</span>
                        </div>
                        <ul>{rows}</ul>
                    </div>
                </div>
                {sales}
                {detail}
            </div>
        }.into_any()
    }
}
