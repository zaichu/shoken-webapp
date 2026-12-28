use super::asset_columns;
use super::day_change::{day_change_cell, pending_day_change_cell};
use super::detail_row::{self, DetailRow};
use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::fund::{FundSortKey, FundView};
use crate::features::asset_balance::portfolio::SortOrder;
use crate::features::dividend_per_share::{self, DividendMaps};
use crate::ui::amount::{Amount, AmountKind, PnlPair};
use crate::ui::asset_balance::AssetMarker;
use crate::ui::badge::AccountBadge;
use crate::ui::detail_dialog::DetailDialog;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::list_row::ListRowButton;
use crate::ui::security_link::TableNameLink;
use crate::urls;
use leptos::prelude::*;

fn distribution(view: &FundView, maps: &DividendMaps) -> String {
    dividend_per_share::fund_distribution_for(&view.name, &view.account, maps)
        .map_or_else(|| labels::MISSING.to_string(), format::format_currency)
}

fn sizing_row(views: &[FundView], maps: &DividendMaps) -> impl IntoView + use<> {
    let decimals = asset_columns::fund_base_price_decimals(views);
    let longest = |text: &dyn Fn(&FundView) -> String| {
        views
            .iter()
            .map(text)
            .max_by_key(|value| value.chars().count())
            .unwrap_or_default()
    };
    let accounts = crate::features::asset_balance::all_account_options(
        views.iter().map(|view| view.account.as_str()),
    );
    let rate =
        balance_format::longest_valuation_rate_text(views.iter().map(|view| view.profit_loss_rate));
    view! {
        <tr>
            <td></td>
            <td class="col-text">
                {accounts.into_iter().map(|label| view! { <div><AccountBadge label=label /></div> }).collect_view()}
            </td>
            <td class="col-text">{longest(&|v| v.course.clone().unwrap_or_default())}</td>
            <td class="col-num">{longest(&|v| labels::fund_units_label(&shared::format::format_number(v.shares, 2)))}</td>
            <td class="col-num">{longest(&|v| format::format_optional_price(v.base_price, decimals))}</td>
            <td class="col-num font-bold">
                <Amount text=longest(&|v| balance_format::format_signed_row_valuation_amount(v.view_day_change())) />
                {views.iter().any(FundView::nav_pending).then(|| view! { <div>{pending_day_change_cell()}</div> })}
            </td>
            <td class="col-num font-bold">{longest(&|v| balance_format::format_row_valuation_amount(v.market_value))}</td>
            <td class="col-num">
                <PnlPair
                    amount=longest(&|v| balance_format::format_signed_row_valuation_amount(v.profit_loss))
                    rate=rate
                    bold=true
                    small_rate=true
                />
            </td>
            <td class="col-num">{longest(&|v| self::distribution(v, maps))}</td>
        </tr>
    }
}

#[component]
pub(super) fn FundHoldingsTable(
    views: Vec<FundView>,
    all: StoredValue<Vec<FundView>>,
    dividends: RwSignal<DividendMaps>,
    sort_key: RwSignal<FundSortKey>,
    sort_order: RwSignal<SortOrder>,
) -> impl IntoView {
    // 列の中の小数桁をそろえる(整数円の値しかない列は .00 を付けない)
    let base_price_decimals = asset_columns::fund_base_price_decimals(&views);
    let rate_sizer =
        balance_format::longest_valuation_rate_text(views.iter().map(|view| view.profit_loss_rate));
    let selected = RwSignal::new(None::<FundView>);
    let filtered = !views.is_empty() && views.len() < all.with_value(Vec::len);
    view! {
        <div data-testid="asset-fund-table">
            <table class="asset-table">
                <thead>
                    {asset_columns::fund_table_head(sort_key, sort_order)}
                </thead>
                <tbody>
                    {views
                        .into_iter()
                        .map(|view| {
                            view! {
                                <FundHoldingRow
                                    view=view
                                    dividends=dividends
                                    base_price_decimals=base_price_decimals
                                    rate_sizer=rate_sizer.clone()
                                    selected=selected
                                />
                            }
                        })
                        .collect_view()}
                </tbody>
                {filtered.then(|| view! {
                    <tfoot aria-hidden="true" class="hidden lg:max-xl:table-footer-group collapse print:hidden">
                        {move || all.with_value(|rows| dividends.with(|maps| self::sizing_row(rows, maps)))}
                    </tfoot>
                })}
            </table>
            {move || {
                selected.get().map(|dialog| {
                    let (left, right) =
                        dividends.with(|maps| asset_columns::fund_detail_cells(&dialog, maps));
                    let name = dialog.name.clone();
                    let account = dialog.account.clone();
                    view! {
                        <DetailDialog
                            name=name
                            account=account
                            left=left
                            right=right
                            on_close=move || selected.set(None)
                            testid="asset-fund-dialog"
                        />
                    }
                })
            }}
        </div>
    }
}

