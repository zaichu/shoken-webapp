use super::*;
use crate::testing::asset_balance;
use crate::ui::format;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal_macros::dec;
use serde::Deserialize;
use serde_json::{Value, json};

const RATE_TOLERANCE: f64 = 1e-9;

/// 欠損値として扱う文字列の集合（比較は小文字化後）。
const MISSING_MARKERS: &[&str] = &["", "-", "—", "ー", "--", "n/a", "null", "undefined"];

/// 任意の値を有限数に正規化する。欠損は `None` を返す。
/// 数値文字列（カンマ区切り可）は数値として扱う。
fn to_finite_amount(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(raw) => {
            let trimmed = raw.replace(',', "").trim().to_string();
            if trimmed.is_empty() {
                return None;
            }
            if MISSING_MARKERS.contains(&trimmed.to_lowercase().as_str()) {
                return None;
            }
            match trimmed.parse::<f64>() {
                Ok(parsed) if parsed.is_finite() => Some(parsed),
                _ => None,
            }
        }
        _ => None,
    }
}

/// 構成比（%）。`formatters.ts` の `calculatePercentage(value, total, 2)` に対応する。
/// 共通 fixture の契約用。画面表示の構成比は PieChart 準拠の `chart_percentages` を使う。
fn calculate_composition_percentage(value: f64, total: f64) -> f64 {
    if total == 0.0 {
        0.0
    } else {
        format::intl_fixed(value / total * 100.0, 2)
    }
}

/// 構成比の一覧。合計を分母に各要素の割合を求める。
/// 分母の合計は素朴な加算で求める。
/// 共通 fixture の契約用。画面表示の構成比は PieChart 準拠の `chart_percentages` を使う。
fn composition_percentages(values: &[f64]) -> Vec<f64> {
    let total: f64 = values.iter().sum();
    values
        .iter()
        .map(|value| calculate_composition_percentage(*value, total))
        .collect()
}

#[derive(Deserialize)]
#[expect(
    clippy::struct_field_names,
    reason = "mirrors the field names of the fixture JSON"
)]
struct FixtureDocument {
    valuation_cases: Vec<ValuationCase>,
    composition_cases: Vec<CompositionCase>,
    kpi_cases: Vec<KpiCase>,
}

#[derive(Deserialize)]
struct ValuationCase {
    name: String,
    market_value: Value,
    purchase_amount: Value,
    expected: AmountRate,
}

#[derive(Deserialize)]
struct AmountRate {
    amount: Value,
    rate: Value,
}

#[derive(Deserialize)]
struct CompositionCase {
    name: String,
    values: Vec<f64>,
    expected_percentages: Vec<Value>,
}

#[derive(Deserialize)]
struct KpiCase {
    name: String,
    holdings: Vec<KpiHoldingFixture>,
    dividends_per_share: HashMap<String, Value>,
    expected: KpiExpected,
}

#[derive(Deserialize)]
struct KpiHoldingFixture {
    security_code: String,
    shares: Value,
    total_purchase_amount: Value,
}

#[derive(Deserialize)]
struct KpiExpected {
    total_purchase_amount: Value,
    total_annual_dividends: Value,
    dividend_yield: Value,
    holdings_count: usize,
}

fn fixture() -> FixtureDocument {
    serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/asset_balance/valuation.json"
    )))
    .expect("shared asset balance fixture parses")
}

fn expected_number(value: &Value) -> Option<f64> {
    match value {
        Value::Null => None,
        Value::Number(number) => number.as_f64(),
        unexpected => panic!("fixture expected must be a number or null: {unexpected}"),
    }
}

fn assert_optional_amount(actual: Option<f64>, expected: &Value, case: &str, field: &str) {
    assert_eq!(actual, expected_number(expected), "{case} {field}");
}

fn assert_optional_rate(actual: Option<f64>, expected: &Value, case: &str, field: &str) {
    match (actual, expected_number(expected)) {
        (None, None) => {}
        (Some(actual), Some(expected)) => {
            let diff = (actual - expected).abs();
            assert!(
                diff <= RATE_TOLERANCE,
                "{case} {field}: actual {actual} expected {expected} (diff {diff})"
            );
        }
        (actual, expected) => panic!("{case} {field}: actual {actual:?} expected {expected:?}"),
    }
}

fn json_number_or_zero(value: &Value) -> f64 {
    to_finite_amount(value).unwrap_or(0.0)
}

