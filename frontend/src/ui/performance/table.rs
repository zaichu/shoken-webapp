use crate::features::asset_balance::{self, ListSort, SortTarget};
use crate::features::performance::{Column, Row};
use crate::ui::amount::{Amount, AmountKind};
use crate::ui::asset_balance::AssetFilteredEmpty;
use crate::ui::labels;
use crate::ui::security_link::TableNameLink;
use leptos::prelude::*;
use rust_decimal::Decimal;

pub(super) fn delta(value: Option<Decimal>) -> impl IntoView {
    view! { <Amount kind=AmountKind::Delta text=asset_balance::format_signed_row_valuation_amount(value) /> }
}

fn amount(value: Option<Decimal>) -> impl IntoView {
    view! { <Amount text=asset_balance::format_row_valuation_amount(value) /> }
}

pub(super) fn price_note(date: Option<&str>, as_of: Option<&str>) -> impl IntoView + use<> {
    date.filter(|&d| Some(d) != as_of).map(|d| {
        view! { <span class="mr-2 text-label text-text-muted">{labels::price_as_of(Some(d))}</span> }
    })
}

fn desktop(row: Row, as_of: Option<&str>) -> impl IntoView + use<> {
    let date = row.pnl.market.and(row.price_as_of.as_deref());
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
            <td class="col-num">
                {price_note(date, as_of)}
                {amount(row.pnl.market)}
            </td>
            <td class="col-num font-bold">{delta(row.pnl.total())}</td>
        </tr>
    }
}

fn mobile(row: Row, as_of: Option<&str>) -> impl IntoView + use<> {
    let date = row
        .pnl
        .market
        .and(row.price_as_of.as_deref())
        .filter(|&d| Some(d) != as_of);
    let values = [
        (labels::PURCHASE_SHORT, row.pnl.purchase, None),
        (labels::SALES_SHORT, Some(row.pnl.sales), None),
        (labels::DIVIDENDS, Some(row.pnl.dividends), None),
        (labels::MARKET_VALUE, row.pnl.market, date),
    ];
    let body = view! {
        <div class="list-row">
            <span class="list-row-name">{row.name}</span>
            <dl class="grid grid-cols-2 gap-x-4 gap-y-0.5 text-label">
                {values.map(|(label, value, date)| {
                    let note = labels::price_as_of(date);
                    view! {
                        <div class="flex flex-wrap items-baseline gap-x-1">
                            <dt class="text-text-muted">{label}</dt>
                            <dd class="ml-auto text-right">
                                {amount(value)}
                                {(!note.is_empty()).then(|| view! { <span class="block text-cell text-text-muted">{note}</span> })}
                            </dd>
                        </div>
                    }
                }).collect_view()}
                <div class="col-span-2 flex items-baseline justify-end gap-3">
                    <dt class="text-text-muted">{labels::PERFORMANCE_TOTAL}</dt>
                    <dd class="list-row-primary">{delta(row.pnl.total())}</dd>
                </div>
            </dl>
        </div>
    };
    view! {
        <li class="list-row-item">
            {if let Some(href) = row.href {
                view! { <a class="list-row-action" href=href>{body}</a> }.into_any()
            } else {
                view! { <div class="list-row-action-static">{body}</div> }.into_any()
            }}
        </li>
    }
}

#[component]
pub(crate) fn PerformanceTable(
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
                    <tbody>{move || price_as_of.with(|date| rows.get().into_iter().map(|row| desktop(row, date.as_deref())).collect_view())}</tbody>
                </table>
                <ul class="lg:hidden">{move || price_as_of.with(|date| rows.get().into_iter().map(|row| mobile(row, date.as_deref())).collect_view())}</ul>
            </div>
        </Show>
    }
}
