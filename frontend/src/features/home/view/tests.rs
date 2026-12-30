use super::composition_card::{account_chart_swatch, product_chart_swatch};
use crate::api::dto::Dividend;
use crate::features::receipts::{self, ReceiptsTab};
use crate::ui::amount::AmountKind;
use crate::ui::summary::SummaryTone;
use leptos::prelude::Set;
use rust_decimal_macros::dec;

#[test]
fn composition_amounts_follow_the_selected_unit_for_total_and_rows() {
    use crate::features::asset_balance;
    use crate::settings;
    use crate::settings::AmountUnit;

    let unit = settings::amount_unit_signal();
    for (selected, expected_total, expected_row) in [
        (AmountUnit::Yen, "¥660,000", "¥360,000"),
        (AmountUnit::Sen, "660千円", "360千円"),
        (AmountUnit::Man, "66万円", "36万円"),
    ] {
        unit.set(selected);
        assert_eq!(
            asset_balance::format_valuation_amount(Some(dec!(660_000))),
            expected_total
        );
        assert_eq!(
            asset_balance::format_valuation_amount(Some(dec!(360_000))),
            expected_row
        );
    }
    unit.set(AmountUnit::Yen);
}

fn test_dividend(code: &str, net: i64, before: i64, tax: i64) -> Dividend {
    serde_json::from_value(serde_json::json!({
        "id": format!("div-{code}-{net}"),
        "settlement_date": "2024-03-15",
        "product": "国内株式",
        "account": "特定",
        "security_code": code,
        "security_name": "架空工業",
        "unit_price": 30,
        "shares": 100,
        "dividends_before_tax": before,
        "taxes": tax,
        "net_amount_received": net,
        "created_at": ""
    }))
    .unwrap()
}

#[test]
fn product_chart_swatch_matches_the_same_product_on_the_account_side() {
    assert_eq!(
        product_chart_swatch("国内株式"),
        account_chart_swatch("特定")
    );
    assert_eq!(
        product_chart_swatch("投資信託"),
        account_chart_swatch("NISA成長")
    );
    assert_ne!(
        product_chart_swatch("国内株式"),
        product_chart_swatch("投資信託")
    );
}

#[test]
fn account_chart_swatch_normalizes_csv_names() {
    // CSV 由来の長い名称はバッジの表示名と同じ系列に乗る
    for (input, canonical) in [
        ("特定口座", "特定"),
        ("NISA成長投資枠", "NISA成長"),
        ("NISAつみたて投資枠", "NISAつみたて"),
        ("一般口座", "一般"),
    ] {
        assert_eq!(
            account_chart_swatch(input),
            account_chart_swatch(canonical),
            "{input}"
        );
    }
    let kinds = [
        "特定",
        "NISA成長",
        "旧NISA",
        "特定・一般",
        "NISAつみたて",
        "一般",
    ];
    let mut swatches: Vec<&str> = kinds
        .iter()
        .map(|kind| account_chart_swatch(kind))
        .collect();
    swatches.sort_unstable();
    swatches.dedup();
    assert_eq!(swatches.len(), kinds.len());
}

fn dividend_cells(
    row: &Dividend,
) -> (
    Vec<crate::ui::detail_dialog::DetailCell>,
    Vec<crate::ui::detail_dialog::DetailCell>,
) {
    let tab = ReceiptsTab::Dividend;
    receipts::cards::receipt_detail_cells(tab, &receipts::cards::card_for(tab, row))
}

#[test]
fn dividend_dialog_shows_signed_trio() {
    let (left, right) = dividend_cells(&test_dividend("9904", 1594, 2000, 406));
    assert_eq!(left.len(), 3);
    let before_tax = right
        .iter()
        .find(|cell| cell.label == "税引前")
        .expect("ダイアログに税引前がある");
    assert_eq!(before_tax.value, "+¥2,000");
    assert_eq!(before_tax.kind, AmountKind::Delta);
    assert_eq!(before_tax.tone, SummaryTone::Gain);
    let tax = right
        .iter()
        .find(|cell| cell.label == "税額")
        .expect("ダイアログに税額がある");
    assert_eq!(tax.value, "-¥406");
    assert_eq!(tax.kind, AmountKind::Delta);
    assert_eq!(tax.tone, SummaryTone::Loss);
    let net = right
        .iter()
        .find(|cell| cell.label == "税引後")
        .expect("ダイアログに税引後がある");
    assert_eq!(net.value, "+¥1,594");
    assert_eq!(net.kind, AmountKind::Delta);
}

#[test]
fn dividend_dialog_tax_zero_uses_plain() {
    let (_, right) = dividend_cells(&test_dividend("9904", 2000, 2000, 0));
    let tax = right
        .iter()
        .find(|cell| cell.label == "税額")
        .expect("ダイアログに税額がある");
    assert_eq!(tax.value, "¥0");
    assert_eq!(tax.kind, AmountKind::Plain);
    assert_eq!(tax.tone, SummaryTone::Neutral);
}

#[test]
fn dividend_dialog_tax_refund_uses_plus() {
    let (_, right) = dividend_cells(&test_dividend("9904", 2100, 2000, -100));
    let tax = right
        .iter()
        .find(|cell| cell.label == "税額")
        .expect("ダイアログに税額がある");
    assert_eq!(tax.value, "+¥100");
    assert_eq!(tax.kind, AmountKind::Refund);
    assert_eq!(tax.tone, SummaryTone::Gain);
}

#[test]
fn recent_and_receipt_details_keep_the_same_fractional_payment() {
    for (amount, expected) in [
        (dec!(100.5), "+¥100.50"),
        (dec!(100), "+¥100"),
        (dec!(-100.5), "-¥100.50"),
        (dec!(0), "¥0"),
        (dec!(9007199254740993.01), "+¥9,007,199,254,740,993.01"),
    ] {
        let mut row = test_dividend("", 0, 0, 0);
        row.net_amount_received = amount;
        row.dividends_before_tax = amount;
        let card = receipts::cards::card_for(ReceiptsTab::Dividend, &row);
        let (text, tone) =
            receipts::cards::compact_value(&card.details, crate::ui::labels::AFTER_TAX);
        let (_, right) = dividend_cells(&row);
        assert_eq!(text, expected);
        assert_eq!(right[0].value, text);
        assert_eq!(right[2].value, text);
        assert_eq!(right[2].tone, tone);
        assert_eq!(right[2].yen, Some(amount));
    }
}
