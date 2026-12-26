//! 「すべて」タブ。国内株式と投資信託を同じ一覧に並べる

use super::asset_columns::{self, UnifiedRow};
use super::day_change::pending_day_change_cell;
use super::detail_row::{self, DetailRow};
use super::total::AssetTotal;
use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::fund::FundSortKey;
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::portfolio::SortOrder;
use crate::ui::amount::{Amount, AmountKind, PnlPair};
use crate::ui::asset_balance::AssetMarker;
use crate::ui::badge::AccountBadge;
use crate::ui::detail_dialog::DetailDialog;
use crate::ui::labels;
use crate::ui::list_row::ListRowButton;
use crate::ui::security_link::{TableNameLink, TableSecurityCode};
use leptos::prelude::*;

#[component]
pub(super) fn AssetMergedTable(
    rows: Memo<Vec<UnifiedRow>>,
    total: Memo<Option<AssetTotal>>,
    sort_key: RwSignal<FundSortKey>,
    sort_order: RwSignal<SortOrder>,
) -> impl IntoView {
    let selected = RwSignal::new(None::<UnifiedRow>);
    // 開いた時点の写しなので、配当の推定が届いたら古い値を見せずに閉じる
    Effect::new(move |_| {
        rows.track();
        selected.set(None);
    });
    view! {
        <div data-testid="asset-merged-table">
            <table class="asset-table">
                <thead>
                    {asset_columns::merged_table_head(sort_key, sort_order)}
                </thead>
                <tbody>
                    {move || total.with(|total| total.as_ref().map(AssetTotal::merged_row))}
                    {move || {
                        let rows = rows.get();
                        let dividend_decimals = asset_columns::merged_dividend_decimals(&rows);
                        let rate_sizer = balance_format::longest_valuation_rate_text(
                            rows.iter().map(|row| row.rate),
                        );
                        rows.into_iter()
                            .map(|row| {
                                view! {
                                    <AssetMergedRow
                                        row=row
                                        dividend_decimals=dividend_decimals
                                        rate_sizer=rate_sizer.clone()
                                        selected=selected
                                    />
                                }
                            })
                            .collect_view()
                    }}
                </tbody>
            </table>
            {move || {
                selected.get().map(|dialog| {
                    let (left, right) = asset_columns::unified_detail_cells(&dialog);
                    let name = dialog.name.clone();
                    let code = dialog.code.clone().unwrap_or_default();
                    let account = dialog.account.clone().unwrap_or_default();
                    let link_code = dialog.code.clone().unwrap_or_default();
                    view! {
                        <DetailDialog
                            name=name
                            code=code
                            account=account
                            left=left
                            right=right
                            on_close=move || selected.set(None)
                            testid="asset-merged-dialog"
                            link_code=link_code
                        />
                    }
                })
            }}
        </div>
    }
}

#[component]
fn AssetMergedRow(
    row: UnifiedRow,
    dividend_decimals: u32,
    rate_sizer: String,
    selected: RwSignal<Option<UnifiedRow>>,
) -> impl IntoView {
    let pnl_text = balance_format::format_signed_row_valuation_amount(row.profit);
    let rate_text = balance_format::format_signed_valuation_rate(row.rate, 1);
    let pnl_tone = balance_format::valuation_tone(row.profit);
    let rate_tone = balance_format::rate_tone(row.rate);
    let outlier_date = if row.date_outlier {
        row.price_as_of.clone()
    } else {
        None
    };
    let open_row = row.clone();
    view! {
        <DetailRow on_open=move || selected.set(Some(open_row.clone()))>
            <td class="col-text">
                <TableSecurityCode
                    code=row.code.clone().unwrap_or_default()
                />
            </td>
            <td class="asset-name-cell col-text" title=row.name.clone()>
                <TableNameLink
                    href=row.href.clone()
                    name=row.name.clone()
                />
            </td>
            <td class="col-text text-text-soft">{row.kind}</td>
            <td class="col-text">
                {row.account.as_ref().map_or_else(|| view! { <AssetMarker text=labels::unavailable_text(labels::UnavailableKind::Unassigned).to_string() soft=true /> }
                        .into_any(), |account| view! {
                        <AccountBadge label=account.clone() />
                    }
                        .into_any())}
            </td>
            <td class="col-text text-text-soft">
                {row.course.clone().map_or_else(
                    || view! {
                        <AssetMarker text=if row.kind == labels::MUTUAL_FUND {
                            labels::FETCH_UNAVAILABLE.to_string()
                        } else {
                            labels::unavailable_text(
                                labels::UnavailableKind::OutOfScope,
                            )
                            .to_string()
                        } />
                    }
                        .into_any(),
                    |course| view! { {course} }.into_any(),
                )}
            </td>
            <td class="col-num">
                {row
                    .dividend
                    .as_ref().map_or_else(|| view! { <AssetMarker text=labels::unavailable_text(labels::UnavailableKind::OutOfScope).to_string() /> }.into_any(), |dividend| {
                        holdings::dividend_marker_text(dividend).map_or_else(
                            || view! {
                                <Amount text=holdings::format_dividend_per_share(
                                    dividend,
                                    dividend_decimals,
                                ) />
                            }.into_any(),
                            |marker| view! { <AssetMarker text=marker.to_string() /> }.into_any(),
                        )
                    })}
            </td>
            <td
                class="col-num"
                title=row.day_change_title.clone()
            >
                {if row.nav_pending {
                    pending_day_change_cell().into_any()
                } else {
                    asset_columns::day_change_rate_cell(
                            asset_columns::unified_day_change_rate(&row),
                            outlier_date,
                        )
                        .into_any()
                }}
            </td>
            <td class="col-num font-bold text-text-deep">
                <Amount
                    kind=AmountKind::Plain
                    text=balance_format::format_row_valuation_amount(row.market)
                />
            </td>
            <td class="col-num">
                {if row.profit.is_some() {
                    view! {
                        <PnlPair
                            amount=pnl_text
                            amount_tone=pnl_tone
                            rate=row.rate.map_or_default(|_| rate_text.clone())
                            rate_tone=rate_tone
                            bold=true
                            small_rate=true
                            rate_sizer=rate_sizer
                        />
                    }
                        .into_any()
                } else {
                    view! { {labels::MISSING} }.into_any()
                }}
                {detail_row::detail_mark()}
            </td>
        </DetailRow>
    }
}

