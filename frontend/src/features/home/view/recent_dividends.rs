use super::super::store::{self, Fetched, HomeOverviewData};
use crate::api::dto::Dividend;
use crate::features::asset_balance;
use crate::features::receipts;
use crate::session;
use crate::ui::amount::{Amount, AmountKind};
use crate::ui::badge::AccountBadge;
use crate::ui::detail_dialog::{self, DetailCell, DetailDialog, ToneText};
use crate::ui::empty_state::EmptyState;
use crate::ui::format;
use crate::ui::home::{HomeCardError, HomeCardHead, HomeCardSkeleton, HomeListCard};
use crate::ui::labels;
use crate::ui::list_row::{self, ListRowButtonWithoutSecondary};
use crate::ui::summary::SummaryTone;
use leptos::prelude::*;
use shared::value::RecordId;

pub(super) fn home_dividend_dialog_cells(
    row: &Dividend,
    gross: ToneText,
    tax: ToneText,
    net: ToneText,
) -> (Vec<DetailCell>, Vec<DetailCell>) {
    let left = vec![
        DetailCell::plain(
            labels::PAYMENT_DATE,
            format::format_iso_date(&row.settlement_date),
        ),
        DetailCell::plain(
            labels::QUANTITY,
            format::format_number_value(asset_balance::dec_to_f64(&row.shares)),
        ),
        DetailCell::plain(
            labels::dividend_unit(&row.product),
            receipts::dividend_unit_price_text(row.unit_price, row.dividends_before_tax),
        )
        .with_yen(receipts::dividend_unit_price(
            row.unit_price,
            row.dividends_before_tax,
        )),
    ];
    (
        left,
        detail_dialog::tax_breakdown_cells(
            gross,
            tax,
            net,
            [row.dividends_before_tax, row.taxes, row.net_amount_received].map(Some),
        ),
    )
}

pub(super) fn signed_gross_text(value: f64, text: &str) -> String {
    if value > 0.0 && !text.trim_start().starts_with('+') {
        format!("+{text}")
    } else {
        text.to_string()
    }
}

pub(super) fn signed_tax_text(value: f64, text: &str) -> String {
    if value > 0.0 {
        format!("-{text}")
    } else if value < 0.0 {
        format!("+{}", text.trim_start_matches('-'))
    } else {
        text.to_string()
    }
}

/// 明細行に並べる表示文言。符号の付け方はダイアログと行でそろえる
pub(super) struct HomeDividendRowTexts {
    pub(super) code: String,
    pub(super) date: String,
    pub(super) name: String,
    pub(super) account: String,
    pub(super) net_signed: String,
    pub(super) net_tone: SummaryTone,
    pub(super) gross_signed: String,
    pub(super) gross_tone: SummaryTone,
    pub(super) tax_signed: String,
    pub(super) tax_tone: SummaryTone,
}

pub(super) fn home_dividend_row_texts(row: &Dividend) -> HomeDividendRowTexts {
    let code = if row.security_code.is_empty() {
        labels::MISSING.to_string()
    } else {
        row.security_code.clone()
    };
    let net_value = asset_balance::dec_to_f64(&row.net_amount_received);
    let net = format::format_currency(net_value);
    let net_signed = if net_value > 0.0 {
        format!("+{net}")
    } else {
        net.clone()
    };
    let gross_value = asset_balance::dec_to_f64(&row.dividends_before_tax);
    let gross_signed = signed_gross_text(gross_value, &format::format_currency(gross_value));
    let tax_value = asset_balance::dec_to_f64(&row.taxes);
    let tax_signed = signed_tax_text(tax_value, &format::format_currency(tax_value));
    HomeDividendRowTexts {
        code,
        date: format::format_short_date(&row.settlement_date),
        name: row.security_name.clone(),
        account: String::from(row.account.clone()),
        net_signed,
        net_tone: SummaryTone::of_value(net_value),
        gross_signed,
        gross_tone: SummaryTone::of_value(gross_value),
        tax_signed,
        tax_tone: SummaryTone::of_value(-tax_value),
    }
}

#[component]
fn HomeDividendRow(row: Dividend, selected: RwSignal<Option<RecordId>>) -> impl IntoView {
    let texts = home_dividend_row_texts(&row);
    let code = texts.code.clone();
    let date = texts.date.clone();
    let sheet_title = texts.name.clone();
    let row_name = texts.name.clone();
    let account = texts.account.clone();
    let account_for_meta = texts.account.clone();
    let net_for_row = texts.net_signed.clone();
    let net_tone = texts.net_tone;
    let row_code = (code != labels::MISSING).then(|| code.clone());
    let date_for_meta = date.clone();
    let dialog_name = sheet_title.clone();
    let dialog_code = if code == labels::MISSING {
        String::new()
    } else {
        code.clone()
    };
    let dialog_account = account.clone();
    let (dialog_left, dialog_right) = home_dividend_dialog_cells(
        &row,
        (texts.gross_signed.clone(), texts.gross_tone),
        (texts.tax_signed.clone(), texts.tax_tone),
        (texts.net_signed.clone(), net_tone),
    );
    let id = row.id;
    let dialog_id = id.clone();
    view! {
        <li class="list-row-item" data-testid="home-dividend-row">
            <ListRowButtonWithoutSecondary
                testid="home-dividend-button"
                on_click=move |_| selected.set(Some(id.clone()))
                name=list_row::security_name(row_code, row_name)
                primary=move || view! {
                    <Amount
                        kind=AmountKind::Delta
                        text=net_for_row.clone()
                        tone=net_tone
                    />
                }
                meta=move || view! {
                    {date_for_meta.clone()}
                    {" · "}
                    <AccountBadge label=account_for_meta.clone() />
                }
            />
            <Show when=move || selected.with(|id| id.as_ref() == Some(&dialog_id))>
                <DetailDialog
                    name=dialog_name.clone()
                    code=dialog_code.clone()
                    product=row.product.clone()
                    account=dialog_account.clone()
                    left=dialog_left.clone()
                    right=dialog_right.clone()
                    on_close=move || selected.set(None)
                    testid="home-dividend-dialog"
                />
            </Show>
        </li>
    }
}

#[component]
pub(super) fn RecentDividendsCard(data: HomeOverviewData) -> impl IntoView {
    let session = session::use_session();
    let selected = RwSignal::new(None);
    let card = Memo::new(move |_| {
        let generation = session.generation.get();
        store::current_summary(data.recent, generation)
    });
    Effect::watch(
        move || session.generation.get(),
        move |_, _, _| selected.set(None),
        false,
    );
    view! {
        <HomeListCard testid="home-recent-card">
            <HomeCardHead
                title=labels::HOME_RECENT_DIVIDENDS_NET
                href="/receipts?tab=dividend"
                link_label=labels::HOME_RECEIPTS_LINK
                on_open=receipts::reset_search()
            />
            {move || match card.get() {
                None => view! { <HomeCardSkeleton /> }.into_any(),
                Some(Fetched::Failed) => view! { <HomeCardError message=labels::HOME_RECENT_FETCH_FAILED.to_string() /> }.into_any(),
                Some(Fetched::Loaded(rows)) if rows.is_empty() => {
                    view! { <EmptyState title=labels::HOME_NO_RECENT /> }
                        .into_any()
                }
                Some(Fetched::Loaded(rows)) => view! {
                    <ul class="asset-compact-list" data-testid="home-recent-list">
                        {rows
                            .iter()
                            .cloned()
                            .map(|row| view! { <HomeDividendRow row=row selected /> })
                            .collect_view()}
                    </ul>
                }
                    .into_any(),
            }}
        </HomeListCard>
    }
}
