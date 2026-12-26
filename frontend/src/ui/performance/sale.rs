use super::{ListSearch, table};
use crate::features::asset_balance::{self, ListSort, SortTarget};
use crate::features::performance::{Position, Sale, SaleColumn};
use crate::ui::amount::Amount;
use crate::ui::asset_balance::AssetFilteredEmpty;
use crate::ui::badge::AccountBadge;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::labels;
use crate::ui::list_row::ListRow;
use crate::ui::page_skeleton::{SkeletonNote, SkeletonSummary};
use crate::ui::summary::{SummaryBand, SummaryItem};
use leptos::prelude::*;
use shared::security_performance::SettlementTax;
use std::collections::HashSet;

type Selection = RwSignal<HashSet<usize>>;

fn checkbox(index: usize, position: &Position, selected: Selection) -> impl IntoView + use<> {
    let label = format!("{} {}", position.name, position.holding.account.as_str());
    view! {
        <input type="checkbox" aria-label=label disabled=!position.selectable()
            class="size-5 shrink-0 accent-accent disabled:cursor-not-allowed"
            prop:checked=move || selected.with(|ids| ids.contains(&index))
            on:change=move |event| selected.update(|ids| {
                if event_target_checked(&event) {
                    ids.insert(index);
                } else {
                    ids.remove(&index);
                }
            }) />
    }
}

fn desktop(index: usize, position: &Position, selected: Selection) -> impl IntoView + use<> {
    let holding = &position.holding;
    view! {
        <tr>
            <td class="col-text w-12">
                <label class="flex min-h-6 items-center justify-center">{checkbox(index, position, selected)}</label>
            </td>
            <td class="col-text asset-name-cell" title=position.name.clone()>{position.name.clone()}</td>
            <td class="col-text"><AccountBadge label=holding.account.as_str().to_string() /></td>
            {table::price_date_cell(position.price_date())}
            <td class="col-num"><Amount text=asset_balance::format_row_valuation_amount(holding.market_value) /></td>
            <td class="col-num font-bold">{table::delta(holding.unrealized_pnl())}</td>
        </tr>
    }
}

fn mobile(
    index: usize,
    position: &Position,
    selected: Selection,
    sale: Memo<Option<Sale>>,
) -> impl IntoView + use<> {
    let holding = &position.holding;
    let meta = view! { <AccountBadge label=holding.account.as_str().to_string() /> };
    let date = position.price_date().map(str::to_owned);
    let note = move || {
        sale.with(|s| {
            let band_date = s.as_ref().and_then(|s| s.price_as_of.as_deref());
            date.as_deref().filter(|&d| Some(d) != band_date).map(|d| {
                view! { <span class="mr-2 text-label text-text-muted">{labels::price_as_of(Some(d))}</span> }
            })
        })
    };
    let secondary = view! {
        {note}
        <Amount text=asset_balance::format_row_valuation_amount(holding.market_value) />
    };
    view! {
        <li class="list-row-item">
            <label class="flex items-center gap-3 px-4 py-2">
                {checkbox(index, position, selected)}
                <span class="min-w-0 flex-1">
                    <ListRow name=position.name.clone() primary=table::delta(holding.unrealized_pnl()) meta=meta secondary=secondary />
                </span>
            </label>
        </li>
    }
}

fn sale_summary(sale: &Sale, max_digits: usize) -> impl IntoView + use<> {
    let date = labels::price_as_of(sale.price_as_of.as_deref());
    let tax_label = if sale.tax.is_sign_negative() {
        labels::TAX_DECREASE
    } else {
        labels::TAX_INCREASE
    };
    let pnl = Some(sale.pnl);
    let tax = Some(-sale.tax);
    let value = Some(sale.value);
    view! {
        <SummaryBand max_digits=max_digits primary_label=labels::NET_PROCEEDS
            primary_value=asset_balance::format_valuation_amount(Some(sale.proceeds))
            testid_band="sale-summary">
            <SummaryItem label=labels::SALE_VALUE label_note=date.clone()
                value=asset_balance::format_valuation_amount(value) />
            <SummaryItem label=labels::PERFORMANCE_TITLE
                value=asset_balance::format_signed_valuation_amount(pnl)
                tone=asset_balance::valuation_tone(pnl) />
            <SummaryItem label=tax_label
                value=asset_balance::format_signed_valuation_amount(tax)
                tone=asset_balance::valuation_tone(tax) />
        </SummaryBand>
    }
}

