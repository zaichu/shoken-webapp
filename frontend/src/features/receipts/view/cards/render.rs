use crate::features::receipts::ReceiptsTab;
use crate::ui::amount::{Amount, AmountKind};
use crate::ui::detail_dialog::DetailDialog;
use crate::ui::format;
use crate::ui::list_row::{GroupSummary, ListGroupHeader, ListRowButtonWithDate};
use crate::ui::{labels, receipts};
use leptos::prelude::*;

use super::super::amounts::AmountDisplay;
use super::data::{self, CardRowData};

pub(crate) fn receipt_detail<F: Fn() + Clone + Send + 'static>(
    tab: ReceiptsTab,
    card: CardRowData,
    on_close: F,
) -> impl IntoView + use<F> {
    let (left, right) = data::receipt_detail_cells(tab, &card);
    let fills = card
        .fills
        .iter()
        .map(|fill| {
            let (left, right) = data::receipt_detail_cells(tab, &data::card_for(tab, fill));
            left.into_iter().skip(1).chain(right).collect()
        })
        .collect();
    view! {
        <DetailDialog
            fills
            name=card.name
            code=card.code.unwrap_or_default()
            product=data::compact_value(&card.details, labels::PRODUCT).0
            account=card.account
            left
            right
            on_close
            testid="receipt-detail-dialog"
        />
    }
}

#[component]
fn CompactReceiptRow(has_year: bool, tab: ReceiptsTab, card: CardRowData) -> impl IntoView {
    let (hero_value, hero_tone) = data::compact_value(&card.details, labels::AFTER_TAX);
    let row_code = card.code.clone().filter(|code| !code.is_empty());
    let row_name = receipts::sale_name(row_code, card.name.clone(), card.fills.len());
    let date = if has_year {
        format::format_short_date(&card.date)
    } else {
        card.date.clone()
    };
    let sheet_open = RwSignal::new(false);

    view! {
        <li class="list-row-item" data-testid="receipt-card">
            <ListRowButtonWithDate
                testid="receipt-row-button"
                on_click=move |_| sheet_open.set(true)
                date
                name=row_name
                primary=view! {
                    <Amount kind=AmountKind::Delta text=hero_value tone=hero_tone />
                }
            />
            <Show when=move || sheet_open.get()>
                {self::receipt_detail(tab, card.clone(), move || sheet_open.set(false))}
            </Show>
        </li>
    }
}

#[component]
pub(crate) fn CompactReceiptGroup(
    tab: ReceiptsTab,
    label: String,
    has_year: bool,
    net: AmountDisplay,
    cards: Vec<CardRowData>,
) -> impl IntoView {
    let (value, tone, kind) = net;
    let summary = GroupSummary {
        label: tab.summary_primary_label().to_string(),
        value,
        tone,
        kind,
    };
    view! {
        <section data-testid="receipt-card-group">
            <ListGroupHeader label=label summary=Some(summary) />
            <ul class="receipt-compact-list">
                {cards
                    .into_iter()
                    .map(|card| view! {
                        <CompactReceiptRow has_year tab=tab card=card />
                    })
                    .collect_view()}
            </ul>
        </section>
    }
}
