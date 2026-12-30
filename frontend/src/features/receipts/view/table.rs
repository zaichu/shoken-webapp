use super::amounts::{self, AmountDisplay};
use super::cards::{self, CompactReceiptGroup};
use crate::features::asset_balance::DetailRow;
use crate::features::receipts::filter::ReceiptSortOrder;
use crate::features::receipts::kind::CardRole;
use crate::features::receipts::kind::ColumnTier;
use crate::features::receipts::kind::TableGroup;
use crate::features::receipts::{ReceiptCell, ReceiptsTab};
use crate::ui::amount::CopyAmount;
use crate::ui::badge::AccountBadge;
use crate::ui::focus;
use crate::ui::labels;
use crate::ui::receipts::{ReceiptTableBody, ReceiptTableGroupCount};
use crate::ui::search_controls::SortColumnButton;
use crate::ui::security_link::{CopyableInstrumentName, TableSecurityCode};
use crate::ui::summary::{MetricRow, SummaryTone};
use crate::ui::total_row::{ListTotal, OrderedTotal, TotalDetails};
use leptos::prelude::*;
use rust_decimal::Decimal;

// PC の表は lg 以上でしか出ないため、段は「常時」と「xl から」の2つにまとめる。
// 口座は lg でも出す(この幅ではモバイル行も出ないため口座が見えなくなる)。
// 売買の内訳金額は xl まで隠し、lg でも銘柄列の幅を確保する
fn compact_tier(header: &str) -> ColumnTier {
    match header {
        s if s == labels::SELLING_AMOUNT
            || s == labels::REDEMPTION_AMOUNT
            || s == labels::ACQUISITION_PRICE
            || s == labels::AVERAGE_PRICE_PER_10K =>
        {
            ColumnTier::Wide
        }
        _ => ColumnTier::Core,
    }
}

/// 一覧の先頭に出す合計。税引前・税額・税引後の順
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReceiptTotal {
    pub amounts: [Decimal; 3],
}

fn amount_cell(
    (text, tone, kind): &AmountDisplay,
    class: &str,
    label: &'static str,
    yen: Decimal,
) -> impl IntoView + use<> {
    view! {
        <td
            class=format!("col-num whitespace-nowrap{class}")
            title=text.clone()
            data-negative=(*tone == SummaryTone::Loss).then_some("true")
        >
            <CopyAmount label yen kind=*kind text=text.clone() tone=*tone />
        </td>
    }
}

fn list_total(tab: ReceiptsTab, total: ReceiptTotal) -> impl IntoView {
    let [gross, tax, net] = amounts::subtotal_display(tab, total.amounts);
    let [before, taxes, after] = total.amounts;
    let tax = MetricRow {
        tone: tax.1,
        ..MetricRow::new(labels::TAX, tax.0).with_yen(Some(-taxes))
    };
    if tab == ReceiptsTab::Dividend {
        let items = [
            MetricRow::new(
                labels::BEFORE_TAX,
                gross.0.trim_start_matches('+').to_owned(),
            )
            .with_yen(Some(before)),
            tax,
            MetricRow::new(labels::AFTER_TAX, net.0.trim_start_matches('+').to_owned())
                .with_yen(Some(after)),
        ];
        return view! { <OrderedTotal items /> }.into_any();
    }
    let items = vec![
        MetricRow {
            tone: gross.1,
            ..MetricRow::new(labels::BEFORE_TAX, gross.0).with_yen(Some(before))
        },
        tax,
    ];
    view! { <ListTotal name=labels::AFTER_TAX value=net.0 yen=Some(after) tone=net.1 items=items /> }.into_any()
}

