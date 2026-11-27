use crate::features::receipts::kind::{CardFields, CardRole};
use crate::features::receipts::{ReceiptCell, ReceiptsTab};
use crate::settings;
use crate::ui::amount::{Amount, AmountKind};
use crate::ui::badge::{AccountBadge, CodeBadge};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::card::{Card, CardVariant};
use crate::ui::detail_dialog::{DetailCell, DetailDialog};
use crate::ui::disclosure::{ChevronIcon, DisclosureStyle, DisclosureToggle};
use crate::ui::format;
use crate::ui::labels;
use crate::ui::list_row::{GroupSummary, ListGroupHeader, ListRowButtonWithoutSecondary};
use crate::ui::receipts::{
    ReceiptGroupBreakdown, ReceiptGroupCount, ReceiptGroupDetails, ReceiptGroupHeadLabel,
    ReceiptGroupLabel, ReceiptGroupSummaryMeta, ReceiptGroupSummaryValue, ReceiptItemDetails,
    ReceiptItemHead, ReceiptItemMeta, ReceiptItemTitleName, ReceiptItemTitleRow,
    ReceiptMobileGroupList,
};
use crate::ui::security_link;
use crate::ui::security_link::SecurityCodeLink;
use crate::ui::stat_row::StatRow;
use leptos::prelude::*;
use rust_decimal::Decimal;
use rust_decimal::RoundingStrategy;
use std::collections::HashSet;

// 税引前(配当金・実現損益・ダイアログの税引前)と税引後はお金の出入りとして Delta。
pub(crate) fn is_profit_label(_tab: ReceiptsTab, label: &str) -> bool {
    matches!(
        label,
        labels::REALIZED_PROFIT_LOSS
            | labels::AFTER_TAX
            | labels::DIVIDEND_AMOUNT
            | labels::BEFORE_TAX
    )
}

pub(crate) fn is_tax_label(label: &str) -> bool {
    label == labels::TAX
}

pub(crate) fn tax_signed_text(raw: &str) -> String {
    if is_positive_text(raw) {
        format!("-{raw}")
    } else if is_negative_text(raw) {
        tax_refund_text(&format!("+{}", raw.trim_start_matches('-')))
    } else {
        raw.to_string()
    }
}

fn is_negative_amount(value: Decimal) -> bool {
    value < Decimal::ZERO
}

fn is_positive_amount(value: Decimal) -> bool {
    value > Decimal::ZERO
}

/// format_amount と同じ丸めで表示ゼロになる正値は符号なしにし、-0.0 と出る負値は負のままにする。
pub(crate) fn round_for_summary_display(value: Decimal) -> Decimal {
    if value <= Decimal::ZERO {
        return value;
    }
    let rounded = match settings::current_amount_unit() {
        settings::AmountUnit::Yen => {
            value.round_dp_with_strategy(15, RoundingStrategy::MidpointAwayFromZero)
        }
        unit => (value / unit.divisor())
            .round_dp_with_strategy(1, RoundingStrategy::MidpointAwayFromZero),
    };
    if rounded.is_zero() {
        Decimal::ZERO
    } else {
        value
    }
}

pub(crate) fn amount_for_label(
    label: &str,
    amounts: (Decimal, Decimal, Decimal),
) -> Option<Decimal> {
    if label == labels::TAX {
        Some(amounts.1)
    } else if label == labels::AFTER_TAX {
        Some(amounts.2)
    } else if label == labels::DIVIDEND_AMOUNT
        || label == labels::REALIZED_PROFIT_LOSS
        || label == labels::BEFORE_TAX
    {
        Some(amounts.0)
    } else {
        None
    }
}

pub(crate) fn is_negative_amount_for_label(tab: ReceiptsTab, label: &str, amount: Decimal) -> bool {
    if is_tax_label(label) {
        return is_positive_amount(amount);
    }
    is_profit_label(tab, label) && is_negative_amount(amount)
}

pub(crate) fn is_positive_amount_for_label(tab: ReceiptsTab, label: &str, amount: Decimal) -> bool {
    if is_tax_label(label) {
        return false;
    }
    is_profit_label(tab, label) && is_positive_amount(amount)
}

fn tax_refund_text(signed: &str) -> String {
    format!("{signed} {}", labels::TAX_REFUND)
}

