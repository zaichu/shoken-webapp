use crate::features::asset_balance::{self, ListSort, SortTarget};
use crate::features::performance::{Column, Row};
use crate::ui::amount::{Amount, AmountKind};
use crate::ui::asset_balance::AssetFilteredEmpty;
use crate::ui::labels;
use crate::ui::list_row::ListRow;
use crate::ui::security_link::TableNameLink;
use leptos::prelude::*;
use rust_decimal::Decimal;

pub(super) fn delta(value: Option<Decimal>) -> impl IntoView {
    view! { <Amount kind=AmountKind::Delta text=asset_balance::format_signed_row_valuation_amount(value) /> }
}

fn amount(value: Option<Decimal>) -> impl IntoView {
    view! { <Amount text=asset_balance::format_row_valuation_amount(value) /> }
}

pub(super) fn price_date_cell(date: Option<&str>) -> impl IntoView + use<> {
    let text = date.map_or_else(
        || labels::MISSING.to_string(),
        shared::format::format_price_date,
    );
    view! { <td class="col-num">{text}</td> }
}

// 全件の各列で最長の値を表の自動レイアウトに含め、絞り込み後も列幅を保つ。
fn sizing_row(rows: &[Row]) -> impl IntoView + use<> {
    let code = rows
        .iter()
        .filter_map(|r| r.code.as_deref())
        .max_by_key(|s| s.len())
        .map(str::to_owned);
    let date = rows
        .iter()
        .filter_map(Row::price_date)
        .map(shared::format::format_price_date)
        .max_by_key(String::len);
    let widest =
        |value: fn(&Row) -> Option<Decimal>| rows.iter().filter_map(value).max_by_key(Decimal::abs);
    view! {
        <tr class="collapse" aria-hidden="true">
            <td class="col-text">{code}</td>
            <td></td>
            <td class="col-num">{amount(widest(|r| r.pnl.purchase))}</td>
            <td class="col-num">{amount(widest(|r| Some(r.pnl.sales)))}</td>
            <td class="col-num">{amount(widest(|r| Some(r.pnl.dividends)))}</td>
            <td class="col-num">{date}</td>
            <td class="col-num">{amount(widest(|r| r.pnl.market))}</td>
            <td class="col-num font-bold">{delta(widest(|r| r.pnl.total()))}</td>
        </tr>
    }
}

fn desktop(row: Row) -> impl IntoView {
    let date = price_date_cell(row.price_date());
    let link = row.href.is_some();
    view! {
        <tr class:relative=link class:performance-link=link>
            <td class="col-text">{row.code.unwrap_or_else(|| labels::MISSING.to_string())}</td>
            <td class="col-text asset-name-cell" title=row.name.clone()>
                <TableNameLink href=row.href name=row.name.clone() />
            </td>
            <td class="col-num">{amount(row.pnl.purchase)}</td>
            <td class="col-num">{amount(Some(row.pnl.sales))}</td>
            <td class="col-num">{amount(Some(row.pnl.dividends))}</td>
            {date}
            <td class="col-num">{amount(row.pnl.market)}</td>
            <td class="col-num font-bold">{delta(row.pnl.total())}</td>
        </tr>
    }
}

fn mobile(row: Row, as_of: Option<&str>) -> impl IntoView + use<> {
    let date = row.price_date().filter(|&d| Some(d) != as_of);
    let values = [
        (labels::PURCHASE_SHORT, row.pnl.purchase, None),
        (labels::SALES_SHORT, Some(row.pnl.sales), None),
        (labels::DIVIDENDS, Some(row.pnl.dividends), None),
        (labels::MARKET_VALUE, row.pnl.market, date),
    ];
    let meta = view! {
        <span class="grid grid-cols-2 gap-x-3 gap-y-0.5">
            {values.map(|(label, value, date)| {
                let note = labels::price_as_of(date);
                view! {
                    <span class="flex flex-wrap items-baseline gap-x-1">
                        <span>{label}</span>
                        <span class="ml-auto text-right text-text-soft">
                            {amount(value)}
                            {(!note.is_empty()).then(|| view! { <span class="block text-cell text-text-muted">{note}</span> })}
                        </span>
                    </span>
                }
            }).collect_view()}
        </span>
    };
    let primary = view! {
        <span class="sr-only">{labels::PERFORMANCE_TOTAL}</span>
        {delta(row.pnl.total())}
    };
    let body = view! { <ListRow name=row.name primary=primary meta=meta secondary=() /> };
    view! {
        <li class="list-row-item">
            {if let Some(href) = row.href {
                view! { <a class="list-row-action py-2" href=href>{body}</a> }.into_any()
            } else {
                view! { <div class="list-row-action-static py-2">{body}</div> }.into_any()
            }}
        </li>
    }
}

#[component]
pub(crate) fn PerformanceTable(
    all: StoredValue<Vec<Row>>,
    rows: Memo<Vec<Row>>,
    price_as_of: Memo<Option<String>>,
    sort: ListSort<Column>,
    clear: Callback<()>,
) -> impl IntoView {
    let empty = Memo::new(move |_| rows.with(Vec::is_empty));
    view! {
        <Show when=move || !empty.get() fallback=move || view! {
            <AssetFilteredEmpty title=labels::RECEIPT_NO_MATCH_TITLE on_clear=move || clear.run(()) />
        }>
            <div class="asset-list-surface" data-testid="performance-rows">
                <table class="asset-table max-lg:hidden">
                    <thead><tr>
                        {Column::ALL.map(|key| {
                            let class = if matches!(key, Column::Code | Column::Name) { "col-text" } else { "col-num" };
                            asset_balance::column_header(key.label(), None, None, key, sort.key, sort.order, class)
                        }).collect_view()}
                    </tr></thead>
                    <tbody>{move || rows.get().into_iter().map(desktop).collect_view()}</tbody>
                    <tfoot>{all.with_value(|rows| sizing_row(rows))}</tfoot>
                </table>
                <ul class="lg:hidden">{move || price_as_of.with(|date| rows.get().into_iter().map(|row| mobile(row, date.as_deref())).collect_view())}</ul>
            </div>
        </Show>
    }
}
