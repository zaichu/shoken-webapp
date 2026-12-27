mod cards;
mod sale;
mod table;

pub(crate) use sale::SaleBar;

use crate::features::asset_balance::{
    self, AssetKind, AssetSearch, AssetSearchControls, ConditionKind, ListSort,
};
use crate::features::performance::{self, ListView, Row, RowKey, Status, Totals};
use crate::ui::amount::{Amount, AmountKind};
use crate::ui::asset_balance::AssetFilteredEmpty;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::detail_dialog::{DetailCell, DetailDialog};
use crate::ui::format;
use crate::ui::labels;
use crate::ui::more_link::MoreLink;
use crate::ui::page_skeleton::SkeletonSearch;
use crate::ui::summary::MetricRow;
use crate::ui::total_row::{self, ListTotal};
use leptos::prelude::*;
use rust_decimal::Decimal;
use shared::security_performance::SettlementTax;
use std::collections::HashSet;

pub(crate) fn csv_link() -> impl IntoView {
    view! {
        <a class="page-secondary-link-sm max-lg:hidden" href="/csv">{labels::CSV_MANAGE_TITLE}</a>
        <span class="lg:hidden"><MoreLink href="/csv" label=labels::CSV_MANAGE_TITLE /></span>
    }
}

fn signed(value: Option<Decimal>) -> String {
    asset_balance::format_signed_row_valuation_amount(value)
}

fn delta(value: Option<Decimal>) -> impl IntoView {
    view! { <Amount kind=AmountKind::Delta text=self::signed(value) tone=asset_balance::valuation_tone(value) /> }
}

fn delta_metric(label: &'static str, value: Option<Decimal>) -> MetricRow {
    MetricRow {
        tone: asset_balance::valuation_tone(value),
        ..MetricRow::new(label, self::signed(value))
    }
}

/// 通算の内訳。左から足すと通算になる順
fn breakdown(
    kind: AssetKind,
    unrealized: Option<Decimal>,
    realized: Option<Decimal>,
    dividends: Decimal,
) -> Vec<MetricRow> {
    vec![
        self::delta_metric(labels::VALUATION_PROFIT_LOSS, unrealized),
        self::delta_metric(labels::REALIZED_PROFIT_LOSS, realized),
        self::delta_metric(self::income_label(kind), Some(dividends)),
    ]
}

fn total(kind: AssetKind, totals: &Totals) -> impl IntoView + use<> {
    view! {
        <ListTotal
            name=labels::PERFORMANCE_TOTAL
            value=self::signed(totals.total)
            tone=asset_balance::valuation_tone(totals.total)
            items=self::breakdown(kind, totals.unrealized, totals.realized, totals.dividends)
        />
    }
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
                if event_target_checked(&event) {
                    view.selected.write().insert(key.clone());
                } else {
                    view.selected.write().remove(&key);
                }
            }
        />
    }
}

