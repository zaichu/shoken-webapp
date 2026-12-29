use crate::features::receipts::ReceiptsTab;
use crate::ui::amount::{Amount, AmountKind};
use crate::ui::detail_dialog::DetailDialog;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::list_row::{self, GroupSummary, ListGroupHeader, ListRowButtonWithDate};
use leptos::prelude::*;

use super::super::amounts::AmountDisplay;
use super::data::{self, CardRowData};

pub(crate) fn receipt_detail<F: Fn() + Clone + Send + 'static>(
    tab: ReceiptsTab,
    card: Signal<CardRowData>,
    before_fields: ViewFnOnce,
    on_close: F,
) -> impl IntoView + use<F> {
    let fields = Memo::new(move |_| card.with(|row| data::receipt_detail_cells(tab, row)));
    let security = card.get_untracked();
    view! {
        <DetailDialog
            name=Signal::derive(move || card.read().name.clone())
            code=security.code.unwrap_or_default()
            product=data::compact_value(&security.details, labels::PRODUCT).0
            account=Signal::derive(move || card.read().account.clone())
            before_fields
            left=Signal::derive(move || fields.read().0.clone())
            right=Signal::derive(move || fields.read().1.clone())
            on_close
            testid="receipt-detail-dialog"
        />
    }
}

#[component]
fn CompactReceiptRow(tab: ReceiptsTab, card: CardRowData) -> impl IntoView {
    let (hero_value, hero_tone) = data::compact_value(&card.details, labels::AFTER_TAX);
    let row_code = card.code.clone().filter(|code| !code.is_empty());
    let row_name = list_row::security_name(row_code, card.name.clone());
    let short_date = format::format_short_date(&card.date.replace('/', "-"));
    let sheet_open = RwSignal::new(false);

    view! {
        <li class="list-row-item" data-testid="receipt-card">
            <ListRowButtonWithDate
                testid="receipt-row-button"
                on_click=move |_| sheet_open.set(true)
                date=short_date
                name=row_name
                primary=view! {
                    <Amount kind=AmountKind::Delta text=hero_value tone=hero_tone />
                }
            />
            <Show when=move || sheet_open.get()>
                {self::receipt_detail(tab, Signal::stored(card.clone()), ViewFnOnce::default(), move || sheet_open.set(false))}
            </Show>
        </li>
    }
}

#[component]
pub(crate) fn CompactReceiptGroup(
    tab: ReceiptsTab,
    label: String,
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
                        <CompactReceiptRow tab=tab card=card />
                    })
                    .collect_view()}
            </ul>
        </section>
    }
}
