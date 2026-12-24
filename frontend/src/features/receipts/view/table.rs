use super::amounts;
use super::cards::{self, CompactReceiptGroup};
use crate::features::receipts::filter::{self, ReceiptSortOrder};
use crate::features::receipts::kind::CardRole;
use crate::features::receipts::kind::ColumnSpec;
use crate::features::receipts::kind::ColumnTier;
use crate::features::receipts::kind::TableGroup;
use crate::features::receipts::{ReceiptCell, ReceiptRow, ReceiptsTab};
use crate::ui::amount::Amount;
use crate::ui::badge::AccountBadge;
use crate::ui::labels;
use crate::ui::receipts::{ReceiptTableBody, ReceiptTableGroupCount};
use crate::ui::search_controls::SortColumnButton;
use crate::ui::security_link::{CopyableInstrumentName, TableSecurityCode};
use crate::ui::summary::SummaryTone;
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

fn compact_tiers(
    order: &[usize],
    promoted: Option<usize>,
    columns: &[ColumnSpec],
) -> Vec<ColumnTier> {
    order
        .iter()
        .map(|&column| {
            if promoted == Some(column) {
                ColumnTier::Core
            } else {
                compact_tier(columns[column].header)
            }
        })
        .collect()
}

#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub fn ReceiptTable(
    tab: ReceiptsTab,
    rows: Vec<ReceiptRow>,
    all_rows: Vec<ReceiptRow>,
    query: String,
    sort_order: ReceiptSortOrder,
    on_sort: Callback<()>,
) -> impl IntoView {
    let columns = tab.columns();
    let groups = tab.table_groups(&rows, &all_rows, &query, sort_order);
    let order = filter::column_order(tab, &rows, &query);
    let promoted = filter::promoted_column(tab, &rows, &query);
    let fields = tab.card_fields();
    let labels = tab.summary_labels();
    let card_groups = groups
        .iter()
        .map(|group| {
            let summary = labels
                .into_iter()
                .zip(group.summary.iter().cloned())
                .collect();
            let cards = group
                .rows
                .iter()
                .zip(group.row_amounts.iter().copied())
                .map(|(cells, amounts)| cards::card_row_data(tab, cells, &order, fields, amounts))
                .collect();
            view! {
                <CompactReceiptGroup
                    tab=tab
                    label=group.label.clone()
                    count=group.rows.len()
                    summary=summary
                    summary_values=group.summary_values.clone()
                    cards=cards
                />
            }
        })
        .collect_view();

    let desktop_order: Vec<usize> = columns
        .iter()
        .enumerate()
        .filter_map(|(index, column)| {
            tab.compact_headers()
                .contains(&column.header)
                .then_some(index)
        })
        .collect();
    let tiers = compact_tiers(&desktop_order, promoted, columns);
    let cell_classes: Vec<String> = desktop_order
        .iter()
        .zip(&tiers)
        .map(|(&i, tier)| format!("{}{}", columns[i].align.class(), tier.class()))
        .collect();
    let span_masks = [
        (" receipt-span-sm", ColumnTier::Core),
        (" receipt-span-mid", ColumnTier::Core),
        (" receipt-span-lg", ColumnTier::Core),
        (" receipt-span-xl", ColumnTier::Wide),
        (" receipt-span-all", ColumnTier::Wide),
    ];
    let group_label_spans = span_masks.map(|(class, max)| {
        let visible = tiers.iter().filter(|tier| **tier <= max).count();
        (class, visible.saturating_sub(labels.len()))
    });

    // 印刷は幅に関係なく表を出し、行リストは出さない
    view! {
        <div class="receipt-list-surface" data-testid="receipt-table-card">
            <ReceiptTableBody>
                <div class="hidden lg:block print:block">
                    <div class="">
                        <table class="receipts-table">
                            <thead>{header_row(tab, columns, &desktop_order, &tiers, sort_order, on_sort)}</thead>
                            <tbody>
                                {groups.iter().map(|group| {
                                    view! {
                                        {group_header_row(tab, group, &group_label_spans)}
                                        {group.rows.iter().zip(&group.row_amounts).map(|(cells, &amounts)| {
                                            view! {
                                                <tr>
                                                    {desktop_order.iter().zip(&cell_classes).map(|(&i, class)| {
                                                        receipt_cell(tab, cells[i].clone(), columns[i].header, class, amounts)
                                                    }).collect_view()}
                                                </tr>
                                            }
                                        }).collect_view()}
                                    }
                                }).collect_view()}
                            </tbody>
                        </table>
                    </div>
                </div>
                <div class="lg:hidden print:hidden" data-testid="receipt-card-list">
                    <div>{card_groups}</div>
                </div>
            </ReceiptTableBody>
        </div>
    }
}

