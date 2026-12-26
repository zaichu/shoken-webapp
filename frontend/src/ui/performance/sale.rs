use super::{ListSearch, table};
use crate::features::asset_balance::{self, ListSort, SortTarget};
use crate::features::performance::{Position, Sale, SaleColumn};
use crate::ui::amount::Amount;
use crate::ui::asset_balance::AssetFilteredEmpty;
use crate::ui::badge::AccountBadge;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::list_row::ListRow;
use crate::ui::page_skeleton::{SkeletonNote, SkeletonSummary};
use crate::ui::summary::{SummaryBand, SummaryItem};
use crate::ui::{dialog, labels};
use leptos::portal::Portal;
use leptos::prelude::*;
use send_wrapper::SendWrapper;
use shared::security_performance::SettlementTax;
use std::collections::HashSet;
use wasm_bindgen::{JsCast, closure::Closure};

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

fn mobile(index: usize, position: &Position, selected: Selection) -> impl IntoView + use<> {
    let holding = &position.holding;
    let meta = view! {
        <span class="flex flex-wrap items-center gap-x-2">
            <AccountBadge label=holding.account.as_str().to_string() />
            <span>{labels::price_as_of(position.price_date())}</span>
        </span>
    };
    let primary = view! {
        <span class="sr-only">{labels::SALE_VALUE}</span>
        <Amount text=asset_balance::format_row_valuation_amount(holding.market_value) />
    };
    let secondary = view! {
        {labels::PNL_BEFORE_TAX}" "{table::delta(holding.unrealized_pnl())}
    };
    view! {
        <li class="list-row-item">
            <label class="flex min-h-11 cursor-pointer items-center gap-3 px-4 py-2">
                {checkbox(index, position, selected)}
                <span class="min-w-0 flex-1">
                    <ListRow name=position.name.clone() primary=primary meta=meta secondary=secondary />
                </span>
            </label>
        </li>
    }
}

