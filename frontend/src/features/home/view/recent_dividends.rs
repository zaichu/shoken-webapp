use super::super::store::{self, Fetched, HomeOverviewData};
use crate::api::dto::Dividend;
use crate::features::asset_balance;
use crate::features::receipts;
use crate::session;
use crate::ui::amount::{Amount, AmountKind};
use crate::ui::badge::AccountBadge;
use crate::ui::detail_dialog::{DetailCell, DetailDialog};
use crate::ui::empty_state::EmptyPanel;
use crate::ui::format;
use crate::ui::home::{HomeCardError, HomeCardHead, HomeCardSkeleton, HomeListCard};
use crate::ui::labels;
use crate::ui::list_row::ListRowButtonWithoutSecondary;
use crate::ui::summary::SummaryTone;
use leptos::prelude::*;

pub(super) fn home_dividend_dialog_cells(
    full_date: &str,
    shares: String,
    per_share: String,
    gross: (String, SummaryTone),
    tax: (String, SummaryTone),
    net: (String, SummaryTone),
) -> (Vec<DetailCell>, Vec<DetailCell>) {
    let left = vec![
        DetailCell::plain(
            labels::PAYMENT_DATE.to_string(),
            format::format_iso_date(full_date),
        ),
        DetailCell::plain(labels::QUANTITY.to_string(), shares),
        DetailCell::plain(labels::PER_SHARE_DIVIDEND.to_string(), per_share),
    ];
    let right = vec![
        DetailCell {
            label: labels::BEFORE_TAX.to_string(),
            value: gross.0,
            sub: None,
            sub_rate: None,
            sub_rate_tone: SummaryTone::Neutral,
            tone: gross.1,
            bold: false,
            kind: AmountKind::Delta,
        },
        DetailCell {
            label: labels::TAX.to_string(),
            value: tax.0,
            sub: None,
            sub_rate: None,
            sub_rate_tone: SummaryTone::Neutral,
            tone: tax.1,
            bold: false,
            kind: if tax.1 == SummaryTone::Neutral {
                AmountKind::Plain
            } else {
                AmountKind::Delta
            },
        },
        DetailCell::strong(
            labels::AFTER_TAX.to_string(),
            net.0,
            net.1,
            AmountKind::Delta,
        ),
    ];
    (left, right)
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
    pub(super) full_date: String,
    pub(super) name: String,
    pub(super) account: String,
    pub(super) net_signed: String,
    pub(super) net_tone: SummaryTone,
    pub(super) gross_signed: String,
    pub(super) gross_tone: SummaryTone,
    pub(super) tax_signed: String,
    pub(super) tax_tone: SummaryTone,
    pub(super) per_share: String,
    pub(super) shares: String,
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
        full_date: row.settlement_date.clone(),
        name: row.security_name.clone(),
        account: String::from(row.account.clone()),
        net_signed,
        net_tone: SummaryTone::of_value(net_value),
        gross_signed,
        gross_tone: SummaryTone::of_value(gross_value),
        tax_signed,
        tax_tone: SummaryTone::of_value(-tax_value),
        per_share: format::format_currency(asset_balance::dec_to_f64(&row.unit_price)),
        shares: format::format_number_value(asset_balance::dec_to_f64(&row.shares)),
    }
}

#[component]
fn HomeDividendRow(row: Dividend) -> impl IntoView {
    let texts = home_dividend_row_texts(&row);
    let code = texts.code.clone();
    let date = texts.date.clone();
    let full_date = texts.full_date.clone();
    let sheet_title = texts.name.clone();
    let row_name = texts.name.clone();
    let account = texts.account.clone();
    let account_for_meta = texts.account.clone();
    // 行だけでは税区分が分からないため受取額に添える(ダイアログは項目名で分かる)。
    // 接尾辞は Amount の外に出す(金額の文字列に混ぜると正負の色が出ないため)
    let net_for_row = texts.net_signed.clone();
    let net_tax_suffix = format!("({})", labels::AFTER_TAX);
    let net_tone = texts.net_tone;
    let code_for_meta = code.clone();
    let date_for_meta = date.clone();
    let sheet_open = RwSignal::new(false);
    let dialog_open = sheet_open;
    let dialog_name = sheet_title.clone();
    let dialog_code = if code == labels::MISSING {
        String::new()
    } else {
        code.clone()
    };
    let dialog_account = account.clone();
    let (dialog_left, dialog_right) = home_dividend_dialog_cells(
        &full_date,
        texts.shares.clone(),
        texts.per_share.clone(),
        (texts.gross_signed.clone(), texts.gross_tone),
        (texts.tax_signed.clone(), texts.tax_tone),
        (texts.net_signed.clone(), net_tone),
    );
    view! {
        <li class="list-row-item" data-testid="home-dividend-row">
            <ListRowButtonWithoutSecondary
                testid="home-dividend-button"
                on_click=move |_| sheet_open.set(true)
                name=move || row_name.clone()
                primary=move || view! {
                    <Amount
                        kind=AmountKind::Delta
                        text=net_for_row.clone()
                        tone=net_tone
                    /><span class="text-cell text-text-muted">{net_tax_suffix.clone()}</span>
                }
                meta=move || view! {
                    {date_for_meta.clone()}
                    {" · "}
                    {code_for_meta.clone()}
                    {" · "}
                    <AccountBadge label=account_for_meta.clone() />
                }
            />
            <Show when=move || dialog_open.get()>
                <DetailDialog
                    name=dialog_name.clone()
                    code=dialog_code.clone()
                    account=dialog_account.clone()
                    left=dialog_left.clone()
                    right=dialog_right.clone()
                    on_close=move || dialog_open.set(false)
                    testid="home-dividend-dialog"
                />
            </Show>
        </li>
    }
}

#[component]
pub(super) fn RecentDividendsCard(data: HomeOverviewData) -> impl IntoView {
    let session = session::use_session();
    let card = move || {
        let generation = session.generation.get();
        store::current_summary(data.recent, generation)
    };
    view! {
        <HomeListCard testid="home-recent-card">
            <HomeCardHead
                title=labels::HOME_RECENT_DIVIDENDS
                href="/receipts?tab=dividend"
                link_label=labels::HOME_SEE_ALL
                on_open=receipts::reset_search()
            />
            {move || match card() {
                None => view! { <HomeCardSkeleton /> }.into_any(),
                Some(Fetched::Failed) => view! { <HomeCardError message=labels::HOME_RECENT_FETCH_FAILED.to_string() /> }.into_any(),
                Some(Fetched::Loaded(rows)) if rows.is_empty() => {
                    view! { <EmptyPanel title=labels::HOME_NO_RECENT /> }
                        .into_any()
                }
                Some(Fetched::Loaded(rows)) => view! {
                    <ul class="asset-compact-list" data-testid="home-recent-list">
                        {rows
                            .iter()
                            .cloned()
                            .map(|row| view! { <HomeDividendRow row=row /> })
                            .collect_view()}
                    </ul>
                }
                    .into_any(),
            }}
        </HomeListCard>
    }
}
