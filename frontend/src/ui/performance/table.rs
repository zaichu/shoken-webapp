use crate::features::asset_balance::{self, ListSort, SortTarget};
use crate::features::performance::{Column, Pnl, Row};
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

fn desktop(row: Row) -> impl IntoView {
    let link = row.href.is_some();
    view! {
        <tr class:relative=link class:performance-link=link>
            <td class="col-text">{row.code.unwrap_or_else(|| labels::MISSING.to_string())}</td>
            <td class="col-text asset-name-cell" title=row.name.clone()>
                <TableNameLink href=row.href name=row.name.clone() />
            </td>
            <td class="col-num">{delta(Some(row.pnl.dividends))}</td>
            <td class="col-num">{delta(Some(row.pnl.sales))}</td>
            <td class="col-num">{delta(row.pnl.sale_now)}</td>
            <td class="col-num font-bold">{delta(row.pnl.total)}</td>
        </tr>
    }
}

fn breakdown(pnl: Pnl) -> impl IntoView {
    [
        (labels::DIVIDENDS, Some(pnl.dividends)),
        (labels::SALES, Some(pnl.sales)),
        (labels::SALE_NOW, pnl.sale_now),
    ]
    .into_iter()
    .filter(|(_, v)| *v != Some(Decimal::ZERO))
    .enumerate()
    .map(|(index, (label, value))| {
        view! {
            <span class="inline-block">
                {(index > 0).then_some(labels::TAG_SEPARATOR)}{label}" "{delta(value)}
            </span>
        }
    })
    .collect_view()
}

fn mobile(row: Row) -> impl IntoView {
    let body = view! {
        <ListRow name=row.name primary=delta(row.pnl.total) meta=breakdown(row.pnl) secondary=() />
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
                </table>
                <ul class="lg:hidden">{move || rows.get().into_iter().map(mobile).collect_view()}</ul>
            </div>
        </Show>
    }
}