#[component]
pub(crate) fn SalePanel(
    sort: ListSort<SaleColumn>,
    positions: StoredValue<Vec<Position>>,
    visible: Memo<Vec<usize>>,
    query: RwSignal<String>,
    selected: Selection,
    losses: StoredValue<HashSet<usize>>,
    sale: Memo<Option<Sale>>,
    tax: SettlementTax,
) -> impl IntoView {
    let count = positions.with_value(Vec::len);
    let max_digits = positions.with_value(|rows| {
        crate::ui::summary::amount_digits([
            rows.iter().filter_map(|row| row.holding.market_value).sum(),
            rows.iter()
                .filter_map(|row| row.holding.unrealized_pnl())
                .map(|pnl| pnl.abs())
                .sum(),
        ])
    });
    let clear = Callback::new(move |()| query.set(String::new()));
    view! {
        <SkeletonSummary sticky=true>
            <section class="summary-band" aria-live="polite" aria-label=labels::SUMMARY>
                {move || sale.get().as_ref().map(|value| sale_summary(value, max_digits))}
            </section>
        </SkeletonSummary>
        <SkeletonNote>
            <span class="flex flex-wrap items-baseline gap-x-4 gap-y-1">
                <strong>{labels::settlement_tax_title(tax.year)}</strong>
                <span>{labels::REALIZED_PROFIT_LOSS}" "{table::delta(Some(tax.realized_pnl))}</span>
                <span>{labels::TAXED_DIVIDENDS}" "<Amount text=asset_balance::format_row_valuation_amount(Some(tax.dividends)) /></span>
            </span>
        </SkeletonNote>
        <ListSearch query=query sort=sort count=count filtered=Signal::derive(move || visible.with(Vec::len))
            clear_disabled=Signal::derive(move || query.with(String::is_empty))
            clear=clear entry="sale-sort" input="sale-input">
            <Button variant=ButtonVariant::Secondary(ButtonSize::Sm)
                disabled=Signal::stored(losses.with_value(HashSet::is_empty))
                on_click=move |_| selected.set(losses.get_value())>
                {labels::SELECT_LOSSES}
            </Button>
            <Button variant=ButtonVariant::Ghost disabled=Signal::derive(move || selected.with(HashSet::is_empty))
                on_click=move |_| selected.set(HashSet::new())>
                {labels::CLEAR_SELECTION}
            </Button>
        </ListSearch>
        <Show when=move || !visible.with(Vec::is_empty) fallback=move || view! {
            <AssetFilteredEmpty title=labels::RECEIPT_NO_MATCH_TITLE on_clear=move || clear.run(()) />
        }>
            <div class="asset-list-surface" data-testid="sale-rows">
                <table class="asset-table max-lg:hidden">
                    <thead><tr>
                        <th scope="col"><span class="sr-only">{labels::SELECT_HOLDING}</span></th>
                        {SaleColumn::ALL.map(|key| {
                            let class = if matches!(key, SaleColumn::Name | SaleColumn::Account) { "col-text" } else { "col-num" };
                            asset_balance::column_header(key.label(), None, None, key, sort.key, sort.order, class)
                        }).collect_view()}
                    </tr></thead>
                    <tbody>{move || positions.with_value(|rows| visible.get().into_iter().map(|i| desktop(i, &rows[i], selected)).collect_view())}</tbody>
                </table>
                <ul class="lg:hidden">{move || positions.with_value(|rows| visible.get().into_iter().map(|i| mobile(i, &rows[i], selected, sale)).collect_view())}</ul>
            </div>
        </Show>
    }
}