fn tax_signed_text_amount(raw: &str, amount: Decimal) -> String {
    if is_positive_amount(amount) {
        format!("-{raw}")
    } else if is_negative_amount(amount) {
        tax_refund_text(&format!("+{}", raw.trim_start_matches('-')))
    } else {
        raw.to_string()
    }
}

pub(crate) fn signed_text_for_profit_amount(
    tab: ReceiptsTab,
    label: &str,
    value: &str,
    amount: Decimal,
) -> String {
    if is_tax_label(label) {
        return tax_signed_text_amount(value, amount);
    }
    if is_profit_label(tab, label)
        && is_positive_amount(amount)
        && !value.trim_start().starts_with('+')
    {
        format!("+{value}")
    } else {
        value.to_string()
    }
}

pub(crate) fn amount_kind_for_label_amount(
    tab: ReceiptsTab,
    label: &str,
    amount: Decimal,
) -> AmountKind {
    if is_tax_label(label) {
        if is_negative_amount(amount) {
            return AmountKind::Plain;
        }
        if is_positive_amount(amount) {
            return AmountKind::Delta;
        }
        return AmountKind::Plain;
    }
    if is_profit_label(tab, label) {
        return AmountKind::Delta;
    }
    AmountKind::Plain
}

pub(crate) fn amount_display(
    tab: ReceiptsTab,
    label: &str,
    raw: &str,
    amount: Option<Decimal>,
) -> (String, bool, bool, AmountKind) {
    amount
        .filter(|_| is_profit_label(tab, label) || is_tax_label(label))
        .map_or_else(
            || {
                (
                    signed_text_for_profit(tab, label, raw),
                    is_negative_labeled_value(tab, label, raw),
                    is_positive_labeled_value(tab, label, raw),
                    amount_kind_for_label(tab, label, raw),
                )
            },
            |value| {
                (
                    signed_text_for_profit_amount(tab, label, raw, value),
                    is_negative_amount_for_label(tab, label, value),
                    is_positive_amount_for_label(tab, label, value),
                    amount_kind_for_label_amount(tab, label, value),
                )
            },
        )
}

fn stripped_amount_text(value: &str) -> String {
    let without_symbols: String = value
        .trim()
        .chars()
        .filter(|c| !matches!(c, '¥' | '￥' | '$' | '€' | '£' | ',') && !c.is_whitespace())
        .collect();
    // 表示単位(円/千円/万円)を除く。長い接尾辞から剥がす
    for suffix in [labels::THOUSAND_YEN, labels::TEN_THOUSAND_YEN, labels::YEN] {
        if let Some(stripped) = without_symbols.strip_suffix(suffix) {
            return stripped.to_string();
        }
    }
    without_symbols
}

