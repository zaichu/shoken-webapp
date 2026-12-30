mod cards;
mod sale;
mod table;

pub(crate) use sale::SaleBar;

use crate::features::asset_balance::{
    self, AssetKind, AssetSearch, AssetSearchControls, ListSort, SortTarget,
};
use crate::features::performance::{self, ListView, Row, RowKey, Status, Totals};
use crate::ui::amount::{AmountKind, CopyAmount};
use crate::ui::asset_balance::AssetFilteredEmpty;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::detail_dialog::{DetailCell, DetailDialog};
use crate::ui::dialog;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::page_skeleton::SkeletonSearch;
use crate::ui::period::PeriodFilter;
use crate::ui::summary::MetricRow;
use crate::ui::total_row::ListTotal;
use leptos::prelude::*;
use rust_decimal::Decimal;
use shared::security_performance::SettlementTax;
use std::collections::HashSet;

fn signed(value: Option<Decimal>) -> String {
    asset_balance::format_signed_row_valuation_amount(value)
}

fn delta(label: &'static str, value: Option<Decimal>) -> impl IntoView {
    view! { <CopyAmount label yen=value.map(shared::price::yen) row=true kind=AmountKind::Delta text=self::signed(value) tone=asset_balance::valuation_tone(value) /> }
}

fn breakdown(
    kind: AssetKind,
    unrealized: Option<Decimal>,
    realized: (&'static str, Option<Decimal>),
    dividends: Decimal,
    result: (&'static str, Option<Decimal>),
    period_total: bool,
    format: fn(Option<Decimal>) -> String,
) -> Vec<MetricRow> {
    let metric = |label, value| MetricRow {
        tone: asset_balance::valuation_tone(value),
        yen: value.map(shared::price::yen),
        ..MetricRow::new(label, format(value))
    };
    let mut items = Vec::with_capacity(4);
    if !period_total {
        items.push(metric(labels::VALUATION_PROFIT_LOSS, unrealized));
    }
    items.extend([
        metric(realized.0, realized.1),
        metric(self::income_label(kind), Some(dividends)),
        metric(result.0, result.1),
    ]);
    items
}

fn total(
    kind: AssetKind,
    totals: &Totals,
    period: bool,
    tax: Option<SettlementTax>,
    desktop: bool,
) -> impl IntoView + use<> {
    let realized_label = if period || desktop {
        labels::REALIZED_AFTER_TAX
    } else {
        labels::REALIZED_PROFIT_LOSS
    };
    let items = self::breakdown(
        kind,
        totals.unrealized,
        (realized_label, totals.realized),
        totals.dividends,
        (
            performance::Column::Total.label_in(kind, period),
            totals.total,
        ),
        period,
        asset_balance::format_signed_valuation_amount,
    );
    let extra = period.then(|| {
        let amount = tax.map(|tax| tax.amount());
        MetricRow::new(
            labels::ANNUAL_SPECIFIC_ACCOUNT_TAX,
            asset_balance::format_valuation_amount(amount),
        )
        .with_yen(amount.map(shared::price::yen))
    });
    view! { <ListTotal items extra /> }
}

const fn income_label(kind: AssetKind) -> &'static str {
    performance::Column::Dividends.heading(kind)
}

fn quantity(row: &Row) -> String {
    row.quantity().map_or_else(
        || labels::MISSING.to_owned(),
        |quantity| {
            let number = shared::format::format_number(quantity, 2);
            if row.key.domestic {
                labels::stock_shares_label(&number)
            } else {
                labels::fund_units_label(&number)
            }
        },
    )
}

/// 株価と基準価額の小数の桁。列の中で桁をそろえる
#[derive(Clone, Copy, PartialEq)]
struct PriceDecimals {
    stock: u32,
    fund: u32,
}

impl PriceDecimals {
    fn of(rows: &[Row]) -> Self {
        let decimals = |domestic| {
            format::price_decimals(
                rows.iter()
                    .filter(|row| row.key.domestic == domestic)
                    .filter_map(Row::price),
            )
        };
        Self {
            stock: decimals(true),
            fund: decimals(false),
        }
    }
}

fn price(row: &Row, decimals: PriceDecimals) -> String {
    let decimals = if row.key.domestic {
        decimals.stock
    } else {
        decimals.fund
    };
    row.price().map_or_else(
        || labels::MISSING.to_owned(),
        |price| format::format_price(price, decimals),
    )
}

fn reveal_selected_row(input: &web_sys::HtmlInputElement) {
    if input.checked()
        && let Ok(Some(row)) = input.closest("li, tr")
        && let Ok(Some(main)) = row.closest("main")
        && let Ok(Some(bar)) = document().query_selector("#bottom-dock .sale-bar")
    {
        let hidden = row.get_bounding_client_rect().bottom() - bar.get_bounding_client_rect().top();
        if hidden > 0.0 {
            main.scroll_by_with_x_and_y(0.0, hidden.ceil());
        }
    }
}

fn checkbox(row: &Row, picked: RwSignal<bool>, view: ListView) -> impl IntoView + use<> {
    let key = row.key.clone();
    view! {
        <input
            type="checkbox"
            aria-label=format!("{} {}", row.name, row.account)
            disabled=!row.selectable()
            class="size-5 shrink-0 accent-accent disabled:cursor-not-allowed"
            prop:checked=picked
            on:change=move |event| {
                let input = event_target::<web_sys::HtmlInputElement>(&event);
                if input.checked() {
                    view.selected.write().insert(key.clone());
                    request_animation_frame(move || self::reveal_selected_row(&input));
                } else {
                    view.selected.write().remove(&key);
                }
            }
        />
    }
}

fn losses_button(
    losses: Memo<HashSet<RowKey>>,
    selected: RwSignal<HashSet<RowKey>>,
    moved: ReadSignal<bool>,
    excludes_today: Memo<bool>,
) -> impl IntoView {
    let all_selected = Memo::new(move |_| {
        let losses = losses.read();
        !losses.is_empty() && losses.is_subset(&selected.read())
    });
    view! {
        <Button
            variant=ButtonVariant::AddCondition
            class=Signal::derive(move || if excludes_today.get() {
                "losses-button invisible".to_owned()
            } else {
                "losses-button".to_owned()
            })
            testid="select-losses"
            disabled=Signal::derive(move || excludes_today.get() || moved.get() || losses.with(HashSet::is_empty))
            on_click=move |_| selected.update(|selected| performance::toggle(selected, losses.get_untracked()))
        >
            // 文字が変わってもボタンの幅を変えない
            <span class="losses-label">
                <span class:invisible=all_selected>{labels::SELECT_SPECIFIC_LOSSES}</span>
                <span class:invisible=move || !all_selected.get()>{labels::UNSELECT_SPECIFIC_LOSSES}</span>
            </span>
        </Button>
    }
}

fn detail(row: &Row, label: &'static str, open: RwSignal<Option<RowKey>>) -> impl IntoView + use<> {
    let amount = asset_balance::format_row_valuation_amount;
    let row_kind = row.kind();
    let purchase = row.purchase();
    let mut left = vec![
        DetailCell::plain(
            performance::Column::Quantity.heading(row_kind),
            self::quantity(row),
        ),
        DetailCell::plain(labels::TOTAL_ACQUISITION, amount(purchase)).with_yen(purchase),
        DetailCell {
            note: row.price_date().map(format::format_iso_date),
            ..DetailCell::plain(
                performance::Column::Price.heading(row_kind),
                row.price().map_or_else(
                    || {
                        row.missing_price_reason()
                            .unwrap_or(labels::MISSING)
                            .to_owned()
                    },
                    format::format_single_price,
                ),
            )
            .with_yen(row.price())
        },
        DetailCell::plain(labels::MARKET_VALUE, amount(row.market()))
            .with_yen(row.market().map(shared::price::yen)),
    ];
    let item = |label, value| {
        DetailCell::delta(
            label,
            (self::signed(value), asset_balance::valuation_tone(value)),
        )
        .with_yen(value.map(shared::price::yen))
    };
    if !row.returned.is_zero() {
        left.push(item(labels::RETURN_OF_CAPITAL, Some(row.returned)));
    }
    let right = vec![
        item(labels::VALUATION_PROFIT_LOSS, row.unrealized),
        item(labels::REALIZED_AFTER_TAX, row.realized),
        item(self::income_label(row_kind), Some(row.dividends)),
        item(label, row.total).strong(),
    ];
    let code = row.code.clone().unwrap_or_default();
    view! {
        <DetailDialog
            name=row.name.clone()
            code=code
            product=row_kind.label()
            account=row.account.clone()
            left=left
            right=right
            stacked=true
            on_close=move || open.set(None)
        />
    }
}

#[component]
pub(crate) fn PerformanceList(
    kind: AssetKind,
    all: Memo<Vec<Row>>,
    rows: Memo<Vec<Row>>,
    view: ListView,
    tax: Memo<Option<SettlementTax>>,
    display: Memo<Vec<Row>>,
    period: PeriodFilter,
    losses: Memo<HashSet<RowKey>>,
    excludes_today: Memo<bool>,
) -> impl IntoView {
    let has_period = Memo::new(move |_| !period.applied.read().is_empty());
    let total_label =
        Memo::new(move |_| performance::Column::Total.label_in(kind, has_period.get()));
    let desktop = crate::ui::list_row::use_media_query(dialog::PC_WIDTH);
    let printing = crate::ui::list_row::use_printing();
    let search_count = RwSignal::new((0, 0));
    Effect::new(move |_| search_count.set((rows.with(Vec::len), all.with(Vec::len))));
    let accounts = Memo::new(move |_| {
        all.with(|rows| {
            crate::support::list_search::account_options(
                rows.iter().map(|row| row.account.as_str()),
            )
        })
    });
    let statuses = Memo::new(move |_| Status::ALL.map(|status| status.label().to_owned()).to_vec());
    let totals = Memo::new(move |_| rows.with(|rows| performance::totals(rows, has_period.get())));
    let empty = Memo::new(move |_| rows.with(Vec::is_empty));
    let open = RwSignal::new(None::<RowKey>);
    let opened = Memo::new(move |_| {
        let key = open.get()?;
        rows.with(|rows| rows.iter().find(|row| row.key == key).cloned())
    });
    let selected = view.selected;
    let (moved, set_moved) = signal(false);
    // スマホで期間の札が消えた直後は、同じ位置への再タップが一括選択に届く。
    Effect::watch(
        move || period.applied.with(String::is_empty),
        move |cleared, _, _| {
            let guard = *cleared && !dialog::is_pc_width();
            set_moved.set(guard);
            guard.then(|| gloo_timers::callback::Timeout::new(300, move || set_moved.set(false)))
        },
        false,
    );
    let visible = Memo::new(move |_| {
        let keys = selected.read_untracked();
        rows.read()
            .iter()
            .map(|row| (row.clone(), RwSignal::new(keys.contains(&row.key))))
            .collect::<Vec<_>>()
    });
    Effect::new(move |_| {
        let keys = selected.read();
        for (row, picked) in visible.read().iter() {
            let next = keys.contains(&row.key);
            if picked.get_untracked() != next {
                picked.set(next);
            }
        }
    });
    view! {
        <fieldset class="contents" disabled=move || period.changing.get()>
            <SkeletonSearch>
                <AssetSearchControls
                    search_label=labels::PERFORMANCE_SEARCH_REGION
                    search=view.search
                    search_count=search_count
                    account_options=accounts
                    status_options=statuses
                    period=period
                    sort=ListSort { kind, options: performance::Column::for_kind(kind), ..view.sort }
                    action=move || self::losses_button(losses, selected, moved, excludes_today)
                />
            </SkeletonSearch>
        </fieldset>
        <Show when=move || !empty.get() fallback=move || view! {
            <fieldset class="contents" disabled=move || period.changing.get()>
                <AssetFilteredEmpty
                    title=labels::PERFORMANCE_NO_MATCH_TITLE
                    on_clear=move || view.search.set(AssetSearch::default())
                />
            </fieldset>
        }>
            <div class="asset-list-surface" data-testid="performance-rows">
                {move || totals.with(|totals| {
                    self::total(kind, totals, has_period.get(), tax.get(), desktop.get() || printing.get())
                })}
                // 印刷時だけ両方を用意し、画面と異なる用紙の幅で表示を選ぶ。
                <Show when=move || desktop.get() || printing.get()>
                    {table::table(kind, display, visible, view, open, total_label)}
                </Show>
                <Show when=move || !desktop.get() || printing.get()>
                    {cards::cards(kind, visible, view, open, total_label)}
                </Show>
            </div>
        </Show>
        {move || opened.get().map(|row| self::detail(&row, total_label.get(), open))}
    }
}