#[component]
pub fn AssetMergedList(
    rows: Vec<UnifiedRow>,
    selected: RwSignal<Option<(&'static str, Option<String>)>>,
) -> impl IntoView {
    let rate_sizer = balance_format::longest_valuation_rate_text(rows.iter().map(|row| row.rate));
    view! {
        <>
            <ul class="asset-compact-list" data-testid="asset-merged-list">
            {rows
                .into_iter()
                .map(|row| {
                    let pnl_text = balance_format::format_signed_row_valuation_amount(row.profit);
                    let rate_text = balance_format::format_signed_valuation_rate(row.rate, 1);
                    let pnl_tone = balance_format::valuation_tone(row.profit);
                    let rate_tone = balance_format::rate_tone(row.rate);
                    let market_text = balance_format::format_row_valuation_amount(row.market);
                    let rate_sizer = rate_sizer.clone();
                    let name = row.name.clone();
                    let code = row.code.clone();
                    let account = row.account.clone();
                    let quantity = row.quantity.clone();
                    let dialog_row = row.clone();
                    let key = (row.kind, row.id);
                    let dialog_key = key.clone();
                    view! {
                        <li class="list-row-item" data-testid="asset-compact-row">
                            <ListRowButton
                                testid="asset-row-button"
                                on_click=move |_| selected.set(Some(key.clone()))
                                name=move || name.clone()
                                primary=move || view! {
                                    <Amount kind=AmountKind::Plain text=market_text.clone() />
                                }
                                meta=move || view! {
                                    {code
                                        .clone()
                                        .map(|code| {
                                            view! {
                                                {code}
                                                {" · "}
                                            }
                                        })}
                                    {account
                                        .clone()
                                        .map(|account| {
                                            view! {
                                                <AccountBadge label=account />
                                                {" · "}
                                            }
                                        })}
                                    <Amount kind=AmountKind::Plain text=quantity.clone() />
                                }
                                secondary=move || view! {
                                    {if row.profit.is_some() {
                                        view! {
                                            <PnlPair
                                                amount=pnl_text.clone()
                                                amount_tone=pnl_tone
                                                rate=row.rate.map_or_default(|_| rate_text.clone())
                                                rate_tone=rate_tone
                                                rate_sizer=rate_sizer.clone()
                                            />
                                        }
                                            .into_any()
                                    } else {
                                        view! { {labels::MISSING} }.into_any()
                                    }}
                                }
                            />
                            <Show when=move || selected.with(|key| key.as_ref() == Some(&dialog_key))>
                                {
                                    let (left, right) =
                                        asset_columns::unified_detail_cells(&dialog_row);
                                    let code = dialog_row.code.clone().unwrap_or_default();
                                    view! {
                                        <DetailDialog
                                            name=dialog_row.name.clone()
                                            code=code.clone()
                                            account=dialog_row.account.clone().unwrap_or_default()
                                            left=left
                                            right=right
                                            on_close=move || selected.set(None)
                                            testid="asset-merged-dialog"
                                            link_code=code
                                        />
                                    }
                                }
                            </Show>
                        </li>
                    }
                })
                .collect_view()}
            </ul>
        </>
    }
}

#[cfg(test)]
mod tests {
    use super::super::asset_columns::{self, UnifiedRow};
    use crate::api::dto::FundPriceSource;
    use crate::features::asset_balance::fund::FundView;
    use crate::features::asset_balance::holdings::HoldingView;
    use crate::features::dividend_per_share::DividendMaps;
    use crate::ui::labels;
    use rust_decimal_macros::dec;

    fn sample_stock() -> HoldingView {
        HoldingView {
            id: Some("1".to_string()),
            code: "9904".to_string(),
            name: "架空自動車".to_string(),
            account: Some("特定".to_string()),
            shares: dec!(100),
            average_price: dec!(2500),
            purchase: dec!(250_000),
            current_price: dec!(2600),
            day_change: Some(dec!(50)),
            price_as_of: Some("2026-01-01".to_string()),
        }
    }

    fn sample_fund() -> FundView {
        FundView {
            id: Some("fund-1".to_string()),
            name: "架空ファンド".to_string(),
            account: "特定".to_string(),
            course: Some("受取型".to_string()),
            shares: dec!(10000),
            average_purchase_price: dec!(10000),
            purchase: dec!(100_000),
            base_price: dec!(11000),
            base_price_day_change: Some(dec!(50)),
            base_price_month_change: None,
            market_value: dec!(110_000),
            profit_loss: dec!(10000),
            profit_loss_rate: Some(10.0),
            total_return: None,
            price_as_of: Some("2026-01-05".to_string()),
            price_source: FundPriceSource::Api,
            is_nav_latest: true,
            expected_nav_date: None,
        }
    }

    #[test]
    fn merged_dialog_uses_row_basis_and_order() {
        let stock = asset_columns::unified_from_stock(&sample_stock(), &DividendMaps::default());
        let (left, right) = asset_columns::unified_detail_cells(&stock);
        let left_labels: Vec<&str> = left.iter().map(|cell| cell.label).collect();
        assert_eq!(
            left_labels,
            ["現在値", "取得単価", "取得額利回り", "1株配当"]
        );
        let right_labels: Vec<&str> = right.iter().map(|cell| cell.label).collect();
        assert_eq!(
            right_labels,
            ["数量", "取得総額", "評価額", "年間予想配当(税引前)", "株価"]
        );
        assert!(right[2].value.contains("260,000") || right[2].value.contains("260000"));

        let fund = asset_columns::unified_from_fund(&sample_fund(), &DividendMaps::default());
        let (left, right) = asset_columns::unified_detail_cells(&fund);
        let left_labels: Vec<&str> = left.iter().map(|cell| cell.label).collect();
        assert_eq!(
            left_labels,
            [
                "基準価額(1万口あたり)",
                "取得単価(1万口あたり)",
                "分配金コース"
            ]
        );
        let right_labels: Vec<&str> = right.iter().map(|cell| cell.label).collect();
        assert_eq!(
            right_labels,
            [
                "保有口数",
                "取得総額",
                "評価額",
                labels::ANNUAL_EXPECTED_DIVIDEND,
                labels::BASE_PRICE_AS_OF
            ]
        );
    }

    #[test]
    fn merged_day_change_rate_uses_previous_day_valuation() {
        // 株: 50円×100株=5,000円、前日評価額 255,000円
        let stock = asset_columns::unified_from_stock(&sample_stock(), &DividendMaps::default());
        let rate = asset_columns::unified_day_change_rate(&stock).expect("株の騰落率");
        assert!((rate - 5000.0 / 255_000.0 * 100.0).abs() < 1e-9, "{rate}");

        // 投信: 50円×10000口/10000=50円、前日評価額 109,950円
        let fund = asset_columns::unified_from_fund(&sample_fund(), &DividendMaps::default());
        let rate = asset_columns::unified_day_change_rate(&fund).expect("投信の騰落率");
        assert!((rate - 50.0 / 109_950.0 * 100.0).abs() < 1e-9, "{rate}");
    }

    #[test]
    fn merged_day_change_rate_returns_none_without_previous_value() {
        // 前日比がない行は「—」のまま
        let mut stock = sample_stock();
        stock.day_change = None;
        let row = asset_columns::unified_from_stock(&stock, &DividendMaps::default());
        assert_eq!(asset_columns::unified_day_change_rate(&row), None);

        // 評価額がない行も出さない
        let row = UnifiedRow {
            market: None,
            ..asset_columns::unified_from_stock(&sample_stock(), &DividendMaps::default())
        };
        assert_eq!(asset_columns::unified_day_change_rate(&row), None);

        // 前日の評価額が0以下の行も出さない
        let row = UnifiedRow {
            market: Some(dec!(100)),
            day_change_total: Some(dec!(100)),
            ..asset_columns::unified_from_stock(&sample_stock(), &DividendMaps::default())
        };
        assert_eq!(asset_columns::unified_day_change_rate(&row), None);

        // 更新待ちの投信は古い日の変動を見せない
        let mut fund = sample_fund();
        fund.is_nav_latest = false;
        let row = asset_columns::unified_from_fund(&fund, &DividendMaps::default());
        assert!(row.nav_pending);
        assert_eq!(asset_columns::unified_day_change_rate(&row), None);
    }
}
