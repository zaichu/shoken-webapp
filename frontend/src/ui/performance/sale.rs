use super::{metric, table};
use crate::features::asset_balance;
use crate::features::performance::{Position, Sale};
use crate::ui::amount::Amount;
use crate::ui::asset_balance::AssetFilteredEmpty;
use crate::ui::badge::AccountBadge;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::empty_state::EmptyState;
use crate::ui::labels;
use crate::ui::list_row::ListRow;
use crate::ui::search_controls::{SearchBox, SearchCount, SearchTextInput};
use crate::ui::summary::{self, SummaryBand, SummaryItem, SummarySize};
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

fn valuation(position: &Position, sale: Memo<Option<Sale>>) -> impl IntoView + use<> {
    let holding = &position.holding;
    let date = holding
        .market_value
        .and_then(|_| holding.price_as_of.clone());
    let note = move || {
        sale.with(|s| {
            let band_date = s.as_ref().and_then(|s| s.price_as_of.as_deref());
            table::price_note(date.as_deref(), band_date)
        })
    };
    view! {
        {note}
        <Amount text=asset_balance::format_row_valuation_amount(holding.market_value) />
    }
}

fn desktop(
    index: usize,
    position: &Position,
    selected: Selection,
    sale: Memo<Option<Sale>>,
) -> impl IntoView + use<> {
    let holding = &position.holding;
    view! {
        <tr>
            <td class="col-text w-12">
                <label class="flex min-h-6 items-center justify-center">{checkbox(index, position, selected)}</label>
            </td>
            <td class="col-text asset-name-cell" title=position.name.clone()>{position.name.clone()}</td>
            <td class="col-text"><AccountBadge label=holding.account.as_str().to_string() /></td>
            <td class="col-num">{valuation(position, sale)}</td>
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
    let secondary = valuation(position, sale);
    view! {
        <li class="list-row-item">
            <label class="flex items-center gap-3 px-4 py-3">
                {checkbox(index, position, selected)}
                <span class="min-w-0 flex-1">
                    <ListRow name=position.name.clone() primary=table::delta(holding.unrealized_pnl()) meta=meta secondary=secondary />
                </span>
            </label>
        </li>
    }
}

fn sale_summary(sale: &Sale, compact: bool) -> impl IntoView + use<> {
    let date = labels::price_as_of(sale.price_as_of.as_deref());
    let tax_label = if sale.tax.is_sign_negative() {
        labels::TAX_DECREASE
    } else {
        labels::TAX_INCREASE
    };
    let value = asset_balance::format_valuation_amount(Some(sale.value));
    let pnl = metric(labels::PERFORMANCE_TITLE, Some(sale.pnl), true);
    let tax = metric(tax_label, Some(-sale.tax), true);
    let proceeds = metric(labels::NET_PROCEEDS, Some(sale.proceeds), false);
    if compact {
        return view! {
            <dl class="grid grid-cols-2 gap-2" data-testid="sale-summary">
                <SummaryItem label=labels::SALE_VALUE value=value label_note=date size=SummarySize::Primary />
                {[pnl, tax, proceeds].into_iter().map(|item| view! {
                    <SummaryItem label=item.label value=item.value tone=item.tone />
                }).collect_view()}
            </dl>
        }
        .into_any();
    }
    let (pc, _) = summary::build_metric_rows(pnl, vec![tax, proceeds]);
    view! {
        <SummaryBand primary_label=labels::SALE_VALUE primary_value=value primary_sub=date
            pc_items=pc testid_band="sale-summary" />
    }
    .into_any()
}

#[component]
fn SaleHeader(
    tax: SettlementTax,
    sale: Memo<Option<Sale>>,
    selected: Selection,
    losses: StoredValue<HashSet<usize>>,
    compact: bool,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="max-lg:contents lg:bg-page lg:pt-1 lg:pb-3">
            <div class="flex flex-wrap items-baseline gap-x-5 gap-y-1 text-label text-text-muted max-lg:px-4 max-lg:pt-3">
                <h2 class="font-bold text-text-deep max-lg:w-full">{labels::settlement_tax_title(tax.year)}</h2>
                <span>{labels::REALIZED_PROFIT_LOSS}" "{table::delta(Some(tax.realized_pnl))}</span>
                <span>{labels::TAXED_DIVIDENDS}" "<Amount text=asset_balance::format_row_valuation_amount(Some(tax.dividends)) /></span>
            </div>
            <section class="summary-band bg-page" class:sale-mobile-header=compact
                aria-live="polite" aria-label=labels::SUMMARY>
                {move || sale.get().map(|s| sale_summary(&s, compact))}
            </section>
            <div class="flex flex-wrap items-center gap-2 max-lg:px-4 max-lg:pt-1 max-lg:pb-3">
                <Button variant=ButtonVariant::Secondary(ButtonSize::Sm)
                    disabled=Signal::stored(losses.with_value(HashSet::is_empty))
                    on_click=move |_| selected.set(losses.get_value())>
                    {labels::SELECT_LOSSES}
                </Button>
                <Button variant=ButtonVariant::Ghost disabled=Signal::derive(move || selected.with(HashSet::is_empty))
                    on_click=move |_| selected.set(HashSet::new())>
                    {labels::CLEAR_SELECTION}
                </Button>
                {children()}
            </div>
        </div>
    }
}

