use super::RowCheckbox;
use crate::features::asset_balance::{self, AssetKind};
use crate::features::performance::{Row, RowKey, Totals};
use crate::ui::badge::AccountBadge;
use crate::ui::labels;
use crate::ui::list_row::ListRowButtonWithItems;
use crate::ui::total_row::ListTotal;
use leptos::prelude::*;
use std::collections::HashSet;

fn card(
    kind: AssetKind,
    row: Row,
    selected: RwSignal<HashSet<RowKey>>,
    open: RwSignal<Option<RowKey>>,
) -> impl IntoView {
    let picked = row.key.clone();
    let items = super::breakdown(kind, row.unrealized, row.realized, row.dividends);
    let has_quantity = row.quantity().is_some();
    let meta = view! {
        {row.code.clone().map(|code| view! { {code}" · " })}
        <AccountBadge label=row.account.clone() />
        {has_quantity.then(|| view! { " · "{super::quantity(&row)} })}
        {row.missing_reason().map(|reason| view! { " · "{reason} })}
    };
    let primary = view! {
        <span class="sr-only">{labels::PERFORMANCE_TOTAL}</span>
        {super::delta(row.total)}
    };
    let key = row.key.clone();
    view! {
        <li class="list-row-item performance-card" class:row-picked=move || selected.with(|keys| keys.contains(&picked))>
            <label class="performance-card-check"><RowCheckbox row=row.clone() selected=selected /></label>
            <ListRowButtonWithItems
                name=row.name
                primary=primary
                meta=meta
                items=items
                on_click=move |_| open.set(Some(key.clone()))
            />
        </li>
    }
}

pub(super) fn cards(
    kind: AssetKind,
    rows: Memo<Vec<Row>>,
    totals: Memo<Totals>,
    selected: RwSignal<HashSet<RowKey>>,
    open: RwSignal<Option<RowKey>>,
) -> impl IntoView {
    view! {
        <div class="performance-cards lg:hidden">
            {move || totals.with(|totals| {
                let note = if totals.excluded > 0 {
                    labels::total_excluding(totals.excluded)
                } else {
                    String::new()
                };
                view! {
                    <ListTotal
                        count=totals.count
                        name=labels::PERFORMANCE_TOTAL
                        value=super::signed(totals.total)
                        tone=asset_balance::valuation_tone(totals.total)
                        note=note
                        items=super::breakdown(kind, totals.unrealized, totals.realized, totals.dividends)
                    />
                }
            })}
            <ul class="compact-list">
                {move || rows.get().into_iter().map(|row| self::card(kind, row, selected, open)).collect_view()}
            </ul>
        </div>
    }
}