#[test]
fn shared_valuation_cases_match() {
    let fixture = fixture();
    assert_eq!(fixture.valuation_cases.len(), 9);
    for case in &fixture.valuation_cases {
        let result = calculate_valuation(
            to_finite_amount(&case.market_value).and_then(format::f64_to_decimal),
            to_finite_amount(&case.purchase_amount).and_then(format::f64_to_decimal),
        );
        assert_eq!(
            result.amount,
            expected_number(&case.expected.amount).and_then(format::f64_to_decimal),
            "{} amount",
            case.name
        );
        assert_optional_rate(result.rate, &case.expected.rate, &case.name, "rate");
    }
}

#[test]
fn shared_composition_cases_match() {
    let fixture = fixture();
    assert_eq!(fixture.composition_cases.len(), 7);
    for case in &fixture.composition_cases {
        let actual = composition_percentages(&case.values);
        assert_eq!(
            actual.len(),
            case.expected_percentages.len(),
            "{}",
            case.name
        );
        for (index, (actual, expected)) in actual.iter().zip(&case.expected_percentages).enumerate()
        {
            assert_optional_rate(
                Some(*actual),
                expected,
                &case.name,
                &format!("percentages[{index}]"),
            );
        }
    }
}

#[test]
fn shared_kpi_cases_match() {
    let fixture = fixture();
    assert_eq!(fixture.kpi_cases.len(), 6);
    for case in &fixture.kpi_cases {
        let holdings: Vec<KpiHolding> = case
            .holdings
            .iter()
            .map(|item| KpiHolding {
                security_code: item.security_code.clone(),
                shares: json_number_or_zero(&item.shares),
                total_purchase_amount: json_number_or_zero(&item.total_purchase_amount),
            })
            .collect();
        let dividends: HashMap<String, f64> = case
            .dividends_per_share
            .iter()
            .map(|(code, value)| (code.clone(), value.as_f64().expect("dividend per share")))
            .collect();
        let kpi = calculate_portfolio_kpi(&holdings, &dividends);
        assert_optional_amount(
            Some(kpi.total_purchase_amount),
            &case.expected.total_purchase_amount,
            &case.name,
            "total_purchase_amount",
        );
        assert_optional_amount(
            kpi.total_annual_dividends,
            &case.expected.total_annual_dividends,
            &case.name,
            "total_annual_dividends",
        );
        assert_optional_rate(
            kpi.dividend_yield,
            &case.expected.dividend_yield,
            &case.name,
            "dividend_yield",
        );
        assert_eq!(
            kpi.holdings_count, case.expected.holdings_count,
            "{}",
            case.name
        );
        assert_eq!(kpi.holdings_count, case.holdings.len(), "{}", case.name);
    }
}

fn kpi_holdings() -> Vec<KpiHolding> {
    vec![
        KpiHolding {
            security_code: "9904".to_string(),
            shares: 100.0,
            total_purchase_amount: 250_000.0,
        },
        KpiHolding {
            security_code: "9914".to_string(),
            shares: 50.0,
            total_purchase_amount: 600_000.0,
        },
    ]
}

fn full_dividends() -> HashMap<String, f64> {
    HashMap::from([("9904".to_string(), 50.0), ("9914".to_string(), 240.0)])
}

#[test]
fn calculate_valuation_rate_overflow_does_not_panic() {
    let result = calculate_valuation(Some(Decimal::MAX), Some(dec!(0.0000000001)));
    assert!(result.amount.is_some());
    assert_eq!(result.rate, None);
}

#[test]
fn kpi_totals_match_component_cases() {
    let kpi = calculate_portfolio_kpi(&kpi_holdings(), &full_dividends());
    assert_eq!(kpi.total_purchase_amount, 850_000.0);
    assert_eq!(kpi.total_annual_dividends, Some(17000.0));
    assert_optional_rate(kpi.dividend_yield, &json!(2.0), "kpi", "yield");
    assert_eq!(kpi.holdings_count, 2);
}

fn priced(shares: Decimal, current_price: Decimal, purchase: Decimal) -> ValuationInput {
    ValuationInput {
        current_price,
        shares,
        total_purchase_amount: purchase,
    }
}

#[test]
fn holding_valuation_gives_market_value_and_profit_loss() {
    let valuation = holding_valuation(&priced(dec!(100), dec!(2600), dec!(250_000)));
    assert_eq!(valuation.market_value, Some(dec!(260_000)));
    assert_eq!(valuation.profit_loss.amount, Some(dec!(10000)));
    assert_optional_rate(valuation.profit_loss.rate, &json!(4.0), "holding", "rate");
}

