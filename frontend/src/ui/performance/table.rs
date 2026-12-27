use super::{PriceDecimals, RowCheckbox};
use crate::features::asset_balance::{self, AssetKind, DetailRow};
use crate::features::performance::{Column, ListView, Row, RowKey};
use crate::ui::amount::Amount;
use crate::ui::badge::AccountBadge;
use crate::ui::labels;
use crate::ui::security_link::TableNameLink;
use leptos::prelude::*;

fn columns(kind: AssetKind) -> impl Iterator<Item = Column> {
    Column::ALL
        .into_iter()
        .filter(move |column| *column != Column::Code || kind != AssetKind::Fund)
}

const fn column_class(column: Column) -> &'static str {
    match column {
        Column::Name => "col-text performance-name",
        Column::Code | Column::Account => "col-text",
        _ => "col-num",
    }
}

/// 絞り込みで出る値は変わる。どう絞っても列の幅が動かないよう、全件で一番長い値を見えない行に置く
fn sizing_rows(kind: AssetKind, rows: &[Row]) -> impl IntoView + use<> {
    let decimals = PriceDecimals::of(rows);
    let longest = |text: &dyn Fn(&Row) -> String| {
        rows.iter()
            .map(text)
            .max_by_key(|text| text.chars().count())
            .unwrap_or_default()
    };
    let cells = self::columns(kind)
        .filter(|column| *column != Column::Name)
        .map(|column| {
            let text = match column {
                Column::Code => longest(&|row| row.code.clone().unwrap_or_default()),
                Column::Name => String::new(),
                Column::Account => longest(&|row| row.account.clone()),
                Column::Quantity => longest(&super::quantity),
                Column::Price => longest(&|row| super::price(row, decimals)),
                Column::PriceDate => longest(&self::price_date),
                Column::Unrealized => longest(&|row| super::signed(row.unrealized)),
                Column::Realized => longest(&|row| super::signed(row.realized)),
                Column::Dividends => longest(&|row| super::signed(Some(row.dividends))),
                Column::Total => longest(&|row| super::signed(row.total)),
            };
            (column, text)
        });
    let mut cells: Vec<_> = cells
        .map(|(column, text)| {
            let content = match column {
                Column::Account => view! { <AccountBadge label=text /> }.into_any(),
                Column::Total => view! { <Amount text=text class="font-bold".to_string() />{asset_balance::detail_mark()} }.into_any(),
                Column::Unrealized | Column::Realized | Column::Dividends => {
                    view! { <Amount text=text class="font-bold".to_string() /> }.into_any()
                }
                _ => text.into_any(),
            };
            view! { <td class=self::column_class(column)>{content}</td> }.into_any()
        })
        .collect();
    let name_at = usize::from(kind != AssetKind::Fund);
    cells.insert(name_at, view! { <td></td> }.into_any());
    view! { <tr><td></td>{cells}</tr> }
}

fn price_date(row: &Row) -> String {
    row.price_date().map_or_else(
        || labels::MISSING.to_owned(),
        shared::format::format_price_date,
    )
}

fn desktop_row(
    kind: AssetKind,
    row: Row,
    decimals: PriceDecimals,
    view: ListView,
    open: RwSignal<Option<RowKey>>,
) -> impl IntoView {
    let key = row.key.clone();
    let picked = row.key.clone();
    let selected = view.selected;
    let reason = row.missing_reason();
    view! {
        <DetailRow
            on_open=move || open.set(Some(key.clone()))
            picked=Signal::derive(move || selected.with(|keys| keys.contains(&picked)))
        >
            <td class="col-text performance-check">
                <label><RowCheckbox row=row.clone() selected=selected /></label>
            </td>
            {(kind != AssetKind::Fund).then(|| view! {
                <td class="col-text">{row.code.clone().unwrap_or_else(|| labels::MISSING.to_owned())}</td>
            })}
            <td class="col-text asset-name-cell" title=row.name.clone()>
                <TableNameLink href=row.href() name=row.name.clone() />
                {reason.map(|reason| view! { <span class="performance-reason">{reason}</span> })}
            </td>
            <td class="col-text"><AccountBadge label=row.account.clone() /></td>
            <td class="col-num">{super::quantity(&row)}</td>
            <td class="col-num">{super::price(&row, decimals)}</td>
            <td class="col-num">{self::price_date(&row)}</td>
            <td class="col-num">{super::delta(row.unrealized)}</td>
            <td class="col-num">{super::delta(row.realized)}</td>
            <td class="col-num">{super::delta(Some(row.dividends))}</td>
            <td class="col-num">{super::delta(row.total)}{asset_balance::detail_mark()}</td>
        </DetailRow>
    }
}

pub(super) fn table(
    kind: AssetKind,
    all: Memo<Vec<Row>>,
    rows: Memo<Vec<Row>>,
    view: ListView,
    open: RwSignal<Option<RowKey>>,
) -> impl IntoView {
    let decimals = Memo::new(move |_| all.with(|rows| PriceDecimals::of(rows)));
    view! {
        <table class="asset-table performance-table max-lg:hidden">
            <thead><tr>
                <th scope="col"><span class="sr-only">{labels::SELECT_HOLDING}</span></th>
                {self::columns(kind)
                    .map(|column| {
                        let (label, sub) = column.heading(kind);
                        let sub = (!sub.is_empty()).then_some(sub);
                        asset_balance::column_header(
                            label, sub, None, column, view.sort.key, view.sort.order, self::column_class(column),
                        )
                    })
                    .collect_view()}
            </tr></thead>
            <tbody>
                {move || rows.get()
                    .into_iter()
                    .map(|row| self::desktop_row(kind, row, decimals.get(), view, open))
                    .collect_view()}
            </tbody>
            <tfoot aria-hidden="true">{move || all.with(|rows| self::sizing_rows(kind, rows))}</tfoot>
        </table>
    }
}
