use crate::features::asset_balance::{self, ListSort};
use crate::features::performance::{Column, Row, SecurityKey};
use crate::ui::amount::{Amount, AmountKind};
use crate::ui::asset_balance::AssetFilteredEmpty;
use crate::ui::detail_dialog::{DetailCell, DetailDialog};
use crate::ui::labels;
use crate::ui::list_row::ListRowButton;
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

fn detail(row: Row, open: RwSignal<Option<SecurityKey>>) -> impl IntoView {
    let pnl = row.pnl;
    let value = asset_balance::format_row_valuation_amount;
    let item = |prefix, label, amount| DetailCell {
        prefix,
        ..DetailCell::plain(label, value(amount))
    };
    let left = vec![
        item(
            labels::SUBTRACT_PREFIX,
            labels::PURCHASE_AMOUNT,
            pnl.purchase,
        ),
        item(labels::ADD_PREFIX, labels::RECEIVED_SALES, Some(pnl.sales)),
        item(
            labels::ADD_PREFIX,
            labels::RECEIVED_DIVIDEND_AFTER_TAX,
            Some(pnl.dividends),
        ),
        DetailCell {
            note: row.price_date().map(|date| labels::price_as_of(Some(date))),
            ..item(labels::ADD_PREFIX, labels::MARKET_VALUE, pnl.market)
        },
    ];
    let right = vec![
        DetailCell::delta(
            labels::PERFORMANCE_TOTAL,
            (
                asset_balance::format_signed_row_valuation_amount(pnl.total()),
                asset_balance::valuation_tone(pnl.total()),
            ),
        )
        .strong(),
    ];
    let code = row.code.unwrap_or_default();
    let link = if row.key.domestic {
        code.clone()
    } else {
        String::new()
    };
    view! {
        <DetailDialog name=row.name code=code link_code=link stacked=true
            left=left right=right on_close=move || open.set(None) />
    }
}

fn mobile(
    row: Row,
    as_of: Option<&str>,
    remember: Callback<()>,
    open: RwSignal<Option<SecurityKey>>,
) -> impl IntoView + use<> {
    let note = if row.held {
        labels::price_as_of(row.price_date().filter(|&date| Some(date) != as_of))
    } else if row.pnl.purchase.is_some() {
        labels::SOLD.to_string()
    } else {
        labels::DIVIDENDS_ONLY.to_string()
    };
    let primary = view! { <span class="text-cell font-normal text-text-muted">{note}</span> };
    let meta = view! {
        <span class="text-body">{labels::PURCHASE_AMOUNT}" "
            <span class="text-text-soft">{amount(row.pnl.purchase)}</span>
        </span>
    };
    let secondary = view! {
        <span class="sr-only">{labels::PERFORMANCE_TOTAL}</span>
        <span class="text-summary-primary-compact font-bold text-text-deep">{delta(row.pnl.total())}</span>
    };
    view! {
        <li class="list-row-item">
            <ListRowButton name=row.name primary=primary meta=meta secondary=secondary
                on_click=move |_| {
                    remember.run(());
                    open.set(Some(row.key.clone()));
                } />
        </li>
    }
}

#[component]
pub(crate) fn PerformanceTable(
    all: Memo<Vec<Row>>,
    rows: Memo<Vec<Row>>,
    price_as_of: Memo<Option<String>>,
    sort: ListSort<Column>,
    clear: Callback<()>,
    remember: Callback<()>,
) -> impl IntoView {
    let empty = Memo::new(move |_| rows.with(Vec::is_empty));
    let open = RwSignal::new(None);
    let opened_row = Memo::new(move |_| {
        let key = open.get()?;
        all.with(|rows| rows.iter().find(|row| row.key == key).cloned())
    });
    view! {
        <Show when=move || !empty.get() fallback=move || view! {
            <AssetFilteredEmpty title=labels::RECEIPT_NO_MATCH_TITLE on_clear=move || clear.run(()) />
        }>
            <div class="asset-list-surface" data-testid="performance-rows">
                <table class="asset-table max-lg:hidden">
                    <thead><tr>
                        {Column::ALL.map(|key| {
                            let class = if matches!(key, Column::Code | Column::Name) { "col-text" } else { "col-num" };
                            asset_balance::column_header(key.table_label(), None, None, key, sort.key, sort.order, class)
                        }).collect_view()}
                    </tr></thead>
                    <tbody>{move || rows.get().into_iter().map(desktop).collect_view()}</tbody>
                    <tfoot>{move || all.with(|rows| sizing_row(rows))}</tfoot>
                </table>
                <ul class="compact-list lg:hidden">{move || price_as_of.with(|date| rows.get().into_iter().map(|row| mobile(row, date.as_deref(), remember, open)).collect_view())}</ul>
            </div>
        </Show>
        {move || opened_row.get().map(|row| detail(row, open))}
    }
}
