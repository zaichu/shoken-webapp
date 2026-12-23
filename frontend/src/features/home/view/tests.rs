use super::composition_card::{account_chart_swatch, product_chart_swatch};
use super::recent_dividends::{
    home_dividend_dialog_cells, home_dividend_row_texts, signed_gross_text, signed_tax_text,
};
use crate::api::dto::Dividend;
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

#[test]
fn dividend_dialog_shows_signed_trio() {
    let (left, right) = home_dividend_dialog_cells(
        "2024-03-15",
        "100".to_string(),
        "¥30".to_string(),
        ("+¥2,000".to_string(), SummaryTone::Gain),
        ("-¥406".to_string(), SummaryTone::Loss),
        ("+¥1,594".to_string(), SummaryTone::Gain),
    );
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
    let (_, right) = home_dividend_dialog_cells(
        "2024-03-15",
        "100".to_string(),
        "¥30".to_string(),
        ("+¥2,000".to_string(), SummaryTone::Gain),
        ("¥0".to_string(), SummaryTone::Neutral),
        ("+¥2,000".to_string(), SummaryTone::Gain),
    );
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
    let (_, right) = home_dividend_dialog_cells(
        "2024-03-15",
        "100".to_string(),
        "¥30".to_string(),
        ("+¥2,000".to_string(), SummaryTone::Gain),
        ("+¥100".to_string(), SummaryTone::Gain),
        ("+¥2,100".to_string(), SummaryTone::Gain),
    );
    let tax = right
        .iter()
        .find(|cell| cell.label == "税額")
        .expect("ダイアログに税額がある");
    assert_eq!(tax.value, "+¥100");
    assert_eq!(tax.kind, AmountKind::Delta);
    assert_eq!(tax.tone, SummaryTone::Gain);
}

#[test]
fn dividend_dialog_signed_helpers_cover_edges() {
    assert_eq!(signed_gross_text(2000.0, "¥2,000"), "+¥2,000");
    assert_eq!(signed_gross_text(-1000.0, "-¥1,000"), "-¥1,000");
    assert_eq!(signed_gross_text(0.0, "¥0"), "¥0");
    assert_eq!(signed_tax_text(406.0, "¥406"), "-¥406");
    assert_eq!(signed_tax_text(-100.0, "-¥100"), "+¥100");
    assert_eq!(signed_tax_text(0.0, "¥0"), "¥0");
}

#[test]
fn dividend_row_texts_sign_positive_net() {
    let texts = home_dividend_row_texts(&test_dividend("9904", 1594, 2000, 406));
    assert_eq!(texts.code, "9904");
    assert_eq!(texts.net_signed, "+¥1,594");
    assert_eq!(texts.net_tone, SummaryTone::Gain);
    assert_eq!(texts.gross_signed, "+¥2,000");
    assert_eq!(texts.tax_signed, "-¥406");
    assert_eq!(texts.tax_tone, SummaryTone::Loss);
}

#[test]
fn dividend_row_texts_blank_code_uses_missing() {
    let texts = home_dividend_row_texts(&test_dividend("", 0, 0, 0));
    assert_eq!(texts.code, "—");
    assert_eq!(texts.net_signed, "¥0");
    assert_eq!(texts.net_tone, SummaryTone::Neutral);
}
