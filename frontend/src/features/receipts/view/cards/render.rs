use crate::features::receipts::ReceiptsTab;
use crate::ui::amount::{Amount, AmountKind};
use crate::ui::badge::AccountBadge;
use crate::ui::detail_dialog::DetailDialog;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::list_row::{GroupSummary, ListGroupHeader, ListRowButtonWithoutSecondary};
use leptos::prelude::*;

use super::super::amounts::AmountDisplay;
use super::data::{self, CardRowData};

#[component]
fn CompactReceiptRow(tab: ReceiptsTab, card: CardRowData) -> impl IntoView {
    let CardRowData {
        name,
        code,
        date,
        account,
        details,
        ..
    } = card;
    let (hero_value, hero_tone) = data::compact_value(&details, labels::AFTER_TAX);
    let row_name = name.clone();
    let short_date = format::format_short_date(&date.replace('/', "-"));
    let sheet_open = RwSignal::new(false);
    let account_for_meta = account.clone();
    let code_for_meta = code.clone();
    let short_date_for_meta = short_date.clone();
    let sheet_card = CardRowData {
        name,
        code,
        date,
        account,
        details,
    };

    view! {
        <li class="list-row-item" data-testid="receipt-card">
            <ListRowButtonWithoutSecondary
                testid="receipt-row-button"
                on_click=move |_| sheet_open.set(true)
                name=row_name
                primary=move || view! {
                    <span class="receipt-compact-value">
                        <Amount
                            kind=AmountKind::Delta
                            text=hero_value.clone()
                            tone=hero_tone
                        />
                    </span>
                }
                meta=move || view! {
                    {short_date_for_meta.clone()}
                    {code_for_meta
                        .clone()
                        .and_then(|code| {
                            let trimmed = code.trim().to_string();
                            (!trimmed.is_empty()).then_some(trimmed)
                        })
                        .map(|trimmed| {
                            view! { {" · "} <span class="receipt-compact-code">{trimmed}</span> }
                        })}
                    {" · "}
                    <AccountBadge label=account_for_meta.clone() />
                }
            />
            <Show when=move || sheet_open.get()>
                {
                    let (left, right) = data::receipt_detail_cells(tab, &sheet_card);
                    view! {
                        <DetailDialog
                            name=sheet_card.name.clone()
                            code=sheet_card.code.clone().unwrap_or_default()
                            account=sheet_card.account.clone()
                            left=left
                            right=right
                            on_close=move || sheet_open.set(false)
                            testid="receipt-detail-dialog"
                        />
                    }
                }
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