#[component]
pub fn ReceiptTable(
    tab: ReceiptsTab,
    groups: Memo<Vec<TableGroup>>,
    total: Memo<ReceiptTotal>,
    details: Memo<Option<Vec<MetricRow>>>,
    sort_order: ReceiptSortOrder,
    on_sort: Callback<()>,
) -> impl IntoView {
    let columns = tab.columns();
    let fields = tab.card_fields();
    let labels = tab.summary_labels();
    let desktop_order: Vec<usize> = columns
        .iter()
        .enumerate()
        .filter_map(|(index, column)| {
            tab.compact_headers()
                .contains(&column.header)
                .then_some(index)
        })
        .collect();
    let tiers: Vec<_> = desktop_order
        .iter()
        .map(|&i| compact_tier(columns[i].header))
        .collect();
    let cell_classes: Vec<String> = desktop_order
        .iter()
        .zip(&tiers)
        .map(|(&i, tier)| format!("{}{}", columns[i].align.class(), tier.class()))
        .collect();
    let span_masks = [
        (" receipt-span-lg", ColumnTier::Core),
        (" receipt-tier-wide", ColumnTier::Wide),
    ];
    let group_label_spans = span_masks.map(|(class, max)| {
        let visible = tiers.iter().filter(|tier| **tier <= max).count();
        (class, visible.saturating_sub(labels.len()))
    });

    let selected = RwSignal::new(None::<cards::CardRowData>);
    let desktop = crate::ui::list_row::use_table_layout();
    let table = move || {
        desktop.get().then(|| {
            let header = header_row(tab, &desktop_order, &tiers, sort_order, on_sort);
            let table_groups = groups.read().iter().enumerate().map(|(group_index, group)| {
                let summary = amounts::subtotal_display(tab, group.summary_values);
                let header = group_header_row(tab, group, &group_label_spans, &summary);
                let rows = group.rows.iter().zip(&group.row_amounts).enumerate().map(|(index, (cells, &amounts))| {
                    let content = desktop_order.iter().zip(&cell_classes).map(|(&i, class)| {
                        receipt_cell(cells[i].clone(), columns[i].header, class, amounts)
                    }).collect_view();
                    view! {
                        <DetailRow on_open=move || groups.with_untracked(|groups| {
                            let group = &groups[group_index];
                            selected.set(Some(cards::card_row_data(tab, &group.rows[index], fields, group.row_amounts[index])));
                        })>{content}</DetailRow>
                    }
                }).collect_view();
                (header, rows)
            }).collect_view();
            view! {
                <table class="receipts-table">
                    <thead>{header}</thead>
                    <tbody>
                        {move || details.get().map(|items| self::details_row(&items, &group_label_spans))}
                        {table_groups}
                    </tbody>
                </table>
            }
        })
    };
    let card_groups = move || {
        groups
            .read()
            .iter()
            .map(|group| {
                let [_, _, net] = amounts::subtotal_display(tab, group.summary_values);
                let label = labels::group_count(&group.label, group.rows.len());
                let cards = group
                    .rows
                    .iter()
                    .zip(&group.row_amounts)
                    .map(|(cells, &amounts)| cards::card_row_data(tab, cells, fields, amounts))
                    .collect();
                view! { <CompactReceiptGroup tab=tab label=label net=net cards=cards /> }
            })
            .collect_view()
    };
    view! {
        <div class="receipt-list-surface" data-testid="receipt-table-card">
            <ReceiptTableBody>
                {move || self::list_total(tab, total.get())}
                {table}
                <div hidden=move || desktop.get() data-testid="receipt-card-list">
                    {move || details.get().map(|items| view! { <TotalDetails items=items /> })}
                    <div>{card_groups}</div>
                </div>
            </ReceiptTableBody>
            {move || selected.get().map(|card| cards::receipt_detail(tab, Signal::stored(card), ViewFnOnce::default(), move || selected.set(None)))}
        </div>
    }
}

