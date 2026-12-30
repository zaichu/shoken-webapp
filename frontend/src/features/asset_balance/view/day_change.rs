use crate::features::asset_balance::format as balance_format;
use crate::ui::amount::{AmountKind, CopyAmount};
use crate::ui::asset_balance::DayChangeNote;
use crate::ui::format;
use crate::ui::labels;
use leptos::prelude::*;
use rust_decimal::Decimal;

/// 前日比の列セル。単位あたり(株は1株・投信は基準価額)の円マーク付き金額で、
/// 前日終値がない行は「—」。基準日が他の行と違うときだけ横に日付を小さく出す
pub(crate) fn day_change_cell(change: Option<Decimal>, date: Option<String>) -> impl IntoView {
    let tone = balance_format::valuation_tone(change);
    let text = balance_format::format_signed_row_valuation_amount(change);
    let date_text = date.map(|date| format::format_price_date(&date));
    view! {
        <CopyAmount row=true label=labels::DAY_CHANGE yen=change.map(shared::price::yen)
            kind=AmountKind::Delta
            text=text
            tone=tone
            class="font-bold"
        />
        {date_text.map(|date| {
            view! { <DayChangeNote text=format!("({date})") /> }
        })}
    }
}

/// 「更新待ち」の前日比セル。最新の基準価額の日の変動でない値を見せないため、
/// 「—」と小さく理由を出す(理由の詳細はセルの title)
pub(crate) fn pending_day_change_cell() -> impl IntoView {
    view! {
        <span class="font-bold tabular-nums whitespace-nowrap text-text-soft">{labels::MISSING}</span>
        <DayChangeNote text=labels::PENDING_UPDATE.to_string() />
    }
}
