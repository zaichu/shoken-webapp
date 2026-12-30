use crate::features::asset_balance;
use crate::features::performance::{RowKey, Sale};
use crate::ui::amount::CopyAmount;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::labels;
use crate::ui::summary::SummaryTone;
use leptos::portal::Portal;
use leptos::prelude::*;
use rust_decimal::Decimal;
use send_wrapper::SendWrapper;
use std::collections::HashSet;
use wasm_bindgen::{JsCast, closure::Closure};

fn plain(
    label: &'static str,
    value: Option<Decimal>,
) -> (String, String, SummaryTone, Option<Decimal>) {
    (
        label.to_owned(),
        asset_balance::format_row_valuation_amount(value),
        SummaryTone::Neutral,
        value.map(shared::price::yen),
    )
}

fn change(label: String, value: Option<Decimal>) -> (String, String, SummaryTone, Option<Decimal>) {
    (
        label,
        super::signed(value),
        asset_balance::valuation_tone(value),
        value.map(shared::price::yen),
    )
}

fn result(sale: &Sale, selected: RwSignal<HashSet<RowKey>>) -> impl IntoView + use<> {
    let tax_label = match sale.tax {
        Some(tax) if tax > Decimal::ZERO => labels::TAX_INCREASE,
        Some(tax) if tax < Decimal::ZERO => labels::TAX_DECREASE,
        _ => labels::TAX,
    };
    let items = [
        self::plain(labels::SALE_VALUE, Some(sale.value)),
        self::change(
            labels::tax_in_year(tax_label, sale.next_tax_year),
            sale.tax.map(|tax| -tax),
        ),
        self::plain(labels::NET_PROCEEDS, sale.proceeds),
        self::change(labels::TOTAL_WITH_TAX.to_owned(), sale.total),
    ];
    let chars: usize = items.iter().map(|(_, text, ..)| text.chars().count()).sum();
    view! {
        <h2 class="sale-bar-title">{labels::sale_title(sale.count)}</h2>
        <dl class="sale-bar-items" style:--chars=chars.to_string()>
            {items.map(|(label, text, tone, yen)| view! {
                <div>
                    <dt>{label.clone()}</dt>
                    <dd><CopyAmount label yen text tone /></dd>
                </div>
            })}
        </dl>
        <Button
            variant=ButtonVariant::Ghost
            class="hit-area-44-y"
            on_click=move |_| selected.set(HashSet::new())
        >
            {labels::RESET_SALE}
        </Button>
    }
}

/// 選んだ行を売った場合の結果。選んでいるときだけ、画面の下に置く
#[component]
pub(crate) fn SaleBar(
    sale: Memo<Option<Sale>>,
    selected: RwSignal<HashSet<RowKey>>,
) -> impl IntoView {
    let docked = self::fits_dock();
    let shown = Memo::new(move |_| sale.with(Option::is_some));
    let bar = move || {
        view! {
            <section class="sale-bar" data-testid="sale-bar" aria-live="polite" aria-atomic="true"
                aria-label=labels::SUMMARY>
                <div class="sale-bar-body page-gutter">
                    {move || sale.with(|sale| sale.as_ref().map(|sale| self::result(sale, selected)))}
                </div>
            </section>
        }
    };
    view! {
        <Show when=move || shown.get()>
            <Show when=move || docked.get() fallback=bar>
                {move || document().get_element_by_id("bottom-dock").map(|mount| view! {
                    <Portal mount=mount>{bar}</Portal>
                })}
            </Show>
        </Show>
    }
}

fn is_dockable() -> bool {
    window()
        .match_media("(width >= 20rem) and (height >= 30rem)")
        .ok()
        .flatten()
        .is_some_and(|query| query.matches())
}

/// 画面の下に固定できる広さがあるか。文字を大きくしたときや低い画面では一覧の後ろに置く
fn fits_dock() -> RwSignal<bool> {
    let current = RwSignal::new(self::is_dockable());
    // 文字だけを拡大したときは、画面幅が変わらず下部ナビの高さが変わる。
    let callback = Closure::<dyn FnMut()>::new(move || {
        let next = self::is_dockable();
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