#[test]
fn holding_valuation_uses_whole_yen_profit_for_rate() {
    let valuation = holding_valuation(&priced(dec!(1.1), dec!(1.10), dec!(1.31)));
    assert_eq!(valuation.market_value, Some(dec!(1)));
    assert_eq!(valuation.profit_loss.amount, Some(dec!(0)));
    assert_eq!(valuation.profit_loss.rate, Some(0.0));
}

#[test]
fn holding_valuation_without_price_is_unpriced_not_loss() {
    for current_price in [dec!(0), dec!(0.00), dec!(-1)] {
        let valuation = holding_valuation(&priced(dec!(100), current_price, dec!(250_000)));
        assert_eq!(valuation.market_value, None, "price={current_price}");
        assert_eq!(valuation.profit_loss.amount, None, "price={current_price}");
        assert_eq!(valuation.profit_loss.rate, None, "price={current_price}");
    }
}

#[test]
fn holding_valuation_zero_purchase_has_amount_but_no_rate() {
    let valuation = holding_valuation(&priced(dec!(100), dec!(2600), dec!(0)));
    assert_eq!(valuation.profit_loss.amount, Some(dec!(260_000)));
    assert_eq!(valuation.profit_loss.rate, None);
}

#[test]
fn valuation_pending_flags_only_missing_or_stale_prices() {
    assert!(valuation_has_pending(true, false));
    assert!(valuation_has_pending(false, true));
    assert!(valuation_has_pending(true, true));
    assert!(!valuation_has_pending(false, false));
}

#[test]
fn summary_valuation_computes_totals_from_api_summary() {
    let summary = AssetBalanceSummary {
        total_market_value: rust_decimal_macros::dec!(1184900),
        total_purchase_amount: rust_decimal_macros::dec!(500000),
        total_daily_change: rust_decimal_macros::dec!(0),
        priced_market_value: rust_decimal_macros::dec!(1184900),
        priced_purchase_amount: rust_decimal_macros::dec!(500000),
        has_missing_daily_change: false,
        total_profit_loss: None,
        daily_change_count: None,
    };
    let valuation = summary_valuation(&summary);
    assert_eq!(valuation.market_value, Some(dec!(1_184_900)));
    assert_eq!(valuation.profit_loss.amount, Some(dec!(684_900)));
    assert_optional_rate(
        valuation.profit_loss.rate,
        &json!(136.98),
        "summary",
        "rate",
    );
    assert!(!valuation.has_unpriced);
}

#[test]
fn summary_valuation_excludes_unpriced_purchase() {
    // 価格あり行: 評価額 ¥1,000 / 取得額 ¥500、価格なし行: 取得額 ¥700。
    // 価格なし行の取得額を分母に入れると -¥200 と誤表示されるため、含み益 +¥500 が正しい
    let summary = AssetBalanceSummary {
        total_market_value: rust_decimal_macros::dec!(1000),
        total_purchase_amount: rust_decimal_macros::dec!(1200),
        total_daily_change: rust_decimal_macros::dec!(0),
        priced_market_value: rust_decimal_macros::dec!(1000),
        priced_purchase_amount: rust_decimal_macros::dec!(500),
        has_missing_daily_change: false,
        total_profit_loss: None,
        daily_change_count: None,
    };
    let valuation = summary_valuation(&summary);
    assert_eq!(valuation.market_value, Some(dec!(1000)));
    assert_eq!(valuation.profit_loss.amount, Some(dec!(500)));
    assert_optional_rate(valuation.profit_loss.rate, &json!(100.0), "summary", "rate");
    assert!(valuation.has_unpriced);
}

#[test]
fn summary_valuation_zero_market_is_unavailable() {
    // 価格あり行がないとき合計は算出不能(価格なしの損と誤表示しない)
    let summary = AssetBalanceSummary {
        total_market_value: rust_decimal_macros::dec!(0),
        total_purchase_amount: rust_decimal_macros::dec!(500000),
        total_daily_change: rust_decimal_macros::dec!(0),
        priced_market_value: rust_decimal_macros::dec!(0),
        priced_purchase_amount: rust_decimal_macros::dec!(0),
        has_missing_daily_change: false,
        total_profit_loss: None,
        daily_change_count: None,
    };
    let valuation = summary_valuation(&summary);
    assert_eq!(valuation.market_value, None);
    assert_eq!(valuation.profit_loss.amount, None);
    assert_eq!(valuation.profit_loss.rate, None);
    assert!(valuation.has_unpriced);
}