fn sale_summary(sale: &Sale, max_digits: usize, mobile: bool) -> impl IntoView + use<> {
    let date = labels::price_as_of(sale.price_as_of.as_deref());
    let tax_label = match sale.tax {
        None => labels::TAX,
        Some(tax) if mobile && tax.is_zero() => labels::TAX,
        Some(tax) if tax.is_sign_negative() => labels::TAX_DECREASE,
        Some(_) => labels::TAX_INCREASE,
    };
    let pnl = Some(sale.pnl);
    let tax = sale.tax.map(|tax| -tax);
    let value = Some(sale.value);
    let pnl_text = asset_balance::format_signed_valuation_amount(pnl);
    let sale_text = asset_balance::format_valuation_amount(value);
    let tax_text = asset_balance::format_signed_valuation_amount(tax);
    let proceeds = asset_balance::format_valuation_amount(sale.proceeds);
    view! {
        {mobile.then(|| view! {
            <div class="flex min-h-7 flex-wrap items-center justify-between gap-x-2 border-b border-border text-label text-text-soft">
                <strong>{labels::selected_count(sale.count)}</strong>
                <span>{labels::PNL_BEFORE_TAX}" "
                    <Amount text=pnl_text.clone() tone=asset_balance::valuation_tone(pnl) />
                </span>
            </div>
        })}
        <SummaryBand max_digits=max_digits primary_label=labels::NET_PROCEEDS
            primary_value=proceeds
            testid_band="sale-summary">
            <SummaryItem label=labels::SALE_VALUE label_note=date.clone()
                value=sale_text.clone() />
            {(!mobile).then(|| view! {
                <SummaryItem label=labels::PERFORMANCE_TITLE
                    value=pnl_text.clone()
                    tone=asset_balance::valuation_tone(pnl) />
            })}
            <SummaryItem label=tax_label
                value=tax_text.clone()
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
    sale: Memo<Sale>,
    tax: Memo<Option<SettlementTax>>,
    active: Signal<bool>,
) -> impl IntoView {
    let count = Memo::new(move |_| positions.with_value(Vec::len));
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
    let layout = summary_layout();
    let result = move || {
        view! {
            <section class="summary-band summary-compact border-t border-border-strong bg-surface"
                hidden=move || !active.get() aria-live="polite" aria-atomic="true" aria-label=labels::SUMMARY>
                {move || sale.with(|value| sale_summary(value, max_digits, true))}
            </section>
        }
    };
    let tax_note = move || {
        tax.get().map(|tax| view! {
            <SkeletonNote>
                <span class="flex flex-wrap items-baseline gap-x-4 gap-y-1">
                    <strong>{labels::settlement_tax_title(tax.year)}</strong>
                    <span>{labels::REALIZED_PROFIT_LOSS}" "{table::delta(Some(tax.realized_pnl))}</span>
                    <span>{labels::TAXED_DIVIDENDS}" "<Amount text=asset_balance::format_row_valuation_amount(Some(tax.dividends)) /></span>
                </span>
            </SkeletonNote>
    })
    };
    view! {
        <Show when=move || layout.get() == Layout::Desktop>
            <SkeletonSummary sticky=true>
                <section class="summary-band" aria-live="polite" aria-label=labels::SUMMARY>
                    {move || sale.with(|value| sale_summary(value, max_digits, false))}
                </section>
            </SkeletonSummary>
            {tax_note}
        </Show>
        <ListSearch query=query sort=sort count=count filtered=Signal::derive(move || visible.with(Vec::len))
            clear_disabled=Signal::derive(move || query.with(String::is_empty))
            clear=clear entry="sale-sort" input="sale-input">
            <Button variant=ButtonVariant::Secondary(ButtonSize::Sm)
                disabled=Signal::stored(losses.with_value(HashSet::is_empty))
                on_click=move |_| selected.set(losses.get_value())>
                <span class="max-lg:hidden">{labels::SELECT_LOSSES}</span>
                <span class="lg:hidden">{labels::PICK_LOSSES}</span>
            </Button>
            <Button variant=ButtonVariant::Ghost class="max-lg:min-h-11 max-lg:disabled:opacity-60".to_string()
                disabled=Signal::derive(move || selected.with(HashSet::is_empty))
                on_click=move |_| selected.set(HashSet::new())>
                <span class="max-lg:hidden">{labels::CLEAR_SELECTION}</span>
                <span class="lg:hidden">{labels::UNSELECT}</span>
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
                <ul class="compact-list lg:hidden">{move || positions.with_value(|rows| visible.get().into_iter().map(|i| mobile(i, &rows[i], selected)).collect_view())}</ul>
            </div>
        </Show>
        <Show when=move || layout.get() != Layout::Desktop>
            <div class="mt-3">{tax_note}</div>
            <Show when=move || layout.get() == Layout::Docked fallback=result>
                {move || document().get_element_by_id("mobile-summary").map(|mount| view! {
                    <Portal mount=mount>{result}</Portal>
                })}
            </Show>
        </Show>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Desktop,
    Docked,
    Inline,
}

fn layout() -> Layout {
    if dialog::is_pc_width() {
        Layout::Desktop
    } else if window()
        .match_media("(width >= 20rem) and (height >= 30rem)")
        .ok()
        .flatten()
        .is_some_and(|query| query.matches())
    {
        Layout::Docked
    } else {
        Layout::Inline
    }
}

fn summary_layout() -> RwSignal<Layout> {
    let current = RwSignal::new(layout());
    // 文字だけを拡大したときは、画面幅が変わらず下部ナビの高さが変わる。
    let callback = Closure::<dyn FnMut()>::new(move || {
        let next = layout();
        if current.get_untracked() != next {
            current.set(next);
        }
    });
    if let Some(main) = document().get_element_by_id("main-content")
        && let Ok(observer) = web_sys::ResizeObserver::new(callback.as_ref().unchecked_ref())
    {
        observer.observe(&main);
        let listener = SendWrapper::new((observer, callback));
        on_cleanup(move || listener.0.disconnect());
    }
    current
}