#[component]
fn FundHoldingRow(
    view: FundView,
    dividends: RwSignal<DividendMaps>,
    base_price_decimals: u32,
    rate_sizer: String,
    selected: RwSignal<Option<FundView>>,
) -> impl IntoView {
    let pnl_text = balance_format::format_signed_row_valuation_amount(view.profit_loss);
    let pnl_rate_text = view
        .profit_loss
        .map_or_default(|_| balance_format::format_signed_valuation_rate(view.profit_loss_rate, 1));
    let pnl_tone = balance_format::valuation_tone(view.profit_loss);
    let rate_tone = balance_format::rate_tone(view.profit_loss_rate);
    let href = view.id.as_ref().map(urls::fund_holding_href);
    let shares_text = labels::fund_units_label(&shared::format::format_number(view.shares, 2));
    let base_price_text = format::format_optional_price(view.base_price, base_price_decimals);
    let open_view = view.clone();
    view! {
        <DetailRow on_open=move || selected.set(Some(open_view.clone()))>
            <td
                class="asset-name-cell asset-name-cell-narrow col-text"
                title=view.name.clone()
            >
                <TableNameLink href=href name=view.name.clone() />
            </td>
            <td class="col-text">
                <AccountBadge label=view.account.clone() />
            </td>
            <td class="col-text text-text-soft">
                {view.course.clone().map_or_else(
                    || view! { <AssetMarker text=labels::FETCH_UNAVAILABLE.to_string() /> }.into_any(),
                    |course| view! { {course} }.into_any(),
                )}
            </td>
            <td class="col-num text-text-soft">
                <Amount kind=AmountKind::Plain text=shares_text />
            </td>
            <td class="col-num text-text-soft">
                <Amount kind=AmountKind::Plain text=base_price_text />
            </td>
            <td
                class="col-num"
                title=view.day_change_title()
            >
                {if view.nav_pending() {
                    pending_day_change_cell().into_any()
                } else {
                    day_change_cell(view.view_day_change(), None)
                        .into_any()
                }}
            </td>
            <td class="col-num font-bold text-text-deep">
                <Amount
                    kind=AmountKind::Plain
                    text=balance_format::format_row_valuation_amount(
                        view.market_value,
                    )
                />
            </td>
            <td class="col-num">
                <PnlPair
                    amount=pnl_text
                    amount_tone=pnl_tone
                    rate=pnl_rate_text
                    rate_tone=rate_tone
                    bold=true
                    small_rate=true
                    rate_sizer=rate_sizer
                />
            </td>
            <td class="col-num">
                {move || {
                    if !dividends.with(|maps| maps.responded) {
                        return view! {
                            <AssetMarker text=labels::unavailable_text(
                                labels::UnavailableKind::Pending,
                            )
                                .to_string() />
                        }
                            .into_any();
                    }
                    let text = dividends.with(|maps| self::distribution(&view, maps));
                    view! {
                        <Amount kind=AmountKind::Plain text=text />
                    }
                        .into_any()
                }}
                {detail_row::detail_hint()}
            </td>
        </DetailRow>
    }
}

/// スマホのファンド一覧。共通の2行の行で出す
#[component]
pub fn FundHoldingsList(views: Vec<FundView>, dividends: RwSignal<DividendMaps>) -> impl IntoView {
    let rate_sizer =
        balance_format::longest_valuation_rate_text(views.iter().map(|view| view.profit_loss_rate));
    view! {
        <ul class="asset-compact-list" data-testid="asset-fund-list">
            {views
                .into_iter()
                .map(|view| {
                    let pnl_text = balance_format::format_signed_row_valuation_amount(view.profit_loss);
                    let pnl_rate_text =
                        view.profit_loss.map_or_default(|_| balance_format::format_signed_valuation_rate(view.profit_loss_rate, 1));
                    let pnl_tone = balance_format::valuation_tone(view.profit_loss);
                    let rate_tone = balance_format::rate_tone(view.profit_loss_rate);
                    let shares_text =
                        labels::fund_units_label(&shared::format::format_number(view.shares, 2));
                    let market_text = balance_format::format_row_valuation_amount(view.market_value);
                    let rate_sizer = rate_sizer.clone();
                    let name = view.name.clone();
                    let account = view.account.clone();
                    let dialog_view = view.clone();
                    let open = RwSignal::new(false);
                    let dialog_data = Memo::new(move |_| {
                        let (left, right) =
                            dividends.with(|maps| asset_columns::fund_detail_cells(&dialog_view, maps));
                        (
                            dialog_view.name.clone(),
                            dialog_view.account.clone(),
                            left,
                            right,
                        )
                    });
                    view! {
                        <li class="list-row-item" data-testid="asset-compact-row">
                            <ListRowButton
                                testid="asset-row-button"
                                on_click=move |_| open.set(true)
                                name=move || name.clone()
                                primary=move || view! {
                                    <Amount kind=AmountKind::Plain text=market_text.clone() />
                                }
                                meta=move || view! {
                                    <AccountBadge label=account.clone() />
                                    {" · "}
                                    <Amount kind=AmountKind::Plain text=shares_text.clone() />
                                }
                                secondary=move || view! {
                                    <PnlPair
                                        amount=pnl_text.clone()
                                        amount_tone=pnl_tone
                                        rate=pnl_rate_text.clone()
                                        rate_tone=rate_tone
                                        rate_sizer=rate_sizer.clone()
                                    />
                                }
                            />
                            <Show when=move || open.get()>
                                {move || {
                                    let (name, account, left, right) = dialog_data.get();
                                    view! {
                                        <DetailDialog
                                            name=name
                                            account=account
                                            left=left
                                            right=right
                                            on_close=move || open.set(false)
                                            testid="asset-fund-dialog"
                                        />
                                    }
                                }}
                            </Show>
                        </li>
                    }
                })
                .collect_view()}
        </ul>
    }
}