#[test]
fn summary_valuation_zero_purchase_has_amount_but_no_rate() {
    let summary = AssetBalanceSummary {
        total_market_value: rust_decimal_macros::dec!(100000),
        total_purchase_amount: rust_decimal_macros::dec!(0),
        total_daily_change: rust_decimal_macros::dec!(0),
        priced_market_value: rust_decimal_macros::dec!(100000),
        priced_purchase_amount: rust_decimal_macros::dec!(0),
        has_missing_daily_change: false,
        total_profit_loss: None,
        daily_change_count: None,
    };
    let valuation = summary_valuation(&summary);
    assert_eq!(valuation.profit_loss.amount, Some(dec!(100_000)));
    assert_eq!(valuation.profit_loss.rate, None);
}

#[test]
fn safe_add_rounds_floating_point_noise() {
    assert_eq!(safe_add(0.1, 0.2), 0.3);
    assert_eq!(safe_add(10.0, 20.0), 30.0);
    assert_eq!(
        safe_add(safe_add(0.0, 0.000_000_000_04), 0.000_000_000_04),
        0.0
    );
    assert_eq!(safe_add(250_000.0, 600_000.0), 850_000.0);
}

#[test]
fn huge_values_do_not_panic() {
    assert_eq!(to_finite_amount(&json!(1e30)), Some(1e30));
    let precision = calculate_valuation(
        Some(dec!(9_007_199_254_740_993)),
        Some(dec!(9_007_199_254_740_992)),
    );
    assert_eq!(precision.amount, Some(dec!(1)));
    let overflow = safe_add(1e308, 1e308);
    assert!(overflow.is_infinite());
    assert_eq!(format::intl_fixed(f64::INFINITY, 2), f64::INFINITY);
    assert!(calculate_composition_percentage(1e308, 1e308).is_finite());
}

#[test]
fn chart_percentages_match_component_conditions() {
    assert_eq!(chart_percentages(&[]), [] as [Option<f64>; 0]);
    assert_eq!(chart_percentages(&[0.0, 0.0]), [] as [Option<f64>; 0]);
    let percentages = chart_percentages(&[250_000.0, 600_000.0]);
    assert_eq!(percentages.len(), 2);
    let total = 850_000.0;
    assert_eq!(
        percentages,
        vec![
            Some(250_000.0 / total * 100.0),
            Some(600_000.0 / total * 100.0),
        ]
    );
    // 取得額にマイナスが混ざっても帯の幅が負や 100% 超にならないよう絶対値で割る
    let mixed = chart_percentages(&[-100_000.0, 300_000.0]);
    assert_eq!(mixed, vec![Some(25.0), Some(75.0)]);
}

#[test]
fn largest_remainder_percents_sum_to_100() {
    // 99% になる例(3等分を整数%にすると 33*3=99)
    let thirds = largest_remainder_percents(&[1.0, 1.0, 1.0], 0);
    assert_eq!(thirds.iter().sum::<f64>(), 100.0);
    // 101% になる例を最大剰余法で 100% にそろえる
    let up = largest_remainder_percents(&[2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0], 0);
    assert_eq!(up.iter().sum::<f64>(), 100.0);
    // 0 件・1 件
    assert_eq!(largest_remainder_percents(&[], 0), Vec::<f64>::new());
    assert_eq!(largest_remainder_percents(&[500.0], 0), vec![100.0]);
    // 小数1桁でも合計 100%
    let one_decimal = largest_remainder_percents(&[1.0, 1.0, 1.0], 1);
    let sum: f64 = one_decimal.iter().sum();
    assert!((sum - 100.0).abs() < 1e-9, "{one_decimal:?}");
}

#[test]
fn missing_markers_are_not_parsed_as_amounts() {
    for marker in [
        "",
        "-",
        "—",
        "ー",
        "--",
        "n/a",
        "N/A",
        "null",
        "undefined",
        "  -  ",
    ] {
        assert_eq!(
            to_finite_amount(&Value::String(marker.to_string())),
            None,
            "{marker}"
        );
    }
    assert_eq!(
        to_finite_amount(&Value::String("1,180,000".to_string())),
        Some(1_180_000.0)
    );
    assert_eq!(to_finite_amount(&Value::Null), None);
}