#[component]
pub(crate) fn SalePanel(
    positions: StoredValue<Vec<Position>>,
    visible: Memo<Vec<usize>>,
    query: RwSignal<String>,
    selected: Selection,
    losses: StoredValue<HashSet<usize>>,
    sale: Memo<Option<Sale>>,
    tax: SettlementTax,
) -> impl IntoView {
    let count = positions.with_value(Vec::len);
    let header = move |compact| {
        view! {
            <SaleHeader tax=tax sale=sale selected=selected losses=losses compact=compact>
                <div class="w-full lg:flex-1">
                    <SearchBox class=if compact { "mobile-search-box" } else { "h-11 py-0" }>
                        <SearchTextInput placeholder=labels::search_placeholder(labels::RECEIPT_SEARCH_TARGET)
                            value=move || query.get() on_input=move |q| query.set(q) />
                        <SearchCount filtered=move || visible.with(Vec::len) total=move || count />
                    </SearchBox>
                </div>
            </SaleHeader>
        }
    };
    view! {
        <div data-testid="sale-rows">
            <table class="asset-table sale-table max-lg:hidden">
                <thead class="sticky top-14 z-10">
                    <tr><td colspan="5" class="sale-header">{header(false)}</td></tr>
                    <tr>
                        <th scope="col"><span class="sr-only">{labels::SELECT_HOLDING}</span></th>
                        <th class="col-text" scope="col">{labels::SECURITY_NAME}</th>
                        <th class="col-text" scope="col">{labels::ACCOUNT}</th>
                        <th class="col-num" scope="col">{labels::MARKET_VALUE}</th>
                        <th class="col-num" scope="col" aria-sort="ascending">{labels::PNL_BEFORE_TAX}</th>
                    </tr>
                </thead>
                <tbody>{move || positions.with_value(|rows| visible.get().into_iter().map(|i| desktop(i, &rows[i], selected, sale)).collect_view())}</tbody>
            </table>
            <div class="lg:hidden">
                {header(true)}
                <ul class="asset-list-surface">{move || positions.with_value(|rows| visible.get().into_iter().map(|i| mobile(i, &rows[i], selected, sale)).collect_view())}</ul>
            </div>
            {(count == 0).then(|| view! { <EmptyState title=labels::HOME_NO_HOLDINGS /> })}
            <Show when=move || count != 0 && visible.with(Vec::is_empty)>
                <AssetFilteredEmpty title=labels::RECEIPT_NO_MATCH_TITLE on_clear=move || query.set(String::new()) />
            </Show>
        </div>
    }
}
