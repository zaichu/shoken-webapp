use crate::features::receipts::ReceiptsTab;
use crate::ui::amount::{Amount, AmountKind};
use crate::ui::badge::AccountBadge;
use crate::ui::detail_dialog::DetailDialog;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::list_row::{ListGroupHeader, ListRowButtonWithoutSecondary};
use leptos::prelude::*;
use rust_decimal::Decimal;

use super::super::amounts;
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
    let hero_is_profit = amounts::is_profit_label(tab, labels::AFTER_TAX);
    let hero_kind = if hero_is_profit {
        AmountKind::Delta
    } else {
        AmountKind::Plain
    };
    let row_name = name.clone();
    let sheet_title = name.clone();
    let short_date = format::format_short_date(&date.replace('/', "-"));
    let sheet_open = RwSignal::new(false);
    let account_for_meta = account.clone();
    let code_for_meta = code.clone();
    let short_date_for_meta = short_date.clone();
    let sheet_card = CardRowData {
        name,
        code,
        date,
        account: account_for_meta.clone(),
        details,
    };

    let dialog_open = sheet_open;
    let dialog_card = sheet_card.clone();
    let (dialog_left, dialog_right) = data::receipt_detail_cells(tab, &dialog_card);
    let dialog_name = sheet_title.clone();
    let dialog_code = code_for_meta.clone();
    let dialog_account = account_for_meta.clone();

    view! {
        <li class="list-row-item" data-testid="receipt-card">
            <ListRowButtonWithoutSecondary
                testid="receipt-row-button"
                on_click=move |_| sheet_open.set(true)
                name=move || {
                    let text = row_name.clone();
                    view! { <span class="block truncate">{text}</span> }
                }
                primary=move || view! {
                    <span class="receipt-compact-value">
                        <Amount
                            kind=hero_kind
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
            <Show when=move || dialog_open.get()>
                <DetailDialog
                    name=dialog_name.clone()
                    code=dialog_code.clone().unwrap_or_default()
                    account=dialog_account.clone()
                    left=dialog_left.clone()
                    right=dialog_right.clone()
                    on_close=move || dialog_open.set(false)
                    testid="receipt-detail-dialog"
                />
            </Show>
        </li>
    }
}

#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub(crate) fn CompactReceiptGroup(
    tab: ReceiptsTab,
    label: String,
    count: usize,
    summary: Vec<(&'static str, String)>,
    summary_values: Vec<Decimal>,
    cards: Vec<CardRowData>,
) -> impl IntoView {
    let single = summary.is_empty();
    let values: Vec<Decimal> = if single { Vec::new() } else { summary_values };
    let summary: Vec<(&'static str, String)> = if single {
        data::single_row_headline(&cards)
    } else {
        summary
    };
    let headline = data::group_headline_summary(tab, &summary, &values);
    view! {
        <section data-testid="receipt-card-group">
            <ListGroupHeader label=labels::group_count(&label, count) summary=headline />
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