#[test]
fn security_normalization_covers_code_and_name_cases() {
    assert_eq!(normalize_security_code(" 9905: 架空ゲーム "), "9905");
    assert_eq!(normalize_security_code("9904: 架空自動車"), "9904");
    assert_eq!(normalize_security_code("brk.b"), "BRK.B");
    assert_eq!(normalize_security_code("  "), "");
    assert_eq!(normalize_security_code(""), "");
    assert_eq!(normalize_display_name("ＸＹＺ"), "XYZ");
    assert_eq!(normalize_display_name("架空自動車"), "架空自動車");
}

proptest::proptest! {
    #[test]
    fn prop_composition_percentages_sum_to_100(
        values in proptest::collection::vec(0.0001f64..1_000_000.0f64, 1..8usize),
    ) {
        let percentages = composition_percentages(&values);
        proptest::prop_assert_eq!(percentages.len(), values.len());
        let sum: f64 = percentages.iter().sum();
        proptest::prop_assert!(
            (sum - 100.0).abs() <= 0.006 * percentages.len().to_f64().unwrap_or(f64::MAX) + 1e-9,
            "sum={sum}"
        );
    }

    #[test]
    fn prop_to_finite_amount(
        value in -1e15f64..1e15f64,
        marker in proptest::sample::select(vec![
            "", "-", "—", "ー", "--", "n/a", "N/A", "null", "undefined",
        ]),
    ) {
        proptest::prop_assert_eq!(to_finite_amount(&json!(value)), Some(value));
        let text = value.to_string();
        proptest::prop_assert_eq!(
            to_finite_amount(&json!(text)),
            Some(text.parse::<f64>().unwrap())
        );
        proptest::prop_assert_eq!(to_finite_amount(&json!(marker)), None);
        proptest::prop_assert_eq!(to_finite_amount(&json!(true)), None);
        proptest::prop_assert_eq!(to_finite_amount(&json!([1, 2])), None);
        proptest::prop_assert_eq!(to_finite_amount(&Value::Null), None);
        // "1e999" / "inf" / "NaN" は f64 にはパースされるが非有限なので欠損扱い
        for text in ["1e999", "-1e999", "inf", "-inf", "NaN"] {
            proptest::prop_assert_eq!(to_finite_amount(&json!(text)), None, "text={}", text);
        }
    }

    #[test]
    fn prop_calculate_valuation(
        market in proptest::option::of(-1_000_000_000_000_000i64..1_000_000_000_000_000i64),
        purchase in proptest::option::of(-1_000_000_000_000_000i64..1_000_000_000_000_000i64),
    ) {
        let market = market.map(|value| Decimal::new(value, 2));
        let purchase = purchase.map(|value| Decimal::new(value, 2));
        let result = calculate_valuation(market, purchase);
        let Some((market, purchase)) = market.zip(purchase) else {
            proptest::prop_assert_eq!(result.amount, None);
            proptest::prop_assert_eq!(result.rate, None);
            return Ok(());
        };
        let amount = shared::price::yen(market - purchase);
        proptest::prop_assert_eq!(result.amount, Some(amount));
        if purchase.is_zero() {
            proptest::prop_assert_eq!(result.rate, None);
        } else {
            let rate = result.rate.expect("nonzero purchase must produce a rate");
            let amount = amount.to_f64().unwrap();
            let reconstructed = rate * purchase.to_f64().unwrap() / 100.0;
            proptest::prop_assert!(
                (reconstructed - amount).abs() <= 1e-6 * amount.abs().max(1.0),
                "rate={rate} purchase={purchase} amount={amount}"
            );
        }
    }

    #[test]
    fn prop_chart_percentages(
        values in proptest::collection::vec(-1e6f64..1e6f64, 0..8usize),
    ) {
        let result = chart_percentages(&values);
        let total: f64 = values.iter().map(|v| v.abs()).sum();
        if total == 0.0 {
            proptest::prop_assert!(result.is_empty());
        } else {
            let in_range = result
                .iter()
                .all(|p| matches!(p, Some(v) if (0.0..=100.0).contains(v)));
            let expected: Vec<Option<f64>> =
                values.iter().map(|v| Some(v.abs() / total * 100.0)).collect();
            proptest::prop_assert_eq!(result, expected);
            proptest::prop_assert!(in_range);
        }
    }

    #[test]
    fn prop_normalize_security_code(input in ".*") {
        let output = normalize_security_code(&input);
        let expected: String = input
            .trim()
            .split([':', '：'])
            .next()
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_uppercase();
        proptest::prop_assert_eq!(output.clone(), expected);
        proptest::prop_assert!(!output.chars().any(char::is_whitespace));
        proptest::prop_assert_eq!(output.clone(), output.to_uppercase());
    }

    #[test]
    #[expect(clippy::float_cmp, reason = "the property requires exact equality")]
    fn prop_kpi_empty_dividend_map(
        holdings in proptest::collection::vec(
            ("[0-9]{4}", 0.0f64..1e5f64, 0.0f64..1e8f64),
            0..8usize
        ),
    ) {
        let holdings: Vec<KpiHolding> = holdings
            .into_iter()
            .map(|(security_code, shares, total_purchase_amount)| KpiHolding {
                security_code,
                shares,
                total_purchase_amount,
            })
            .collect();
        let kpi = calculate_portfolio_kpi(&holdings, &HashMap::new());
        proptest::prop_assert_eq!(kpi.holdings_count, holdings.len());
        proptest::prop_assert_eq!(kpi.total_annual_dividends, None);
        proptest::prop_assert_eq!(kpi.dividend_yield, None);
        let expected_purchase = holdings
            .iter()
            .fold(0.0, |sum, item| safe_add(sum, item.total_purchase_amount));
        proptest::prop_assert_eq!(kpi.total_purchase_amount, expected_purchase);
    }
}