fn header_row(
    tab: ReceiptsTab,
    columns: &[ColumnSpec],
    order: &[usize],
    tiers: &[ColumnTier],
    sort_order: ReceiptSortOrder,
    on_sort: Callback<()>,
) -> impl IntoView + use<> {
    view! {
        <tr>
            {order.iter().zip(tiers).map(|(&index, tier)| {
                let column = &columns[index];
                let align = column.align.class();
                let extra_class = match column.card_role {
                    CardRole::Name => " receipt-instrument-col",
                    CardRole::Account => " receipt-account-col",
                    _ => "",
                };
                let sortable = column.header == tab.date_label();
                view! {
                    <th
                        class=format!("{align}{}{extra_class}", tier.class())
                        scope="col"
                        title=column.header
                        aria-sort=sortable.then_some(match sort_order {
                            ReceiptSortOrder::Newest => "descending",
                            ReceiptSortOrder::Oldest => "ascending",
                        })
                    >
                        {if sortable {
                            view! {
                                <SortColumnButton
                                    label=column.header
                                    active=true
                                    descending=sort_order == ReceiptSortOrder::Newest
                                    on_click=move || on_sort.run(())
                                />
                            }
                                .into_any()
                        } else {
                            column.header.into_any()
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
) -> impl IntoView + use<> {
    let labels = tab.summary_labels();
    let extra = if group.summary.is_empty() {
        labels.len()
    } else {
        0
    };
    view! {
        <tr>
            {spans.iter().map(|(class, span)| {
                view! {
                    <td
                        colspan=*span + extra
                        class=format!("col-text receipts-table-group{class} receipts-table-group-label")
                    >
                        <span class="font-bold">{group.label.clone()}</span>
                        <ReceiptTableGroupCount text=format!("· {}", labels::count(group.rows.len())) />
                    </td>
                }
            }).collect_view()}
            {group.summary.iter().zip(labels).zip(&group.summary_values).map(|((value, label), &amount)| {
                let (text, tone, kind) = amounts::amount_display(
                    tab, label, value, Some(amounts::round_for_summary_display(amount)),
                );
                let title = text.clone();
                let bold = if label == labels::AFTER_TAX { " font-bold" } else { "" };
                view! {
                    <td
                        class=format!("col-num whitespace-nowrap receipts-table-group{bold}")
                        title=title
                        data-negative=(tone == SummaryTone::Loss).then_some("true")
                    >
                        <Amount kind=kind text=text tone=tone />
                    </td>
                }
            }).collect_view()}
        </tr>
    }
}

fn receipt_cell(
    tab: ReceiptsTab,
    cell: ReceiptCell,
    header: &str,
    align: &str,
    amounts: (Decimal, Decimal, Decimal),
) -> AnyView {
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
        ReceiptCell::Text(value) => {
            let (text, tone, kind) = amounts::amount_display(
                tab,
                header,
                &value,
                amounts::amount_for_label(header, amounts),
            );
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
                view! { <Amount kind=kind text=text tone=tone /> }.into_any()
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