/// 見出しの位置が動かないよう、表の中の1行目に幅いっぱいで出す
fn details_row(items: &[MetricRow], spans: &[(&'static str, usize)]) -> impl IntoView + use<> {
    let amount_columns = 3;
    view! {
        <tr>
            {spans
                .iter()
                .map(|(class, span)| view! {
                    <td colspan=span + amount_columns class=format!("col-text{class}")>
                        <TotalDetails items=items.to_vec() />
                    </td>
                })
                .collect_view()}
        </tr>
    }
}

fn header_row(
    tab: ReceiptsTab,
    order: &[usize],
    tiers: &[ColumnTier],
    sort_order: ReceiptSortOrder,
    on_sort: Callback<()>,
) -> impl IntoView + use<> {
    let columns = tab.columns();
    view! {
        <tr>
            {order.iter().zip(tiers).map(|(&index, tier)| {
                let column = &columns[index];
                let align = column.align.class();
                let text = tab.heading(column.header);
                let extra_class = match column.card_role {
                    CardRole::Name => " receipt-instrument-col",
                    CardRole::Account => " receipt-account-col",
                    _ => "",
                };
                let sortable = column.card_role == CardRole::Date;
                view! {
                    <th
                        class=format!("{align}{}{extra_class}", tier.class())
                        scope="col"
                        aria-sort=sortable.then_some(match sort_order {
                            ReceiptSortOrder::Newest => "descending",
                            ReceiptSortOrder::Oldest => "ascending",
                        })
                    >
                        {if sortable {
                            view! {
                                <SortColumnButton
                                    attr:id=format!("receipts-sort-{}", tab.slug())
                                    label=text
                                    active=true
                                    descending=sort_order == ReceiptSortOrder::Newest
                                    on_click=move || {
                                        focus::keep_across_rerender();
                                        on_sort.run(());
                                    }
                                />
                            }
                                .into_any()
                        } else {
                            text.into_any()
                        }}
                    </th>
                }
            }).collect_view()}
        </tr>
    }
}

fn group_header_row(
    tab: ReceiptsTab,
    group: &TableGroup,
    spans: &[(&str, usize)],
    summary: &[AmountDisplay; 3],
) -> impl IntoView + use<> {
    view! {
        <tr>
            {spans.iter().map(|(class, span)| {
                view! {
                    <td
                        colspan=*span
                        class=format!("col-text receipts-table-group{class} receipts-table-group-label")
                    >
                        <span class="font-bold">{group.label.clone()}</span>
                        <ReceiptTableGroupCount text=format!("· {}", labels::count(group.rows.len())) />
                    </td>
                }
            }).collect_view()}
            {summary.iter().enumerate().map(|(i, amount)| {
                let bold = if i == 2 { " font-bold" } else { "" };
                let yen = group.summary_values[i];
                self::amount_cell(amount, &format!(" receipts-table-group{bold}"), tab.summary_labels()[i], if i == 1 { -yen } else { yen })
            }).collect_view()}
        </tr>
    }
}

fn receipt_cell(
    cell: ReceiptCell,
    header: &str,
    align: &str,
    amounts: (Decimal, Decimal, Decimal),
) -> AnyView {
    let yen = cell.yen().map(|value| {
        if amounts::is_tax_label(header) {
            -value
        } else {
            value
        }
    });
    match cell {
        ReceiptCell::SecurityCode(code) => {
            let title = code.clone();
            view! {
                <td class=align.to_string() title=title>
                    <TableSecurityCode code=code />
                </td>
            }
            .into_any()
        }
        ReceiptCell::InstrumentName { name, code } => {
            let title = name.clone();
            let code = code.unwrap_or_default();
            view! {
                <td class=format!("{align} receipt-instrument-cell") title=title>
                    <CopyableInstrumentName name=name code=code />
                </td>
            }
            .into_any()
        }
        ReceiptCell::Text(value) | ReceiptCell::Money(value, _) => {
            let (text, tone, kind) = amounts::row_amount_display(header, &value, amounts);
            let extra_class = match header {
                labels::AFTER_TAX => " font-bold",
                labels::PAYMENT_DATE | labels::TRADE_DATE | labels::QUANTITY => " text-text-soft",
                labels::ACCOUNT => " receipt-account-col",
                _ => "",
            };
            let title = text.clone();
            let content = if header == labels::ACCOUNT {
                view! { <AccountBadge label=value /> }.into_any()
            } else {
                view! { <CopyAmount row=true label=header yen kind text tone /> }.into_any()
            };
            view! {
                <td
                    class=format!("{align}{extra_class}")
                    title=title
                    data-negative=(tone == SummaryTone::Loss).then_some("true")
                >
                    {content}
                </td>
            }
            .into_any()
        }
    }
}
