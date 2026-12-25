use super::asset_columns;
use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::holdings::HoldingRow;
use crate::features::asset_balance::model;
use crate::features::asset_balance::model::ValuationInput;
use crate::ui::amount::{Amount, AmountKind, PnlPair};
use crate::ui::badge::AccountBadge;
use crate::ui::detail_dialog::DetailDialog;
use crate::ui::labels;
use crate::ui::list_row::ListRowButton;
use leptos::prelude::*;

#[component]
pub fn HoldingsList(rows: Vec<HoldingRow>) -> impl IntoView {
    let rate_sizer = balance_format::longest_valuation_rate_text(rows.iter().map(|row| {
        model::holding_valuation(&ValuationInput::from(&row.view))
            .profit_loss
            .rate
    }));
    view! {
        <>
            <ul class="asset-compact-list" data-testid="asset-holdings-list">
            {rows
                .into_iter()
                .map(|row| {
                    let view = &row.view;
                    let valuation = model::holding_valuation(&ValuationInput::from(view));
                    let market_text = balance_format::format_row_valuation_amount(valuation.market_value);
                    let rate_sizer = rate_sizer.clone();
                    let pnl_text = balance_format::format_signed_row_valuation_amount(
                        valuation.profit_loss.amount,
                    );
                    let pnl_rate_text = balance_format::format_signed_valuation_rate(
                        valuation.profit_loss.rate,
                        1,
                    );
                    let pnl_tone = balance_format::valuation_tone(valuation.profit_loss.amount);
                    let rate_tone = balance_format::rate_tone(valuation.profit_loss.rate);
                    let shares_text =
                        labels::stock_shares_label(&shared::format::format_number(view.shares, 2));
                    let code = view.code.clone();
                    let name = view.name.clone();
                    let account = view.account.clone();
                    let open = RwSignal::new(false);
                    view! {
                        <li class="list-row-item" data-testid="asset-compact-row">
                            <ListRowButton
                                testid="asset-row-button"
                                on_click=move |_| open.set(true)
                                name=move || name.clone()
                                primary=move || view! {
                                    <Amount
                                        kind=AmountKind::Plain
                                        text=market_text.clone()
                                    />
                                }
                                meta=move || view! {
                                    {code.clone()}
                                    {account
                                        .clone()
                                        .map(|account| {
                                            view! {
                                                " · "
                                                <AccountBadge label=account />
                                            }
                                        })}
                                    {" · "}
                                    <Amount kind=AmountKind::Plain text=shares_text.clone() />
                                }
                                secondary=move || view! {
                                    {if valuation.profit_loss.amount.is_some() {
                                        view! {
                                            <PnlPair
                                                amount=pnl_text.clone()
                                                amount_tone=pnl_tone
                                                rate=valuation.profit_loss.rate.map_or_default(|_| pnl_rate_text.clone())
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
                            <Show when=move || open.get()>
                                {
                                    let (left, right) = asset_columns::holding_detail_cells(&row);
                                    view! {
                                        <DetailDialog
                                            name=row.view.name.clone()
                                            code=row.view.code.clone()
                                            account=row.view.account.clone().unwrap_or_default()
                                            left=left
                                            right=right
                                            on_close=move || open.set(false)
                                            testid="asset-holding-dialog"
                                            link_code=row.view.code.clone()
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
    use super::super::asset_columns;
    use crate::features::asset_balance::holdings;
    use crate::features::asset_balance::holdings::{HoldingRow, HoldingView};
    use crate::features::dividend_per_share::DividendMaps;
    use crate::ui::amount::AmountKind;
    use crate::ui::labels;
    use crate::ui::summary::SummaryTone;
    use rust_decimal_macros::dec;

    fn sample_view() -> HoldingView {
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

    fn row(view: HoldingView, dividends: &DividendMaps) -> HoldingRow {
        let dividend = holdings::view_dividend(&view, dividends);
        HoldingRow { view, dividend }
    }

    #[test]
    fn holding_dialog_preserves_order() {
        let (left, right) =
            asset_columns::holding_detail_cells(&row(sample_view(), &DividendMaps::default()));
        let left_labels: Vec<&str> = left.iter().map(|cell| cell.label).collect();
        assert_eq!(
            left_labels,
            [
                labels::CURRENT_PRICE,
                labels::AVERAGE_PRICE,
                labels::ACQUISITION_YIELD,
                labels::PER_SHARE_DIVIDEND
            ]
        );
        let right_labels: Vec<&str> = right.iter().map(|cell| cell.label).collect();
        assert_eq!(
            right_labels,
            [
                labels::QUANTITY,
                labels::TOTAL_ACQUISITION,
                labels::MARKET_VALUE,
                labels::ANNUAL_EXPECTED_DIVIDEND,
                labels::STOCK_PRICE
            ]
        );
    }

    #[test]
    fn holding_dialog_uses_row_basis() {
        let view = sample_view();
        let (left, right) =
            asset_columns::holding_detail_cells(&row(view.clone(), &DividendMaps::default()));
        assert!(left[0].value.contains("2,600") || left[0].value.contains("2600"));
        assert!(right[1].value.contains("250,000") || right[1].value.contains("250000"));
        assert!(right[2].value.contains("260,000") || right[2].value.contains("260000"));
    }

    #[test]
    fn holding_dialog_formats_fractions_and_trailing_zeros() {
        let mut view = sample_view();
        view.shares = dec!(1.50);
        view.average_price = dec!(2500.00);
        view.purchase = dec!(3750.00);
        view.current_price = dec!(2345.60);
        view.day_change = Some(dec!(0.00));
        let (left, right) =
            asset_columns::holding_detail_cells(&row(view.clone(), &DividendMaps::default()));
        assert_eq!(left[0].value, "¥2,345.6");
        assert_eq!(
            left[0].sub.as_ref().map(|sub| sub.amount.0.as_str()),
            Some("¥0")
        );
        assert_eq!(left[1].value, "¥2,500");
        assert_eq!(right[0].value, labels::stock_shares_label("1.5"));
        assert_eq!(right[1].value, "¥3,750");
        assert_eq!(right[2].value, "¥3,518");
        assert_eq!(
            right[2].sub.as_ref().map(|sub| sub.amount.0.as_str()),
            Some("-¥232")
        );

        view.current_price = dec!(0.00);
        let (_, right) =
            asset_columns::holding_detail_cells(&row(view.clone(), &DividendMaps::default()));
        assert_eq!(right[2].value, labels::MISSING);
        assert_eq!(right[2].sub, None);
    }

    #[test]
    fn holding_dialog_keeps_the_fraction_of_the_dividend_per_share() {
        let mut dividends = DividendMaps {
            responded: true,
            ..Default::default()
        };
        dividends.per_share.insert("9904".to_string(), 12.5);
        let (left, right) = asset_columns::holding_detail_cells(&row(sample_view(), &dividends));
        assert_eq!(left[3].value, "¥12.5");
        assert_eq!(right[3].value, "¥1,250");
    }

    #[test]
    fn only_deltas_carry_sign_and_color() {
        let mut view = sample_view();
        view.day_change = Some(dec!(-30));
        view.current_price = dec!(2000);
        view.purchase = dec!(250_000);
        let (left, right) =
            asset_columns::holding_detail_cells(&row(view.clone(), &DividendMaps::default()));
        let price = &left[0];
        assert_eq!(price.kind, AmountKind::Plain);
        assert!(!price.bold);
        assert_eq!(
            price.sub.as_ref().map(|sub| sub.amount.0.as_str()),
            Some("-¥30")
        );
        assert_eq!(price.tone, SummaryTone::Neutral);
        assert_eq!(
            price.sub.as_ref().map(|sub| sub.amount.1),
            Some(SummaryTone::Loss)
        );
        let market = &right[2];
        assert_eq!(market.kind, AmountKind::Plain);
        assert!(market.bold);
        assert!(market.sub.as_ref().is_some_and(
            |sub| sub.amount.0.contains("-¥50,000") && sub.amount.1 == SummaryTone::Loss
        ));
    }
}