fn valid_amount_digits(normalized: &str) -> bool {
    let digits = normalized
        .strip_prefix('-')
        .or_else(|| normalized.strip_prefix('+'))
        .unwrap_or(normalized);
    !digits.is_empty()
        && digits
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

pub(crate) fn is_negative_text(value: &str) -> bool {
    let normalized = stripped_amount_text(value);
    if !valid_amount_digits(&normalized) {
        return false;
    }
    // 「-¥0」のような真のゼロは負としないが、小数部を持つ -0.0 は
    // 丸め前の符号を残した表示なので負とする
    normalized.parse::<f64>().is_ok_and(|n| {
        n < 0.0 || (n == 0.0 && normalized.starts_with('-') && normalized.contains('.'))
    })
}

pub(crate) fn is_negative_labeled_value(tab: ReceiptsTab, label: &str, value: &str) -> bool {
    if is_tax_label(label) {
        return is_positive_text(value);
    }
    is_profit_label(tab, label) && is_negative_text(value)
}

pub(crate) fn is_positive_text(value: &str) -> bool {
    let normalized = stripped_amount_text(value);
    if !valid_amount_digits(&normalized) {
        return false;
    }
    normalized.parse::<f64>().is_ok_and(|n| n > 0.0)
}

pub(crate) fn is_positive_labeled_value(tab: ReceiptsTab, label: &str, value: &str) -> bool {
    if is_tax_label(label) {
        return false;
    }
    is_profit_label(tab, label) && is_positive_text(value)
}

/// 損益と税額の正値に符号を付ける。税額は出ていくお金として反転する。
/// 0・欠損・既に符号付き・対象外はそのまま返す。
pub(crate) fn signed_text_for_profit(tab: ReceiptsTab, label: &str, value: &str) -> String {
    if is_tax_label(label) {
        return tax_signed_text(value);
    }
    if is_profit_label(tab, label)
        && is_positive_text(value)
        && !value.trim_start().starts_with('+')
    {
        format!("+{value}")
    } else {
        value.to_string()
    }
}

pub(crate) fn amount_kind_for_label(tab: ReceiptsTab, label: &str, value: &str) -> AmountKind {
    if is_tax_label(label) {
        if is_negative_text(value) {
            return AmountKind::Plain;
        }
        if is_positive_text(value) {
            return AmountKind::Delta;
        }
        return AmountKind::Plain;
    }
    if is_profit_label(tab, label) {
        return AmountKind::Delta;
    }
    AmountKind::Plain
}

#[derive(Clone)]
pub(crate) enum CardDetailValue {
    Text {
        text: String,
        negative: bool,
        positive: bool,
        is_profit: bool,
    },
    CopyName {
        display: String,
        copy: String,
    },
}

#[derive(Clone)]
pub(crate) struct CardDetail {
    pub(crate) label: String,
    pub(crate) value: CardDetailValue,
}

#[derive(Clone)]
pub(crate) struct CardRowData {
    pub(crate) name: CardDetailValue,
    pub(crate) code: Option<String>,
    pub(crate) date: String,
    pub(crate) account: String,
    pub(crate) details: Vec<CardDetail>,
}

pub(crate) fn card_detail_value(
    tab: ReceiptsTab,
    label: &str,
    index: usize,
    cells: &[ReceiptCell],
    amount: Option<Decimal>,
) -> CardDetailValue {
    if let Some(ReceiptCell::InstrumentName { name, code }) = cells.get(index) {
        let trimmed = name.trim();
        let display = if trimmed.is_empty() {
            labels::MISSING.to_string()
        } else {
            trimmed.to_string()
        };
        let copy = code
            .as_deref()
            .map(crate::features::receipts::model::normalize_security_code)
            .filter(|code| !code.is_empty())
            .map_or_else(|| display.clone(), |code| format!("{display}({code})"));
        CardDetailValue::CopyName { display, copy }
    } else {
        let raw = cells
            .get(index)
            .map_or_default(|cell| cell.text().to_string());
        let (text, negative, positive, _) = amount_display(tab, label, &raw, amount);
        CardDetailValue::Text {
            negative,
            positive,
            is_profit: is_profit_label(tab, label),
            text,
        }
    }
}

// 見出し(銘柄コード・銘柄名・日付・口座)を除き、
// 役割のない列を表の列順で全部出す
pub(crate) fn card_row_data(
    tab: ReceiptsTab,
    cells: &[ReceiptCell],
    order: &[usize],
    fields: CardFields,
    amounts: (Decimal, Decimal, Decimal),
) -> CardRowData {
    let columns = tab.columns();
    let text = |index: usize| {
        cells
            .get(index)
            .map_or_default(|cell| cell.text().to_string())
    };
    CardRowData {
        name: card_detail_value(tab, columns[fields.name].header, fields.name, cells, None),
        // コード列を持つタブでは空コードも欠損値として見出しに出す
        code: fields
            .code
            .map(|index| crate::features::receipts::model::normalize_security_code(&text(index))),
        date: text(fields.date),
        account: text(fields.account),
        details: order
            .iter()
            .filter(|&&i| columns[i].card_role == CardRole::None)
            .map(|&i| CardDetail {
                label: columns[i].header.to_string(),
                value: card_detail_value(
                    tab,
                    columns[i].header,
                    i,
                    cells,
                    amount_for_label(columns[i].header, amounts),
                ),
            })
            .collect(),
    }
}

pub(crate) fn card_detail_view(value: &CardDetailValue) -> (AnyView, Option<String>) {
    match value {
        CardDetailValue::Text {
            text,
            negative,
            positive,
            is_profit,
        } => (
            view! {
                <Amount
                    kind=if *is_profit {
                        AmountKind::Delta
                    } else {
                        AmountKind::Plain
                    }
                    text=text.clone()
                    negative=*negative
                    positive=*positive
                />
            }
            .into_any(),
            Some(text.clone()),
        ),
        CardDetailValue::CopyName { display, copy } => {
            let copy_text = copy.clone();
            let aria_label = labels::copy_aria_label(copy);
            let display = display.clone();
            let copied = RwSignal::new(false);
            (
                view! {
                    <Button
                        variant=ButtonVariant::CopyName
                        class="group min-h-11 min-w-11 items-center"
                        aria_label=aria_label
                        on_click=move |_| {
                            let text = copy_text.clone();
                            leptos::task::spawn_local(async move {
                                if security_link::try_copy_to_clipboard(text).await {
                                    copied.set(true);
                                    gloo_timers::future::TimeoutFuture::new(2000).await;
                                    copied.set(false);
                                };
                            });
                        }
                    >
                        <span class="min-w-0 break-words">{move || display.clone()}</span>
                        {move || view! {
                            <security_link::CopyDonePopup show=copied.get() />
                        }}
                        <svg
                            xmlns="http://www.w3.org/2000/svg"
                            width="12"
                            height="12"
                            viewBox="0 0 24 24"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="2"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true"
                            class="copy-icon"
                        >
                            <rect x="9" y="9" width="13" height="13" rx="2" ry="2" />
                            <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
                        </svg>
                    </Button>
                }
                .into_any(),
                None,
            )
        }
    }
}

fn compact_value(details: &[CardDetail], label: &str) -> (String, bool, bool) {
    details
        .iter()
        .find(|detail| detail.label == label)
        .map_or_default(|detail| match &detail.value {
            CardDetailValue::Text {
                text,
                negative,
                positive,
                ..
            } => (text.clone(), *negative, *positive),
            CardDetailValue::CopyName { display, .. } => (display.clone(), false, false),
        })
}

fn detail_text(details: &[CardDetail], label: &str) -> (String, bool, bool, bool) {
    details
        .iter()
        .find(|detail| detail.label == label)
        .map_or_default(|detail| match &detail.value {
            CardDetailValue::Text {
                text,
                negative,
                positive,
                is_profit,
            } => (text.clone(), *negative, *positive, *is_profit),
            CardDetailValue::CopyName { display, .. } => (display.clone(), false, false, false),
        })
}

pub(crate) fn receipt_detail_cells(
    tab: ReceiptsTab,
    card: &CardRowData,
) -> (Vec<DetailCell>, Vec<DetailCell>) {
    let date_text = format::format_iso_date(&card.date.replace('/', "-"));
    let date_label = tab.date_label();
    if tab == ReceiptsTab::Dividend {
        let (qty, _, _, _) = detail_text(&card.details, labels::QUANTITY);
        let (per_share, _, _, _) = detail_text(&card.details, labels::PER_SHARE_DIVIDEND);
        let (gross, gross_neg, gross_pos, _) = detail_text(&card.details, labels::DIVIDEND_AMOUNT);
        let (tax, tax_neg, tax_pos, _) = detail_text(&card.details, labels::TAX);
        let (net, net_neg, net_pos, _) = detail_text(&card.details, labels::AFTER_TAX);
        let left = vec![
            DetailCell::plain(date_label.to_string(), date_text),
            DetailCell::plain(labels::QUANTITY.to_string(), qty),
            DetailCell::plain(labels::PER_SHARE_DIVIDEND.to_string(), per_share),
        ];
        let right = vec![
            DetailCell {
                label: labels::BEFORE_TAX.to_string(),
                value: gross,
                sub: None,
                sub_rate: None,
                sub_rate_negative: false,
                sub_rate_positive: false,
                negative: gross_neg,
                positive: gross_pos,
                bold: false,
                kind: AmountKind::Delta,
            },
            DetailCell {
                label: labels::TAX.to_string(),
                value: tax,
                sub: None,
                sub_rate: None,
                sub_rate_negative: false,
                sub_rate_positive: false,
                negative: tax_neg,
                positive: tax_pos,
                bold: false,
                kind: if tax_neg || tax_pos {
                    AmountKind::Delta
                } else {
                    AmountKind::Plain
                },
            },
            DetailCell::strong(
                labels::AFTER_TAX.to_string(),
                net,
                net_neg,
                net_pos,
                AmountKind::Delta,
            ),
        ];
        (left, right)
    } else {
        let amount_label = tab.amount_label().unwrap_or(labels::REDEMPTION_AMOUNT);
        let cost_label = if tab == ReceiptsTab::MutualFund {
            labels::AVERAGE_PRICE_PER_10K
        } else {
            labels::ACQUISITION_PRICE
        };
        let (qty, _, _, _) = detail_text(&card.details, labels::QUANTITY);
        let (amount, _, _, _) = detail_text(&card.details, amount_label);
        let (cost, _, _, _) = detail_text(&card.details, cost_label);
        let (pnl, pnl_neg, pnl_pos, _) = detail_text(&card.details, labels::REALIZED_PROFIT_LOSS);
        let (tax, tax_neg, tax_pos, _) = detail_text(&card.details, labels::TAX);
        let (net, net_neg, net_pos, _) = detail_text(&card.details, labels::AFTER_TAX);
        let left = vec![
            DetailCell::plain(date_label.to_string(), date_text),
            DetailCell::plain(labels::QUANTITY.to_string(), qty),
            DetailCell::plain(amount_label.to_string(), amount),
            DetailCell::plain(cost_label.to_string(), cost),
        ];
        let right = vec![
            DetailCell {
                label: labels::BEFORE_TAX.to_string(),
                value: pnl,
                sub: None,
                sub_rate: None,
                sub_rate_negative: false,
                sub_rate_positive: false,
                negative: pnl_neg,
                positive: pnl_pos,
                bold: false,
                kind: AmountKind::Delta,
            },
            DetailCell {
                label: labels::TAX.to_string(),
                value: tax,
                sub: None,
                sub_rate: None,
                sub_rate_negative: false,
                sub_rate_positive: false,
                negative: tax_neg,
                positive: tax_pos,
                bold: false,
                kind: if tax_neg || tax_pos {
                    AmountKind::Delta
                } else {
                    AmountKind::Plain
                },
            },
            DetailCell::strong(
                labels::AFTER_TAX.to_string(),
                net,
                net_neg,
                net_pos,
                AmountKind::Delta,
            ),
        ];
        (left, right)
    }
}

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
    let (hero_value, hero_negative, hero_positive) = compact_value(&details, labels::AFTER_TAX);
    let hero_is_profit = is_profit_label(tab, labels::AFTER_TAX);
    let hero_kind = if hero_is_profit {
        AmountKind::Delta
    } else {
        AmountKind::Plain
    };
    let name_text = match &name {
        CardDetailValue::Text { text, .. } => text.clone(),
        CardDetailValue::CopyName { display, .. } => display.clone(),
    };
    let row_name = name_text.clone();
    let sheet_title = name_text.clone();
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
    let (dialog_left, dialog_right) = receipt_detail_cells(tab, &dialog_card);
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
                            negative=hero_negative
                            positive=hero_positive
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

/// 月・日見出しの右に出す合計。行の主役・帯と同じ税引後の合計を使う
pub(crate) fn group_headline_value<'a>(summary: &'a [(&'static str, String)]) -> &'a str {
    summary
        .iter()
        .find(|(label, _)| *label == labels::AFTER_TAX)
        .map(|(_, value)| value.as_str())
        .or_else(|| summary.last().map(|(_, value)| value.as_str()))
        .unwrap_or("")
}

/// 月見出しの合計。集計が無い単発の日はその行の税引後を使う
pub(crate) fn single_row_headline(cards: &[CardRowData]) -> Vec<(&'static str, String)> {
    let [card] = cards else {
        return Vec::new();
    };
    let (text, _, _) = compact_value(&card.details, labels::AFTER_TAX);
    if text.is_empty() {
        Vec::new()
    } else {
        vec![(labels::AFTER_TAX, text)]
    }
}

/// 月見出しの右に出す小計の表示。金額は符号付きにし、配当金・実現損益は
/// Delta の種別で出す(行の主役・帯と同じ税引後の合計を使う)
pub(crate) fn group_headline_summary(
    tab: ReceiptsTab,
    summary: &[(&'static str, String)],
    values: &[Decimal],
) -> Option<GroupSummary> {
    let raw = group_headline_value(summary);
    if raw.is_empty() {
        return None;
    }
    let amount = summary
        .iter()
        .position(|(label, _)| *label == labels::AFTER_TAX)
        .and_then(|index| values.get(index).copied())
        .or_else(|| values.last().copied())
        .map(round_for_summary_display);
    let (text, negative, positive) = amount.map_or_else(
        || {
            (
                if is_positive_text(raw) && !raw.trim_start().starts_with('+') {
                    format!("+{raw}")
                } else {
                    raw.to_string()
                },
                is_negative_labeled_value(tab, labels::AFTER_TAX, raw),
                is_positive_labeled_value(tab, labels::AFTER_TAX, raw),
            )
        },
        |value| {
            (
                if is_positive_amount(value) && !raw.trim_start().starts_with('+') {
                    format!("+{raw}")
                } else {
                    raw.to_string()
                },
                is_negative_amount_for_label(tab, labels::AFTER_TAX, value),
                is_positive_amount_for_label(tab, labels::AFTER_TAX, value),
            )
        },
    );
    let label = tab.headline_label();
    Some(GroupSummary {
        label: label.to_string(),
        value: text,
        kind: if is_profit_label(tab, labels::AFTER_TAX) {
            AmountKind::Delta
        } else {
            AmountKind::Plain
        },
        negative,
        positive,
    })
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
    // 単発の日は集計が無いのでその行の税引後を見出しに出す
    let single = summary.is_empty();
    let values: Vec<Decimal> = if single { Vec::new() } else { summary_values };
    let summary: Vec<(&'static str, String)> = if single {
        single_row_headline(&cards)
    } else {
        summary
    };
    let headline = group_headline_summary(tab, &summary, &values);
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

#[component]
fn ReceiptItemCard(card: CardRowData) -> impl IntoView {
    let CardRowData {
        name,
        code,
        date,
        account,
        details,
        ..
    } = card;
    let (name_view, name_title) = card_detail_view(&name);
    view! {
        <Card variant=CardVariant::Item class="border-l-4 border-l-accent" testid="receipt-card">
            <ReceiptItemHead>
                <ReceiptItemTitleRow>
                    {code.map(|code| {
                        view! {
                            <CodeBadge flush=true testid="receipt-card-code">
                                <SecurityCodeLink
                                    value=code
                                    class="min-h-11 min-w-11 items-center justify-center no-underline hover:underline".to_string()
                                />
                            </CodeBadge>
                        }
                    })}
                    <ReceiptItemTitleName title=name_title>
                        {name_view}
                    </ReceiptItemTitleName>
                </ReceiptItemTitleRow>
                <ReceiptItemMeta>
                    <span class="shrink-0">{date}</span>
                    {(!account.is_empty()).then(|| view! { <AccountBadge label=account /> })}
                </ReceiptItemMeta>
            </ReceiptItemHead>
            <ReceiptItemDetails>
                {details
                    .iter()
                    .map(|detail| {
                        let (content, _) = card_detail_view(&detail.value);
                        view! {
                            <StatRow label=detail.label.clone() numeric=true>
                                {content}
                            </StatRow>
                        }
                    })
                    .collect_view()}
            </ReceiptItemDetails>
        </Card>
    }
}

#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub(crate) fn MobileCardGroup(
    tab: ReceiptsTab,
    label: String,
    count: usize,
    summary: Vec<(&'static str, String)>,
    summary_values: Vec<Decimal>,
    cards: Vec<CardRowData>,
    id_prefix: String,
    expanded_key: String,
    expanded_ids: RwSignal<HashSet<String>>,
) -> impl IntoView {
    let expanded_id = expanded_key;
    let toggle_id = expanded_id.clone();
    let expanded = Memo::new(move |_| expanded_ids.with(|set| set.contains(&expanded_id)));
    let button_id = format!("{id_prefix}-group-button");
    let details_id = format!("{id_prefix}-group-details");
    let card_list = view! {
        <ReceiptMobileGroupList>
            {cards
                .into_iter()
                .map(|card| view! { <ReceiptItemCard card=card /> })
                .collect_view()}
        </ReceiptMobileGroupList>
    };
    if summary.is_empty() {
        return view! {
            <section data-testid="receipt-card-group">
                <Card variant=CardVariant::GroupLabel>
                    <ReceiptGroupLabel>{label}</ReceiptGroupLabel>
                    <ReceiptGroupCount text=labels::count(count) />
                </Card>
                {card_list}
            </section>
        }
        .into_any();
    }
    let (_, primary_raw) = summary.last().cloned().unwrap_or_default();
    let primary_amount = summary_values
        .last()
        .copied()
        .map(round_for_summary_display);
    let primary_label: &'static str = tab.headline_label();
    let (primary_negative, primary_positive, primary_value, primary_kind) = primary_amount
        .map_or_else(
            || {
                (
                    is_negative_labeled_value(tab, primary_label, &primary_raw),
                    is_positive_labeled_value(tab, primary_label, &primary_raw),
                    signed_text_for_profit(tab, primary_label, &primary_raw),
                    amount_kind_for_label(tab, primary_label, &primary_raw),
                )
            },
            |amount| {
                (
                    is_negative_amount_for_label(tab, primary_label, amount),
                    is_positive_amount_for_label(tab, primary_label, amount),
                    signed_text_for_profit_amount(tab, primary_label, &primary_raw, amount),
                    amount_kind_for_label_amount(tab, primary_label, amount),
                )
            },
        );
    let aria_label = format!(
        "{} {} {} {}",
        label,
        labels::count(count),
        primary_label,
        primary_value
    );
    view! {
        <section data-testid="receipt-card-group">
            <Card variant=CardVariant::Group>
                <DisclosureToggle
                    id=button_id.clone()
                    style=DisclosureStyle::GroupCard
                    expanded=Signal::derive(move || expanded.get())
                    controls=details_id.clone()
                    aria_label=aria_label
                    on_toggle=move || {
                        expanded_ids.update(|set| {
                            if !set.remove(&toggle_id) {
                                set.insert(toggle_id.clone());
                            }
                        });
                    }
                >
                    <ReceiptGroupHeadLabel>
                        {label}
                        <ReceiptGroupCount text=labels::count(count) />
                    </ReceiptGroupHeadLabel>
                    <ReceiptGroupSummaryMeta>
                        <span class="text-cell text-text-muted">{primary_label}</span>
                        <ReceiptGroupSummaryValue
                            kind=primary_kind
                            text=primary_value.clone()
                            negative=primary_negative
                            positive=primary_positive
                        />
                        <ChevronIcon
                            expanded=Signal::derive(move || expanded.get())
                            class="h-4 w-4 shrink-0 self-center text-text-muted"
                        />
                    </ReceiptGroupSummaryMeta>
                </DisclosureToggle>
                <ReceiptGroupDetails
                    id=details_id
                    labelledby=button_id
                    expanded=expanded
                >
                    {move || {
                        let summary = summary.clone();
                        let summary_values = summary_values.clone();
                        expanded
                            .get()
                            .then(|| {
                                view! {
                                    <ReceiptGroupBreakdown>
                                        {summary
                                            .iter()
                                            .enumerate()
                                            .map(|(index, (label, value))| {
                                                let amount = summary_values
                                                    .get(index)
                                                    .copied()
                                                    .map(round_for_summary_display);
                                                let (negative, positive, text, kind) =
                                                    amount.map_or_else(
                                                        || {
                                                            (
                                                                is_negative_labeled_value(
                                                                    tab, label, value,
                                                                ),
                                                                is_positive_labeled_value(
                                                                    tab, label, value,
                                                                ),
                                                                signed_text_for_profit(
                                                                    tab, label, value,
                                                                ),
                                                                amount_kind_for_label(
                                                                    tab, label, value,
                                                                ),
                                                            )
                                                        },
                                                        |amount| {
                                                            (
                                                                is_negative_amount_for_label(
                                                                    tab, label, amount,
                                                                ),
                                                                is_positive_amount_for_label(
                                                                    tab, label, amount,
                                                                ),
                                                                signed_text_for_profit_amount(
                                                                    tab, label, value, amount,
                                                                ),
                                                                amount_kind_for_label_amount(
                                                                    tab, label, amount,
                                                                ),
                                                            )
                                                        },
                                                    );
                                                view! {
                                                    <StatRow
                                                        label=label.to_string()
                                                        numeric=true
                                                    >
                                                        <Amount
                                                            kind=kind
                                                            text=text
                                                            negative=negative
                                                            positive=positive
                                                        />
                                                    </StatRow>
                                                }
                                            })
                                            .collect_view()}
                                    </ReceiptGroupBreakdown>
                                }
                            })
                    }}
                </ReceiptGroupDetails>
            </Card>
            {card_list}
        </section>
    }
    .into_any()
}