/// 出ている一覧のうち、特定口座で評価損の行をまとめて選ぶ・外す
fn losses_button(rows: Memo<Vec<Row>>, selected: RwSignal<HashSet<RowKey>>) -> impl IntoView {
    let losses = Memo::new(move |_| rows.with(|rows| performance::specific_losses(rows)));
    let all_selected = Memo::new(move |_| {
        let losses = losses.read();
        !losses.is_empty() && losses.is_subset(&selected.read())
    });
    view! {
        <Button
            variant=ButtonVariant::AddCondition
            class="losses-button"
            testid="select-losses"
            disabled=Signal::derive(move || losses.with(HashSet::is_empty))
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

fn detail(kind: AssetKind, row: &Row, open: RwSignal<Option<RowKey>>) -> impl IntoView + use<> {
    let amount = asset_balance::format_row_valuation_amount;
    let row_kind = row.kind();
    let decimals = PriceDecimals::of(std::slice::from_ref(row));
    let mut left = vec![
        DetailCell::plain(
            performance::Column::Quantity.heading(row_kind),
            self::quantity(row),
        ),
        DetailCell::plain(labels::TOTAL_ACQUISITION, amount(row.purchase())),
        DetailCell {
            note: row.price_date().map(|date| labels::price_as_of(Some(date))),
            ..DetailCell::plain(
                if row.key.domestic {
                    labels::STOCK_PRICE
                } else {
                    labels::BASE_PRICE
                },
                self::price(row, decimals),
            )
        },
        DetailCell::plain(labels::MARKET_VALUE, amount(row.market())),
    ];
    if !row.returned.is_zero() {
        left.push(DetailCell::plain(
            labels::RETURN_OF_CAPITAL,
            amount(Some(row.returned)),
        ));
    }
    let item = |label, value| {
        DetailCell::delta(
            label,
            (self::signed(value), asset_balance::valuation_tone(value)),
        )
    };
    let right = vec![
        item(labels::VALUATION_PROFIT_LOSS, row.unrealized),
        item(labels::REALIZED_AFTER_TAX, row.realized),
        item(self::income_label(kind), Some(row.dividends)),
        item(labels::PERFORMANCE_TOTAL, row.total).strong(),
    ];
    let code = row.code.clone().unwrap_or_default();
    let link = if row.key.domestic {
        code.clone()
    } else {
        String::new()
    };
    view! {
        <DetailDialog
            name=row.name.clone()
            code=code
            link_code=link
            account=row.account.clone()
            left=left
            right=right
            stacked=true
            on_close=move || open.set(None)
        />
    }
}

/// 株式と投信を合わせた今年の税金。一覧の絞り込みには左右されない
fn tax_note(tax: SettlementTax) -> impl IntoView {
    let items = vec![
        self::delta_metric(labels::REALIZED_BEFORE_TAX, Some(tax.realized_pnl)),
        self::delta_metric(labels::TAXED_DIVIDENDS, Some(tax.dividends)),
        self::delta_metric(labels::ESTIMATED_TAX, Some(-tax.amount())),
    ];
    view! {
        <section class="tax-note" data-testid="performance-tax">
            <h2>{labels::settlement_tax_title(tax.year)}</h2>
            {total_row::metric_list("tax-note-items", items)}
        </section>
    }
}

#[component]
pub(crate) fn PerformanceList(
    kind: AssetKind,
    all: Memo<Vec<Row>>,
    rows: Memo<Vec<Row>>,
    view: ListView,
    tax: Memo<Option<SettlementTax>>,
) -> impl IntoView {
    let search_count = RwSignal::new((0, 0));
    Effect::new(move |_| search_count.set((rows.with(Vec::len), all.with(Vec::len))));
    let accounts = Memo::new(move |_| {
        all.with(|rows| {
            asset_balance::all_account_options(rows.iter().map(|row| row.account.as_str()))
        })
    });
    let statuses = Memo::new(move |_| Status::ALL.map(|status| status.label().to_owned()).to_vec());
    let totals = Memo::new(move |_| rows.with(|rows| performance::totals(rows)));
    let empty = Memo::new(move |_| rows.with(Vec::is_empty));
    let open = RwSignal::new(None::<RowKey>);
    let opened = Memo::new(move |_| {
        let key = open.get()?;
        all.with(|rows| rows.iter().find(|row| row.key == key).cloned())
    });
    let selected = view.selected;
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
        <SkeletonSearch>
            <AssetSearchControls
                search=view.search
                search_count=search_count
                conditions=&[ConditionKind::Status, ConditionKind::Account]
                account_options=accounts
                status_options=statuses
                sort=ListSort { kind, ..view.sort }
                action=move || self::losses_button(rows, selected)
            />
        </SkeletonSearch>
        <Show when=move || !empty.get() fallback=move || view! {
            <AssetFilteredEmpty
                title=labels::RECEIPT_NO_MATCH_TITLE
                on_clear=move || view.search.set(AssetSearch::default())
            />
        }>
            <div class="asset-list-surface" data-testid="performance-rows">
                {move || totals.with(|totals| self::total(kind, totals))}
                {table::table(kind, all, visible, view, open)}
                {cards::cards(kind, visible, view, open)}
            </div>
        </Show>
        {move || tax.get().map(self::tax_note)}
        {move || opened.get().map(|row| self::detail(kind, &row, open))}
    }
}
