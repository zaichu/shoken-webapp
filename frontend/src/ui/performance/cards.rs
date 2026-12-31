use crate::features::asset_balance::AssetKind;
use crate::features::performance::{ListView, Row, RowKey};
use crate::ui::badge::AccountBadge;
use crate::ui::list_row::{self, ListRowButtonWithItems};
use leptos::prelude::*;

pub(super) fn cards(
    kind: AssetKind,
    rows: Memo<Vec<(Row, RwSignal<bool>)>>,
    view: ListView,
    open: RwSignal<Option<RowKey>>,
    total_label: Memo<&'static str>,
) -> impl IntoView {
    let card = move |(row, picked): (Row, RwSignal<bool>), longest: &mut usize| {
        let mut items = super::breakdown(
            kind,
            row.unrealized,
            (crate::ui::labels::REALIZED_PROFIT_LOSS, row.realized),
            row.dividends,
            (total_label.get(), row.total),
            false,
            super::signed,
        );
        for item in &mut items {
            *longest = (*longest).max(item.value.chars().count());
            item.yen = None;
        }
        let has_quantity = row.quantity().is_some();
        let meta = view! {
            <AccountBadge label=row.account.clone() />
            {has_quantity.then(|| view! { " · "{super::quantity(&row)} })}
            {row.missing_reason().map(|reason| view! { " · "{reason} })}
        };
        let key = row.key.clone();
        view! {
            <li class="list-row-item performance-card" class:row-picked=picked>
                <label class="performance-card-check">{super::checkbox(&row, picked, view)}</label>
                <ListRowButtonWithItems
                    name=list_row::security_name(row.code, row.name)
                    meta=meta
                    items=items
                    on_click=move |_| open.set(Some(key.clone()))
                />
            </li>
        }
    };
    let list = move || {
        let mut longest = 1;
        let cards = rows
            .get()
            .into_iter()
            .map(|row| card(row, &mut longest))
            .collect_view();
        view! { <ul class="compact-list" style:--longest=longest.to_string()>{cards}</ul> }
    };
    view! { <div class="performance-cards print:lg:hidden">{list}</div> }
}