#[test]
fn apply_order_maps_sorted_index_to_rows() {
    let rows = vec!["a", "b", "c"];
    assert_eq!(apply_order(&rows, vec![2, 0]), vec!["c", "a"]);
    let empty: Vec<String> = Vec::new();
    assert_eq!(apply_order(&empty, Vec::new()), Vec::<String>::new());
}

#[test]
fn combined_prefers_sum_then_either_side() {
    let (stock, fund) = (Some(dec!(10)), Some(dec!(20)));
    assert_eq!(combined(stock, fund), Some(dec!(30)));
    assert_eq!(combined(stock, None), stock);
    assert_eq!(combined(None, fund), fund);
    assert_eq!(combined(None, None), None);
}

#[test]
fn stock_yen_rounding_sums_each_profit_with_fractional_costs() {
    let mut a = asset_balance::balance_row(1);
    a.current_price = dec!(100.5);
    a.shares = dec!(3);
    a.total_purchase_amount = dec!(300.5);
    let mut b = a.clone();
    b.shares = dec!(5);
    b.total_purchase_amount = dec!(500.5);
    let total = stock_summary(&[&a, &b], None);
    assert_eq!(total.market, Some(dec!(805)));
    assert_eq!(total.purchase, dec!(801));
    assert_eq!(total.profit, Some(dec!(5)));
    assert_eq!(total.profit_rate(), profit_rate(dec!(5), dec!(801)));
    let summary = stock_summary_from_rows([&a, &b]);
    assert_eq!(stock_summary(&[&a], Some(&summary)), total);
}

#[test]
fn stock_yen_rounding_uses_the_same_rate_for_rows_and_summary() {
    let mut a = asset_balance::balance_row(1);
    a.current_price = dec!(100.5);
    a.shares = dec!(3);
    a.total_purchase_amount = dec!(300);
    let mut b = a.clone();
    b.shares = dec!(5);
    b.total_purchase_amount = dec!(500);
    let total = stock_summary(&[&a, &b], None);
    assert_eq!(total.market, Some(dec!(805)));
    assert_eq!(total.profit, Some(dec!(5)));
    assert_eq!(total.profit_rate(), Some(0.625));
    let summary = AssetBalanceSummary {
        total_market_value: dec!(805),
        priced_market_value: dec!(805),
        priced_purchase_amount: dec!(800),
        total_profit_loss: Some(dec!(5)),
        ..Default::default()
    };
    let truncated = stock_summary(&[&a], Some(&summary));
    assert_eq!(truncated.market, total.market);
    assert_eq!(truncated.profit, total.profit);
    assert_eq!(truncated.profit_rate(), total.profit_rate());
    let loss = holding_valuation(&priced(dec!(3), dec!(100.5), dec!(303)));
    assert_eq!(loss.market_value, Some(dec!(302)));
    assert_eq!(loss.profit_loss.amount, Some(dec!(-1)));
    assert_eq!(loss.profit_loss.rate, profit_rate(dec!(-1), dec!(303)));
}