#[cfg(test)]
mod tests {
    use super::super::asset_columns;
    use crate::api::dto::FundPriceSource;
    use crate::features::asset_balance::fund::FundView;
    use crate::features::dividend_per_share::DividendMaps;
    use crate::ui::amount::AmountKind;
    use crate::ui::labels;
    use crate::ui::summary::SummaryTone;
    use rust_decimal_macros::dec;

    fn sample_fund() -> FundView {
        FundView {
            id: Some("fund-1".to_string()),
            name: "架空ファンド".to_string(),
            account: "特定".to_string(),
            course: Some("受取型".to_string()),
            shares: dec!(10000),
            average_purchase_price: dec!(10000),
            purchase: dec!(100_000),
            base_price: Some(dec!(11000)),
            base_price_day_change: Some(dec!(50)),
            base_price_month_change: None,
            market_value: Some(dec!(110_000)),
            profit_loss: Some(dec!(10000)),
            profit_loss_rate: Some(10.0),
            total_return: Some(dec!(10000)),
            price_as_of: Some("2026-01-05".to_string()),
            price_source: FundPriceSource::Api,
            is_nav_latest: true,
            expected_nav_date: None,
        }
    }

    #[test]
    fn fund_dialog_preserves_order() {
        let (left, right) =
            asset_columns::fund_detail_cells(&sample_fund(), &DividendMaps::default());
        let left_labels: Vec<&str> = left.iter().map(|cell| cell.label).collect();
        assert_eq!(
            left_labels,
            [
                labels::BASE_PRICE,
                labels::BASE_PRICE_MONTH_CHANGE,
                labels::AVERAGE_PRICE_PER_10K,
                labels::DISTRIBUTION_COURSE
            ]
        );
        let right_labels: Vec<&str> = right.iter().map(|cell| cell.label).collect();
        assert_eq!(
            right_labels,
            [
                labels::FUND_SHARES,
                labels::TOTAL_ACQUISITION,
                labels::MARKET_VALUE,
                labels::ANNUAL_EXPECTED_DIVIDEND,
                labels::BASE_PRICE_AS_OF
            ]
        );
    }

    #[test]
    fn fund_dialog_uses_row_basis() {
        let view = sample_fund();
        let (left, right) = asset_columns::fund_detail_cells(&view, &DividendMaps::default());
        assert!(left[0].value.contains("11,000") || left[0].value.contains("11000"));
        assert!(right[2].value.contains("110,000") || right[2].value.contains("110000"));
        let sub = right[2].sub.as_ref().expect("評価額の内訳");
        assert!(sub.amount.0.contains("10,000"));
        assert_eq!(sub.rate, Some(("+10.0%".to_string(), SummaryTone::Gain)));
    }

    #[test]
    fn fund_dialog_month_change_uses_delta_sign() {
        let mut view = sample_fund();
        view.base_price_month_change = Some(dec!(-30));
        let (left, _) = asset_columns::fund_detail_cells(&view, &DividendMaps::default());
        let month = &left[1];
        assert_eq!(month.kind, AmountKind::Delta);
        assert_eq!(month.tone, SummaryTone::Loss);
        assert!(month.value.starts_with('-'));
        view.base_price_month_change = Some(dec!(20));
        let (left, _) = asset_columns::fund_detail_cells(&view, &DividendMaps::default());
        let month = &left[1];
        assert_eq!(month.tone, SummaryTone::Gain);
        assert!(month.value.starts_with('+'));
    }
}
