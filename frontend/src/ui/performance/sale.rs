use super::{metric, table};
use crate::features::asset_balance;
use crate::features::performance::{Position, Sale};
use crate::ui::amount::Amount;
use crate::ui::badge::AccountBadge;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::empty_state::EmptyState;
use crate::ui::labels;
use crate::ui::list_row::ListRow;
use crate::ui::summary::{self, SummaryBand};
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
            <td class="col-num"><Amount text=asset_balance::format_row_valuation_amount(holding.market_value) /></td>
            <td class="col-num font-bold">{table::delta(holding.unrealized_pnl)}</td>
        </tr>
    }
}

fn mobile(index: usize, position: &Position, selected: Selection) -> impl IntoView + use<> {
    let holding = &position.holding;
    let meta = view! { <AccountBadge label=holding.account.as_str().to_string() /> };
    let secondary =
        view! { <Amount text=asset_balance::format_row_valuation_amount(holding.market_value) /> };
    view! {
        <li class="list-row-item">
            <label class="flex items-center gap-3 px-4 py-3">
                {checkbox(index, position, selected)}
                <span class="min-w-0 flex-1">
                    <ListRow name=position.name.clone() primary=table::delta(holding.unrealized_pnl) meta=meta secondary=secondary />
                </span>
            </label>
        </li>
    }
}

fn sale_summary(sale: Sale) -> impl IntoView {
    let tax_label = if sale.tax.is_sign_negative() {
        labels::TAX_DECREASE
    } else {
        labels::TAX_INCREASE
    };
    let (pc, mobile) = summary::build_metric_rows(
        metric(labels::PERFORMANCE_TITLE, Some(sale.pnl), true),
        vec![
            metric(tax_label, Some(-sale.tax), true),
            metric(labels::NET_PROCEEDS, Some(sale.proceeds), false),
        ],
    );
    view! {
        <SummaryBand primary_label=labels::SALE_VALUE
            primary_value=asset_balance::format_valuation_amount(Some(sale.value))
            pc_items=pc breakdown=mobile testid_band="sale-summary" />
    }
}

#[component]
fn SaleHeader(
    tax: SettlementTax,
    sale: Memo<Option<Sale>>,
    selected: Selection,
    losses: StoredValue<HashSet<usize>>,
) -> impl IntoView {
    view! {
        <div class="bg-page pt-3 pb-3 lg:pt-1">
            <div class="flex flex-wrap items-baseline gap-x-5 gap-y-1 text-label text-text-muted max-lg:px-4">
                <h2 class="font-bold text-text-deep max-lg:w-full">{labels::settlement_tax_title(tax.year)}</h2>
                <span>{labels::REALIZED_PROFIT_LOSS}" "{table::delta(Some(tax.realized_pnl))}</span>
                <span>{labels::TAXED_DIVIDENDS}" "<Amount text=asset_balance::format_row_valuation_amount(Some(tax.dividends)) /></span>
            </div>
            <section class="summary-band" aria-live="polite" aria-label=labels::SUMMARY>
                {move || sale.get().map(sale_summary)}
            </section>
            <div class="flex flex-wrap items-center gap-2 max-lg:px-4">
                <Button variant=ButtonVariant::Secondary(ButtonSize::Sm)
                    disabled=Signal::stored(losses.with_value(HashSet::is_empty))
                    on_click=move |_| selected.set(losses.get_value())>
                    {labels::SELECT_LOSSES}
                </Button>
                <Button variant=ButtonVariant::Ghost disabled=Signal::derive(move || selected.with(HashSet::is_empty))
                    on_click=move |_| selected.set(HashSet::new())>
                    {labels::CLEAR_SELECTION}
                </Button>
            </div>
        </div>
    }
}

#[component]
pub(crate) fn SalePanel(
    positions: StoredValue<Vec<Position>>,
    selected: Selection,
    losses: StoredValue<HashSet<usize>>,
    sale: Memo<Option<Sale>>,
    tax: SettlementTax,
) -> impl IntoView {
    let header = move || view! { <SaleHeader tax=tax sale=sale selected=selected losses=losses /> };
    let empty = positions.with_value(Vec::is_empty);
    view! {
        <div data-testid="sale-rows">
            <table class="asset-table sale-table max-lg:hidden">
                <thead class="sticky top-14 z-10">
                    <tr><td colspan="5" class="sale-header">{header()}</td></tr>
                    <tr>
                        <th scope="col"><span class="sr-only">{labels::SELECT_HOLDING}</span></th>
                        <th class="col-text" scope="col">{labels::SECURITY_NAME}</th>
                        <th class="col-text" scope="col">{labels::ACCOUNT}</th>
                        <th class="col-num" scope="col">{labels::MARKET_VALUE}</th>
                        <th class="col-num" scope="col" aria-sort="ascending">{labels::PNL_BEFORE_TAX}</th>
                    </tr>
                </thead>
                <tbody>{positions.with_value(|rows| rows.iter().enumerate().map(|(i,p)| desktop(i,p,selected)).collect_view())}</tbody>
            </table>
            <div class="lg:hidden">
                <div class="sale-mobile-header">{header()}</div>
                <ul class="asset-list-surface">{positions.with_value(|rows| rows.iter().enumerate().map(|(i,p)| mobile(i,p,selected)).collect_view())}</ul>
            </div>
            {empty.then(|| view! { <EmptyState title=labels::HOME_NO_HOLDINGS /> })}
        </div>
    }
}