#[test]
fn stock_summary_preserves_daily_change_fractions_and_skips_missing_prices() {
    let row = |price, shares, purchase| {
        let mut row = asset_balance::balance_row(1);
        row.current_price = price;
        row.shares = shares;
        row.total_purchase_amount = purchase;
        row
    };
    let mut first = row(dec!(0.1), dec!(3), dec!(0.1));
    first.price_as_of = Some("2026-10-10".to_string());
    first.prev_close = Some(dec!(0.2));
    first.daily_change = dec!(-0.1);
    let mut without_prev_close = row(dec!(0.2), dec!(1), dec!(0.2));
    without_prev_close.price_as_of = Some("2026-10-10".to_string());
    without_prev_close.prev_close = None;
    without_prev_close.daily_change = dec!(5);
    let mut without_price = row(dec!(0), dec!(10), dec!(0));
    without_price.price_as_of = None;
    without_price.daily_change = dec!(0);
    assert_eq!(
        super::stock_summary(&[&first, &without_prev_close, &without_price], None),
        ValuationTotals {
            market: Some(dec!(0)),
            purchase: dec!(0.3),
            priced_purchase: dec!(0.3),
            profit: Some(dec!(0)),
            daily_change: Some(dec!(-0.3)),
        }
    );
    assert_eq!(
        super::stock_summary(&[&without_prev_close], None).daily_change,
        None
    );
}

#[test]
fn stock_summary_does_not_count_unpriced_purchase_as_loss() {
    let row = |price, purchase| {
        let mut row = asset_balance::balance_row(1);
        row.current_price = price;
        row.shares = dec!(100);
        row.total_purchase_amount = purchase;
        row
    };
    let rows = [row(dec!(120), dec!(10000)), row(dec!(0), dec!(50000))];
    let totals = super::stock_summary(&rows.each_ref(), None);
    assert_eq!(totals.market, Some(dec!(12000)));
    assert_eq!(totals.purchase, dec!(60000));
    assert_eq!(totals.profit, Some(dec!(2000)));
    assert_eq!(totals.profit_rate(), Some(20.0));
}

#[test]
fn totals_stay_missing_when_no_holding_has_a_price() {
    let mut row = asset_balance::balance_row(1);
    row.current_price = dec!(0);
    row.total_purchase_amount = dec!(50000);
    let api_totals = AssetBalanceSummary {
        total_purchase_amount: dec!(50000),
        ..Default::default()
    };
    for stock in [
        super::stock_summary(&[&row], None),
        super::stock_summary(&[], Some(&api_totals)),
    ] {
        let without_funds = stock.combine(fund_summary(&[], None));
        assert_eq!(without_funds.market, None);
        assert_eq!(without_funds.profit, None);
        assert_eq!(without_funds.profit_rate(), None);
        assert_eq!(without_funds.purchase, dec!(50000));

        let fund = asset_balance::fund_row("300", "-5", None);
        let with_fund = stock.combine(fund_summary(&[&fund], None));
        assert_eq!(with_fund.market, Some(dec!(300)));
        assert_eq!(with_fund.profit, Some(dec!(-5)));
    }
}

#[test]
fn stock_summary_uses_daily_change_availability_across_all_pages() {
    let summary = AssetBalanceSummary {
        has_missing_daily_change: true,
        daily_change_count: Some(0),
        total_market_value: dec!(60000),
        priced_market_value: dec!(60000),
        ..Default::default()
    };
    assert_eq!(super::stock_summary(&[], Some(&summary)).daily_change, None);
    let partial = AssetBalanceSummary {
        daily_change_count: Some(1),
        ..summary
    };
    assert_eq!(
        super::stock_summary(&[], Some(&partial)).daily_change,
        Some(dec!(0))
    );
}

#[test]
fn stock_summary_prefers_api_totals() {
    let summary = AssetBalanceSummary {
        total_market_value: dec!(1200),
        total_purchase_amount: dec!(51000),
        priced_market_value: dec!(1200),
        priced_purchase_amount: dec!(1000),
        total_daily_change: dec!(-15),
        ..Default::default()
    };
    assert_eq!(
        super::stock_summary(&[&asset_balance::balance_row(1)], Some(&summary)),
        ValuationTotals {
            market: Some(dec!(1200)),
            purchase: dec!(51000),
            priced_purchase: dec!(1000),
            profit: Some(dec!(200)),
            daily_change: Some(dec!(-15)),
        }
    );
}

#[test]
fn missing_price_excludes_fund_from_valuation_but_not_purchase() {
    let priced = asset_balance::fund_row("1200", "200", None);
    for (price, profit) in [(dec!(0), "-1000000"), (dec!(0), "0"), (dec!(-1), "20")] {
        let mut missing = asset_balance::fund_row("0", profit, Some(10));
        missing.base_price = price;
        missing.nav_is_latest = true;
        missing.shares = dec!(1000000);
        missing.total_purchase_amount = dec!(1000000);
        let total = fund_summary(&[&priced, &missing], None);
        assert_eq!(total.purchase, dec!(1001000));
        assert_eq!(total.profit, Some(dec!(200)));
        assert_eq!(total.profit_rate(), Some(20.0));
        assert_eq!(total.daily_change, None);
        let only = fund_summary(&[&missing], None);
        assert_eq!(
            (only.market, only.profit, only.profit_rate()),
            (None, None, None)
        );
    }
}

#[test]
fn fund_summary_uses_only_priced_cost_from_api_when_rows_are_truncated() {
    let mut summary = FundBalanceSummary {
        total_purchase_amount: dec!(1001000),
        total_market_value: dec!(1200),
        priced_purchase_amount: Some(dec!(1000)),
        latest_nav_count: 1,
        total_daily_change: dec!(5),
        ..Default::default()
    };
    let total = fund_summary(&[], Some(&summary));
    assert_eq!(total.purchase, dec!(1001000));
    assert_eq!(total.profit, Some(dec!(200)));
    assert_eq!(total.profit_rate(), Some(20.0));

    assert_eq!(total.daily_change, Some(dec!(5)));
    summary.latest_nav_count = 0;
    summary.total_daily_change = Decimal::ZERO;
    summary.priced_purchase_amount = None;
    summary.total_market_value = Decimal::ZERO;
    let missing = fund_summary(&[], Some(&summary));
    assert_eq!(missing.daily_change, None);
    assert_eq!(missing.market, None);
    assert_eq!(missing.profit, None);
    assert_eq!(missing.profit_rate(), None);
}

#[test]
fn fund_summary_uses_rows_when_no_fallback() {
    let rows = [
        asset_balance::fund_row("100.1", "10.2", None),
        asset_balance::fund_row("300.2", "-5.1", None),
    ];
    assert_eq!(
        fund_summary(&rows.iter().collect::<Vec<_>>(), None),
        ValuationTotals {
            market: Some(dec!(400.3)),
            purchase: dec!(2000),
            priced_purchase: dec!(2000),
            profit: Some(dec!(5.1)),
            daily_change: None,
        }
    );
}

#[test]
fn fund_summary_weights_daily_change_by_shares_and_skips_pending() {
    let mut latest = asset_balance::fund_row("100", "0", Some(100));
    latest.shares = dec!(20000);
    latest.nav_is_latest = true;
    let mut pending = latest.clone();
    pending.nav_is_latest = false;
    let mut without_change = latest.clone();
    without_change.base_price_day_change = None;
    assert_eq!(
        fund_summary(&[&latest, &latest, &pending, &without_change], None).daily_change,
        Some(dec!(400))
    );
    assert_eq!(fund_summary(&[&pending], None).daily_change, None);
}

#[test]
fn valuation_totals_combine_sums_amounts_and_keeps_either_daily_change() {
    let stock = ValuationTotals {
        market: Some(dec!(1200)),
        purchase: dec!(1000),
        priced_purchase: dec!(1000),
        profit: Some(dec!(200)),
        daily_change: None,
    };
    let fund = ValuationTotals {
        market: Some(dec!(300)),
        purchase: dec!(600),
        priced_purchase: dec!(600),
        profit: Some(dec!(-300)),
        daily_change: Some(dec!(-15)),
    };
    let all = stock.combine(fund);
    assert_eq!(
        all,
        ValuationTotals {
            market: Some(dec!(1500)),
            purchase: dec!(1600),
            priced_purchase: dec!(1600),
            profit: Some(dec!(-100)),
            daily_change: Some(dec!(-15)),
        }
    );
    assert_eq!(all.profit_rate(), Some(-6.25));
    let without_purchase = ValuationTotals {
        priced_purchase: dec!(0),
        ..all
    };
    assert_eq!(without_purchase.profit_rate(), None);
}
