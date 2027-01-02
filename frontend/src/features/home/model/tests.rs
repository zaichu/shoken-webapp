use super::*;
use crate::features::dividend_per_share::DividendMaps;
use rust_decimal_macros::dec;

fn stock(code: &str, name: &str, shares: i64, price: i64, purchase: i64) -> AssetBalance {
    serde_json::from_value(serde_json::json!({
        "id": format!("stock-{code}"),
        "security_code": code,
        "security_name": name,
        "shares": shares,
        "average_purchase_price": purchase / shares,
        "total_purchase_amount": purchase,
        "current_price": price,
        "daily_change": 0,
        "price_as_of": "2026-10-17",
        "prev_close": price,
        "created_at": ""
    }))
    .unwrap()
}

fn fund(name: &str, account: &str, market: i64, pnl: i64) -> FundBalance {
    serde_json::from_value(serde_json::json!({
        "id": format!("fund-{name}"),
        "fund_name": name,
        "dividends_course": null,
        "account": account,
        "shares": 1000,
        "average_purchase_price": 100,
        "total_purchase_amount": market - pnl,
        "base_price": 110,
        "base_price_day_change": null,
        "base_price_month_change": null,
        "market_value": market,
        "profit_loss": pnl,
        "profit_loss_rate": 5.5,
        "total_return": null,
        "price_as_of": "2026-10-17",
        "created_at": ""
    }))
    .unwrap()
}

fn dividend(date: &str, net: i64) -> Dividend {
    dividend_with_tax(date, net, net * 5 / 4, net / 4)
}

fn dividend_with_tax(date: &str, net: i64, before: i64, tax: i64) -> Dividend {
    dividend_for("9999", "国内株式", "架空工業", date, net, before, tax)
}

fn dividend_for(
    code: &str,
    product: &str,
    name: &str,
    date: &str,
    net: i64,
    before: i64,
    tax: i64,
) -> Dividend {
    serde_json::from_value(serde_json::json!({
        "id": format!("div-{code}-{date}-{net}"),
        "settlement_date": date,
        "product": product,
        "account": "特定",
        "security_code": code,
        "security_name": name,
        "unit_price": 1,
        "shares": 1,
        "dividends_before_tax": before,
        "taxes": tax,
        "net_amount_received": net,
        "created_at": ""
    }))
    .unwrap()
}

fn maps_with(code: &str, annual: f64, interim: Option<f64>, final_: Option<f64>) -> DividendMaps {
    let mut maps = DividendMaps::default();
    maps.per_share.insert(code.to_string(), annual);
    if let Some(value) = interim {
        maps.interim_per_share.insert(code.to_string(), value);
    }
    if let Some(value) = final_ {
        maps.final_per_share.insert(code.to_string(), value);
    }
    maps.status.insert(code.to_string(), "ok".to_string());
    maps.responded = true;
    maps
}

#[test]
fn merged_asset_summary_combines_stock_and_fund() {
    let stock = AssetBalanceSummary {
        total_market_value: dec!(1_000_000),
        total_purchase_amount: dec!(800_000),
        total_daily_change: dec!(10_000),
        priced_market_value: dec!(600_000),
        priced_purchase_amount: dec!(500_000),
        has_missing_daily_change: false,
        total_profit_loss: Some(dec!(100_001)),
        daily_change_count: None,
    };
    let fund = FundBalanceSummary {
        priced_purchase_amount: Some(dec!(250_000)),
        total_market_value: dec!(300_000),
        total_purchase_amount: dec!(250_000),
        total_daily_change: dec!(2_000),
        latest_nav_count: 1,
        pending_nav_count: 0,
        nav_status: shared::domain::FundNavStatus::default(),
    };
    let merged = merged_asset_summary(Some(&stock), Some(&fund)).unwrap();
    assert_eq!(merged.total_market_value, dec!(1_300_000));
    assert_eq!(merged.total_purchase_amount, dec!(1_050_000));
    assert_eq!(merged.priced_market_value, dec!(900_000));
    assert_eq!(merged.priced_purchase_amount, dec!(750_000));
    assert_eq!(merged.total_profit_loss, Some(dec!(150_001)));

    // ファンド欠損時は株式のみ、両方欠損なら「集計なし」
    let only_stock = merged_asset_summary(Some(&stock), None).unwrap();
    assert_eq!(only_stock.total_market_value, dec!(1_000_000));
    assert!(merged_asset_summary(None, None).is_none());
}

#[test]
fn merged_daily_change_treats_missing_fund_nav_as_unknown() {
    let stock = AssetBalanceSummary {
        total_market_value: dec!(1_000_000),
        total_purchase_amount: dec!(800_000),
        total_daily_change: dec!(30),
        priced_market_value: dec!(1_000_000),
        priced_purchase_amount: dec!(800_000),
        has_missing_daily_change: false,
        total_profit_loss: None,
        daily_change_count: None,
    };
    let no_nav = FundBalanceSummary {
        priced_purchase_amount: Some(dec!(250_000)),
        total_market_value: dec!(300_000),
        total_purchase_amount: dec!(250_000),
        total_daily_change: dec!(0),
        latest_nav_count: 0,
        pending_nav_count: 0,
        nav_status: shared::domain::FundNavStatus::default(),
    };
    // 取得件数が0なら投信分は欠測。株式分だけ出す
    assert_eq!(
        merged_daily_change(Some(&stock), true, Some(&no_nav)),
        Some(dec!(30))
    );
    let with_nav = FundBalanceSummary {
        priced_purchase_amount: Some(dec!(250_000)),
        total_market_value: dec!(300_000),
        total_purchase_amount: dec!(250_000),
        total_daily_change: dec!(20),
        latest_nav_count: 2,
        pending_nav_count: 0,
        nav_status: shared::domain::FundNavStatus::default(),
    };
    assert_eq!(
        merged_daily_change(Some(&stock), true, Some(&with_nav)),
        Some(dec!(50))
    );
    // 株式0件の正常応答(ゼロ集計)は欠測扱い。投信も欠測なら全体も欠測
    let empty_stock = AssetBalanceSummary {
        total_daily_change: dec!(0),
        ..stock
    };
    assert_eq!(
        merged_daily_change(Some(&empty_stock), false, Some(&no_nav)),
        None
    );
    // 株式がなく投信も欠測なら全体も欠測
    assert_eq!(merged_daily_change(None, false, Some(&no_nav)), None);
    assert_eq!(merged_daily_change(None, false, None), None);
}

#[test]
fn daily_change_distinguishes_missing_closes_from_flat_prices() {
    let mut missing = self::stock("9901", "架空工業", 100, 600, 50_000);
    missing.prev_close = None;
    let summary = asset_balance::stock_summary_from_rows(std::slice::from_ref(&missing));
    assert_eq!(super::merged_daily_change(Some(&summary), true, None), None);

    let mut priced = self::stock("9902", "架空商事", 100, 600, 50_000);
    for change in [dec!(0), dec!(10)] {
        priced.daily_change = change;
        priced.prev_close = Some(priced.current_price - change);
        let summary = asset_balance::stock_summary_from_rows(&[missing.clone(), priced.clone()]);
        assert_eq!(summary.daily_change_count, Some(1));
        assert_eq!(
            super::merged_daily_change(Some(&summary), true, None),
            Some(change * priced.shares)
        );
    }
}

#[test]
fn missing_price_is_excluded_from_home_and_rankings() {
    let mut missing = fund("未公表", "特定", 0, -1_000_000);
    missing.base_price = dec!(0);
    let mut funds = [missing, fund("架空投信", "一般", 3_453_694, 566_690)];
    for row in &mut funds {
        row.nav_is_latest = true;
        row.base_price_day_change = Some(dec!(10));
    }
    let mut holding = stock("9907", "架空未取得", 200, 0, 100_000);
    holding.daily_change = dec!(10);
    let stocks = [holding];
    let summary = fund_summary_from_rows(&funds);
    assert_eq!(summary.latest_nav_count, 1);
    let merged = merged_asset_summary(
        Some(&asset_balance::stock_summary_from_rows(&stocks)),
        Some(&summary),
    )
    .unwrap();
    assert_eq!(merged.total_purchase_amount, dec!(3_987_004));
    assert_eq!(merged.priced_purchase_amount, dec!(2_887_004));
    assert_eq!(merged.total_market_value, dec!(3_453_694));
    assert_eq!(merged.total_daily_change, dec!(1));
    assert_eq!(holding_pnls(&stocks, &funds).len(), 1);
}

#[test]
fn stock_yen_rounding_matches_home_summary_and_rankings() {
    let mut rows = [
        stock("9911", "架空端数工業", 3, 100, 300),
        stock("9912", "架空端数商事", 5, 100, 500),
    ];
    for row in &mut rows {
        row.current_price = dec!(100.5);
        row.daily_change = dec!(10);
        row.prev_close = Some(dec!(90.5));
    }
    let stock = asset_balance::stock_summary_from_rows(&rows);
    let merged = merged_asset_summary(Some(&stock), None).unwrap();
    let valuation = asset_balance::summary_valuation(&merged);
    assert_eq!(merged.total_market_value, dec!(805));
    assert_eq!(valuation.profit_loss.amount, Some(dec!(5)));
    assert_eq!(valuation.profit_loss.rate, Some(0.625));
    let daily =
        crate::ui::summary::daily_rate(valuation.market_value, Some(merged.total_daily_change));
    assert_eq!(daily, asset_balance::profit_rate(dec!(80), dec!(725)));
    let ranking = holding_pnls(&rows, &[]);
    assert_eq!(
        ranking[0].rate,
        asset_balance::profit_rate(dec!(2), dec!(300))
    );
    assert_eq!(ranking[1].rate, Some(0.6));
}

#[test]
fn row_summaries_skip_unpriced_stocks() {
    let rows = vec![
        stock("1111", "A", 100, 200, 20_000),
        stock("2222", "B", 100, 0, 30_000),
    ];
    let summary = asset_balance::stock_summary_from_rows(&rows);
    assert_eq!(summary.total_market_value, dec!(20_000));
    assert_eq!(summary.priced_market_value, dec!(20_000));
    // 価格なし行は取得総額の合計だけには残る
    assert_eq!(summary.total_purchase_amount, dec!(50_000));
    assert_eq!(summary.priced_purchase_amount, dec!(20_000));
}

#[test]
fn monthly_totals_sum_settlement_months() {
    let rows = vec![
        dividend("2025-01-15", 1000),
        dividend("2025-01-20", 2000),
        dividend("2025-03-10", 3000),
        dividend("2025-12-25", 5000),
    ];
    let totals = monthly_net_totals(&rows);
    assert_eq!(totals[0], dec!(3000));
    assert_eq!(totals[2], dec!(3000));
    assert_eq!(totals[11], dec!(5000));
}

#[test]
fn dividend_card_keeps_monthly_current_and_previous_values() {
    let current = vec![dividend("2026-03-10", 12000), dividend("2026-09-15", 8000)];
    let previous = vec![
        dividend("2025-02-10", 5000),
        dividend("2025-06-10", 3000),
        dividend("2025-11-10", 9000),
        dividend("2025-12-10", 1000),
    ];
    let card = build_dividend_card(&current, Some(&previous), &[], &[], None, 1);
    assert_eq!(card.received, dec!(20000));
    assert!(card.forecast_net.is_none());
    assert!(card.progress.is_none());
    assert_eq!(card.current_monthly[8], dec!(8000));
    assert_eq!(card.previous_monthly.unwrap()[11], dec!(1000));
}

#[test]
fn dividend_card_applies_effective_tax_rate() {
    let stocks = vec![stock("1111", "A", 100, 0, 10_000)];
    let previous = vec![
        dividend_for("1111", "国内株式", "A", "2025-06-10", 800, 1000, 200),
        dividend_for("1111", "国内株式", "A", "2025-12-10", 800, 1000, 200),
    ];
    let maps = maps_with("1111", 100.0, Some(40.0), Some(60.0));
    let card = build_dividend_card(&[], Some(&previous), &stocks, &[], Some(&maps), 1);
    assert_eq!(card.forecast_net, Some(8_000.0));
    let card = build_dividend_card(&[], Some(&[]), &[], &[], None, 1);
    assert!(card.forecast_net.is_none());
}

#[test]
fn effective_tax_rate_blends_accounts() {
    let taxed = dividend_with_tax("2026-01-10", 800, 1000, 200);
    let nisa = dividend_with_tax("2026-01-11", 500, 500, 0);
    let rate = effective_tax_rate(&[taxed], &[nisa]).unwrap();
    assert_eq!(rate, dec!(200) / dec!(1500));
    assert!(effective_tax_rate(&[], &[]).is_none());
}

#[test]
fn dividend_card_handles_empty_and_zero() {
    let card = build_dividend_card(&[], Some(&[]), &[], &[], None, 1);
    assert_eq!(card.received, dec!(0));
    assert!(card.forecast_net.is_none());
    assert!(card.progress.is_none());
    assert_eq!(card.previous_monthly, Some([Decimal::ZERO; 12]));
}

#[test]
fn dividend_card_hides_yoy_when_previous_fetch_failed() {
    let card = build_dividend_card(&[dividend("2026-03-10", 12000)], None, &[], &[], None, 1);
    assert_eq!(card.previous_monthly, None);
    assert_eq!(card.current_monthly[2], dec!(12000));
}

#[test]
fn calendar_forecast_sums_received_and_remaining() {
    let stocks = vec![stock("1111", "A", 100, 0, 10_000)];
    let previous = vec![
        dividend_for("1111", "国内株式", "A", "2025-06-10", 2400, 3000, 600),
        dividend_for("1111", "国内株式", "A", "2025-12-10", 5600, 7000, 1400),
    ];
    let maps = maps_with("1111", 100.0, Some(30.0), Some(70.0));
    let card = build_dividend_card(&[], Some(&previous), &stocks, &[], Some(&maps), 1);
    assert_eq!(card.received, dec!(0));
    assert_eq!(card.forecast_net, Some(8_000.0));
    assert_eq!(card.progress, Some(0.0));
}

#[test]
fn calendar_forecast_skips_received_rounds() {
    let stocks = vec![stock("1111", "A", 100, 0, 10_000)];
    let current = vec![dividend_for(
        "1111",
        "国内株式",
        "A",
        "2026-06-10",
        2400,
        3000,
        600,
    )];
    let previous = vec![
        dividend_for("1111", "国内株式", "A", "2025-06-10", 2400, 3000, 600),
        dividend_for("1111", "国内株式", "A", "2025-12-10", 5600, 7000, 1400),
    ];
    let maps = maps_with("1111", 100.0, Some(30.0), Some(70.0));
    let card = build_dividend_card(&current, Some(&previous), &stocks, &[], Some(&maps), 7);
    assert_eq!(card.received, dec!(2400));
    // 3月決算を既定にするため6月は期末・12月は中間。6月分を受け取り済みなら残りは12月の中間だけ
    assert_eq!(card.forecast_net, Some(4_800.0));
    assert_eq!(card.progress, Some(0.5));
}

#[test]
fn calendar_forecast_distinguishes_missing_estimates_from_zero_and_cached_values() {
    let stocks = [self::stock("9999", "架空工業", 100, 600, 50_000)];
    let current = [self::dividend("2026-06-10", 2400)];
    let previous = [
        self::dividend("2025-06-10", 2400),
        self::dividend("2025-12-10", 2400),
    ];
    for (status, annual, expected) in [
        ("ok", Some(60.0), (Some(4800.0), Some(0.5))),
        ("zero", None, (Some(2400.0), Some(1.0))),
        ("pending", None, (None, None)),
        ("unknown", None, (None, None)),
        ("error", None, (Some(4800.0), Some(0.5))),
        ("error", Some(60.0), (Some(4800.0), Some(0.5))),
        ("error", Some(0.0), (Some(2400.0), Some(1.0))),
    ] {
        let mut maps = DividendMaps::default();
        maps.status.insert("9999".into(), status.into());
        if let Some(value) = annual {
            maps.per_share.insert("9999".into(), value);
        }
        let card =
            super::build_dividend_card(&current, Some(&previous), &stocks, &[], Some(&maps), 7);
        assert_eq!(card.received, dec!(2400));
        assert_eq!(
            (card.forecast_net, card.progress),
            expected,
            "{status} {annual:?}"
        );
    }
}

#[test]
fn calendar_forecast_combines_prior_etf_payments_with_stock_estimates() {
    let stocks = [
        self::stock("9901", "架空ETF", 50, 600, 30_000),
        self::stock("9902", "新規ETF", 20, 600, 12_000),
        self::stock("9999", "架空工業", 100, 600, 60_000),
    ];
    let etf = |date, gross| {
        self::dividend_for(
            "9901",
            "国内株式",
            "架空ETF",
            date,
            gross * 4 / 5,
            gross,
            gross / 5,
        )
    };
    let current = [etf("2026-07-01", 3000)];
    let previous = [
        etf("2025-06-01", 1000),
        etf("2025-07-01", 2000),
        etf("2025-12-01", 500),
        etf("2025-12-15", 1000),
        self::dividend("2025-07-10", 4000),
    ];
    let mut maps = self::maps_with("9999", 15.0, None, None);
    maps.status.insert("9902".into(), "error".into());
    let waiting =
        super::build_dividend_card(&current, Some(&previous), &stocks, &[], Some(&maps), 7);
    assert_eq!((waiting.forecast_net, waiting.progress), (None, None));

    maps.status.insert("9901".into(), "error".into());
    let card = super::build_dividend_card(&current, Some(&previous), &stocks, &[], Some(&maps), 7);
    assert_eq!(card.received, dec!(2400));
    assert_eq!(card.forecast_net, Some(4800.0));
    assert_eq!(card.progress, Some(0.5));
}

#[test]
fn calendar_forecast_needs_previous_records_but_not_estimates_for_paid_rounds() {
    let stocks = [self::stock("9999", "架空工業", 100, 600, 50_000)];
    let current = [self::dividend("2026-07-10", 2400)];
    let mut maps = self::maps_with("9999", 60.0, None, None);
    let failed = super::build_dividend_card(&current, None, &stocks, &[], Some(&maps), 7);
    assert_eq!(failed.received, dec!(2400));
    assert_eq!((failed.forecast_net, failed.progress), (None, None));

    maps.per_share.clear();
    maps.status.insert("9999".into(), "pending".into());
    let previous = [self::dividend("2025-07-10", 2400)];
    let paid = super::build_dividend_card(&current, Some(&previous), &stocks, &[], Some(&maps), 7);
    assert_eq!(
        (paid.forecast_net, paid.progress),
        (Some(2400.0), Some(1.0))
    );
}

#[test]
fn calendar_forecast_december_fiscal_uses_early_final() {
    let stocks = vec![stock("1111", "A", 100, 0, 10_000)];
    let previous = vec![
        dividend_for("1111", "国内株式", "A", "2025-03-10", 5600, 7000, 1400),
        dividend_for("1111", "国内株式", "A", "2025-09-10", 2400, 3000, 600),
    ];
    let maps = maps_with("1111", 100.0, Some(30.0), Some(70.0));
    let card = build_dividend_card(&[], Some(&previous), &stocks, &[], Some(&maps), 1);
    // 12月決算も3月入金が期末・9月入金が中間で並びが同じため合計は変わらない
    assert_eq!(card.forecast_net, Some(8_000.0));
}

#[test]
fn calendar_forecast_march_final_only_skips_zero_interim() {
    let stocks = vec![stock("1111", "A", 100, 0, 10_000)];
    let previous = vec![dividend_for(
        "1111",
        "国内株式",
        "A",
        "2025-06-10",
        4000,
        5000,
        1000,
    )];
    // 期末のみの3月決算は FDiv2Q が 0 で返る。6月入金を期末に割り付けないと残りが 0 円になる
    let maps = maps_with("1111", 50.0, Some(0.0), Some(50.0));
    let card = build_dividend_card(&[], Some(&previous), &stocks, &[], Some(&maps), 1);
    assert_eq!(card.forecast_net, Some(4_000.0));
}

#[test]
fn calendar_forecast_skips_past_months() {
    let stocks = vec![stock("1111", "A", 100, 0, 10_000)];
    let previous = vec![
        dividend_for("1111", "国内株式", "A", "2025-06-10", 2400, 3000, 600),
        dividend_for("1111", "国内株式", "A", "2025-12-10", 5600, 7000, 1400),
    ];
    let maps = maps_with("1111", 100.0, Some(30.0), Some(70.0));
    let card = build_dividend_card(&[], Some(&previous), &stocks, &[], Some(&maps), 10);
    // 3月決算を既定にするため12月は中間30円だけが残る
    assert_eq!(card.forecast_net, Some(2_400.0));
}

#[test]
fn calendar_forecast_excludes_new_holdings_without_prior() {
    let stocks = vec![stock("2222", "B", 100, 0, 10_000)];
    let maps = maps_with("2222", 50.0, Some(20.0), Some(30.0));
    let card = build_dividend_card(&[], Some(&[]), &stocks, &[], Some(&maps), 1);
    assert_eq!(card.forecast_net, Some(0.0));
}

#[test]
fn calendar_forecast_excludes_new_holdings_alongside_known() {
    let stocks = vec![
        stock("1111", "A", 100, 0, 10_000),
        stock("2222", "B", 100, 0, 10_000),
    ];
    let previous = vec![
        dividend_for("1111", "国内株式", "A", "2025-06-10", 2400, 3000, 600),
        dividend_for("1111", "国内株式", "A", "2025-12-10", 5600, 7000, 1400),
    ];
    let mut maps = maps_with("1111", 100.0, Some(30.0), Some(70.0));
    maps.per_share.insert("2222".to_string(), 50.0);
    maps.status.insert("2222".to_string(), "ok".to_string());
    let card = build_dividend_card(&[], Some(&previous), &stocks, &[], Some(&maps), 1);
    assert_eq!(card.forecast_net, Some(8_000.0));
}

#[test]
fn calendar_forecast_uses_annual_per_count_without_split() {
    let stocks = vec![stock("1111", "A", 100, 0, 10_000)];
    let previous = vec![
        dividend_for("1111", "国内株式", "A", "2025-06-10", 2400, 3000, 600),
        dividend_for("1111", "国内株式", "A", "2025-12-10", 5600, 7000, 1400),
    ];
    let maps = maps_with("1111", 100.0, None, None);
    let card = build_dividend_card(&[], Some(&previous), &stocks, &[], Some(&maps), 1);
    assert_eq!(card.forecast_net, Some(8_000.0));
}

#[test]
fn calendar_forecast_single_payment_uses_split() {
    let stocks = vec![stock("3333", "C", 100, 0, 10_000)];
    let previous = vec![dividend_for(
        "3333",
        "国内株式",
        "C",
        "2025-12-10",
        4000,
        5000,
        1000,
    )];
    let maps = maps_with("3333", 50.0, None, Some(50.0));
    let card = build_dividend_card(&[], Some(&previous), &stocks, &[], Some(&maps), 1);
    assert_eq!(card.forecast_net, Some(4_000.0));
}

#[test]
fn calendar_forecast_dec_rights_paid_next_year_belong_to_next_year() {
    let stocks = vec![stock("1111", "A", 100, 0, 10_000)];
    let current = vec![dividend_for(
        "1111",
        "国内株式",
        "A",
        "2026-01-15",
        800,
        1000,
        200,
    )];
    let previous = vec![dividend_for(
        "1111",
        "国内株式",
        "A",
        "2025-12-10",
        5600,
        7000,
        1400,
    )];
    let maps = maps_with("1111", 50.0, None, Some(50.0));
    let card = build_dividend_card(&current, Some(&previous), &stocks, &[], Some(&maps), 2);
    assert_eq!(card.received, dec!(800));
    assert_eq!(card.forecast_net, Some(4_800.0));
}

#[test]
fn calendar_forecast_uses_current_split_despite_prior_change() {
    let stocks = vec![stock("1111", "A", 100, 0, 10_000)];
    let previous = vec![
        dividend_for("1111", "国内株式", "A", "2025-06-10", 800, 1000, 200),
        dividend_for("1111", "国内株式", "A", "2025-12-10", 800, 1000, 200),
    ];
    let maps = maps_with("1111", 140.0, Some(60.0), Some(80.0));
    let card = build_dividend_card(&[], Some(&previous), &stocks, &[], Some(&maps), 1);
    assert_eq!(card.forecast_net, Some(11_200.0));
}

#[test]
fn renamed_fund_forecast_matches_previous_payments_once() {
    let current = "架空成長投信(青空)";
    let mut holding = fund("架空成長投信", "特定", 100_000, 0);
    holding.current_fund_name = Some(current.into());
    let funds = [holding];
    let mut previous = [dividend_for(
        "",
        "投資信託",
        "架空旧投信",
        "2025-06-15",
        4000,
        5000,
        1000,
    )];
    previous[0].current_fund_name = Some(current.into());
    let key = dividend_per_share::fund_distribution_key(current, "特定").unwrap();
    let mut maps = DividendMaps::default();
    maps.fund_distributions.by_account.insert(key, dec!(5000));
    assert_eq!(
        super::annual_dividend_forecast(&[], &funds, &maps).total_annual_dividends,
        Some(5000.0)
    );
    let card = build_dividend_card(&[], Some(&previous), &[], &funds, Some(&maps), 1);
    assert_eq!(card.forecast_net, Some(4000.0));
    let paid = [dividend_for(
        "",
        "投資信託",
        current,
        "2026-06-15",
        3200,
        4000,
        800,
    )];
    let card = build_dividend_card(&paid, Some(&previous), &[], &funds, Some(&maps), 6);
    assert_eq!(card.forecast_net, Some(3200.0));
}

#[test]
fn calendar_forecast_funds_use_prior_same_month() {
    let funds = vec![fund("架空ファンドA", "特定", 100_000, 0)];
    let previous = vec![
        dividend_for(
            "X",
            "投資信託",
            "架空ファンドA",
            "2025-06-15",
            4000,
            5000,
            1000,
        ),
        dividend_for(
            "X",
            "投資信託",
            "架空ファンドA",
            "2025-12-15",
            2400,
            3000,
            600,
        ),
    ];
    let card = build_dividend_card(
        &[],
        Some(&previous),
        &[],
        &funds,
        Some(&DividendMaps {
            responded: true,
            ..DividendMaps::default()
        }),
        1,
    );
    assert_eq!(card.forecast_net, Some(6_400.0));
}

#[test]
fn calendar_forecast_excludes_sold_accounts_but_keeps_received_amount() {
    let funds = [self::fund("架空ファンドA", "特定", 100_000, 0)];
    let prior = self::dividend_for("", "投資信託", "架空ファンドA", "2025-12-15", 2000, 2000, 0);
    let sold = Dividend {
        account: "NISA".parse().unwrap(),
        ..prior.clone()
    };
    let received = Dividend {
        settlement_date: "2026-06-15".to_owned(),
        ..sold.clone()
    };
    let card = super::build_dividend_card(
        &[received],
        Some(&[prior, sold]),
        &[],
        &funds,
        Some(&DividendMaps::default()),
        7,
    );
    assert_eq!(card.received, dec!(2000));
    assert_eq!(card.forecast_net, Some(4000.0));
}

#[test]
fn calendar_forecast_funds_skip_received_months() {
    let funds = vec![fund("架空ファンドA", "特定", 100_000, 0)];
    let current = vec![dividend_for(
        "X",
        "投資信託",
        "架空ファンドA",
        "2026-06-15",
        4000,
        5000,
        1000,
    )];
    let previous = vec![
        dividend_for(
            "X",
            "投資信託",
            "架空ファンドA",
            "2025-06-15",
            4000,
            5000,
            1000,
        ),
        dividend_for(
            "X",
            "投資信託",
            "架空ファンドA",
            "2025-12-15",
            2400,
            3000,
            600,
        ),
    ];
    let card = build_dividend_card(
        &current,
        Some(&previous),
        &[],
        &funds,
        Some(&DividendMaps {
            responded: true,
            ..DividendMaps::default()
        }),
        7,
    );
    assert_eq!(card.received, dec!(4000));
    assert_eq!(card.forecast_net, Some(6_400.0));
}

#[test]
fn calendar_forecast_funds_new_without_prior_are_excluded() {
    let funds = vec![fund("新しいファンド", "特定", 100_000, 0)];
    let card = build_dividend_card(
        &[],
        Some(&[]),
        &[],
        &funds,
        Some(&DividendMaps {
            responded: true,
            ..DividendMaps::default()
        }),
        1,
    );
    assert_eq!(card.forecast_net, Some(0.0));
}

#[test]
fn product_slices_sort_desc_and_drop_empty() {
    let stocks = vec![
        stock("9901", "架空株A", 10, 100_000, 500_000),
        stock("9902", "架空株B", 10, 100_000, 500_000),
    ];
    let funds = vec![
        fund("架空投信A", "特定", 500_000, 0),
        fund("架空投信B", "NISA", 500_000, 0),
        fund("架空投信C", "NISA", 500_000, 0),
    ];
    let slices = product_slices(&stocks, &funds, 1_000_000.0, 500_000.0);
    assert_eq!(slices.len(), 2);
    assert_eq!(slices[0].label, "国内株式");
    assert_eq!(slices[1].label, "投資信託");
    assert_eq!(slices[0].item_count, 2);
    assert_eq!(slices[1].item_count, 3);
    let slices = product_slices(&[], &funds, 0.0, 500_000.0);
    assert_eq!(slices.len(), 1);
    assert_eq!(slices[0].label, "投資信託");
    assert_eq!(slices[0].item_count, 3);
    assert!(product_slices(&[], &[], 0.0, 0.0).is_empty());
}

#[test]
fn account_slices_group_funds_by_account() {
    let funds = vec![
        fund("F1", "特定", 600_000, 10_000),
        fund("F2", "NISA", 200_000, 5_000),
        fund("F3", "特定", 200_000, -5_000),
        fund("F4", "NISA成長投資枠", 100_000, 1_000),
    ];
    let slices = account_slices(&funds);
    // 特定は合算され 800,000。株式は口座を持たないため口座別には出ない
    assert_eq!(slices.len(), 3);
    assert_eq!(slices[0].label, "特定");
    assert_eq!(slices[0].amount, 800_000.0);
    // 長い口座名は取引明細と同じ表示名に短縮してから合算する
    assert_eq!(slices[2].label, "NISA成長");
    assert!(slices.iter().all(|s| s.label != "国内株式"));
    // ファンドが無ければ口座内訳は作らない
    assert!(account_slices(&[]).is_empty());
}

#[test]
fn account_share_uses_total_not_fund_total() {
    assert_eq!(account_share_percent(800_000.0, 5_000_000.0), 16.0);
    assert_eq!(account_share_percent(0.0, 5_000_000.0), 0.0);
    assert_eq!(account_share_percent(100.0, 0.0), 0.0);
    assert_eq!(account_share_percent(100.0, -10.0), 0.0);
}

#[test]
fn zero_pnl_is_ranked_only_when_nothing_moves() {
    let stocks = [stock("9901", "架空株", 100, 100, 10_000)];
    let mut rows = holding_pnls(&stocks, &[]);
    assert_eq!(pnl_extremes(&rows, 3, 2).0.len(), 1);
    rows.extend(holding_pnls(&[], &[fund("架空投信", "特定", 8000, -2000)]));
    assert!(pnl_extremes(&rows, 3, 2).0.is_empty());
}

#[test]
fn pnl_extremes_pick_top_gains_and_losses() {
    let stocks = vec![
        stock("1", "Gain1", 100, 300, 10_000),  // +20,000
        stock("2", "Gain2", 100, 250, 10_000),  // +15,000
        stock("3", "Gain3", 100, 200, 10_000),  // +10,000
        stock("4", "Gain4", 100, 150, 10_000),  // +5,000(落選)
        stock("5", "Loss1", 100, 50, 10_000),   // -5,000
        stock("6", "Loss2", 100, 20, 10_000),   // -8,000
        stock("7", "Unpriced", 100, 0, 10_000), // 価格なしは除外
    ];
    let funds = vec![fund("含み損F", "特定", 8_000, -2_000)];
    let holdings = holding_pnls(&stocks, &funds);
    assert_eq!(holdings.len(), 7, "価格なし銘柄は含めない");
    let (gains, losses) = pnl_extremes(&holdings, 3, 2);
    assert_eq!(gains.len(), 3);
    assert_eq!(gains[0].name, "Gain1");
    assert_eq!(gains[2].name, "Gain3");
    assert_eq!(losses.len(), 2);
    assert_eq!(losses[0].profit_loss, dec!(-8_000));
    assert_eq!(losses[1].profit_loss, dec!(-5_000));
    // ファンド行も比較対象に入る
    let (_, losses) = pnl_extremes(&holdings, 3, 3);
    assert_eq!(losses.len(), 3);
    assert_eq!(losses[2].name, "含み損F");
    // 空でも壊れない
    let (gains, losses) = pnl_extremes(&[], 3, 2);
    assert!(gains.is_empty() && losses.is_empty());
}

#[test]
fn fund_pnl_rate_is_calculated_from_unrounded_amounts() {
    let mut row = fund("架空ファンド", "特定", 11_566, 556);
    row.profit_loss_rate = Some(dec!(5.0500));
    let holdings = holding_pnls(&[], &[row]);
    assert_eq!(
        asset_balance::format_signed_valuation_rate(holdings[0].rate, 1),
        "+5.0%"
    );
}

#[test]
fn annual_forecast_uses_per_share_and_shares() {
    let stocks = vec![
        stock("1111", "A", 100, 0, 10_000),
        stock("2222", "B", 200, 0, 40_000),
    ];
    let mut maps = DividendMaps::default();
    maps.per_share.insert("1111".to_string(), 50.0);
    maps.per_share.insert("2222".to_string(), 0.0);
    maps.status.insert("1111".to_string(), "ok".to_string());
    maps.status.insert("2222".to_string(), "zero".to_string());
    let funds = [self::fund("架空ファンドA", "特定", 100_000, 0)];
    let kpi = super::annual_dividend_forecast(&stocks, &funds, &maps);
    assert_eq!(kpi.total_annual_dividends, Some(5_000.0));
    assert_eq!(kpi.dividend_yield, Some(10.0));
    let key = dividend_per_share::fund_distribution_key("架空ファンドA", "特定").unwrap();
    maps.fund_distributions.by_account.insert(key, dec!(7000));
    assert_eq!(
        super::annual_dividend_forecast(&stocks, &funds, &maps).total_annual_dividends,
        Some(12_000.0)
    );
    assert_eq!(
        super::annual_dividend_forecast(&[], &funds, &maps).total_annual_dividends,
        Some(7_000.0)
    );
    assert!(!has_pending_estimate(&maps));
    maps.status
        .insert("3333".to_string(), "pending".to_string());
    assert!(has_pending_estimate(&maps));
    // 見積もりが空なら算出不可
    assert!(
        super::annual_dividend_forecast(&stocks, &funds, &DividendMaps::default())
            .total_annual_dividends
            .is_none()
    );
}

#[test]
fn annual_forecast_partial_inputs_return_partial_value() {
    // 片方だけ届いた時点の途中の値を再現する。表示側はこの値を出さず
    // 読み込み中のままにする(呼び出し側の store で先行公開しない)
    let stocks = vec![stock("1111", "A", 100, 0, 10_000)];
    let mut stock_only = DividendMaps::default();
    stock_only.per_share.insert("1111".to_string(), 50.0);
    stock_only.responded = true;
    assert_eq!(
        super::annual_dividend_forecast(&stocks, &[], &stock_only).total_annual_dividends,
        Some(5_000.0),
        "株式だけ届いた状態は株式分だけになる",
    );
    let funds = [self::fund("架空ファンドA", "特定", 100_000, 0)];
    let mut fund_only = DividendMaps {
        responded: true,
        ..DividendMaps::default()
    };
    let key = dividend_per_share::fund_distribution_key("架空ファンドA", "特定").unwrap();
    fund_only
        .fund_distributions
        .by_account
        .insert(key, dec!(7000));
    assert_eq!(
        super::annual_dividend_forecast(&stocks, &funds, &fund_only).total_annual_dividends,
        Some(7_000.0),
        "投信だけ届いた状態は投信分だけになる",
    );
    fund_only.per_share.insert("1111".to_string(), 50.0);
    assert_eq!(
        super::annual_dividend_forecast(&stocks, &funds, &fund_only).total_annual_dividends,
        Some(12_000.0),
        "両方そろったら合算になる",
    );
}

#[test]
fn progress_display_caps_bar_and_preserves_actual_percentage() {
    // 予想なしは「—」、バーは 0
    let none = progress_display(None);
    assert_eq!(none.text, labels::MISSING);
    assert_eq!(none.bar_pct, 0.0);
    // 0% はそのまま
    let zero = progress_display(Some(0.0));
    assert_eq!(zero.bar_pct, 0.0);
    // 100% はそのまま
    let full = progress_display(Some(1.0));
    assert_eq!(full.bar_pct, 100.0);
    // 100%を超えても数値を維持し、バー幅だけ100%に止める
    let over = progress_display(Some(16.11));
    assert_eq!(over.bar_pct, 100.0);
    assert_eq!(over.text, format::format_integer_percent(1611.0));
}

#[test]
fn home_pending_detects_unpriced_or_stale_nav() {
    let priced = stock("1111", "A", 100, 200, 20_000);
    let mut stale_fund = fund("F", "特定", 100_000, 5_000);
    stale_fund.nav_is_latest = false;
    assert!(home_has_pending(
        std::slice::from_ref(&priced),
        &[stale_fund],
        None
    ));
    let mut unpriced = stock("2222", "B", 100, 0, 10_000);
    unpriced.price_as_of = Some("2026-10-17".to_string());
    let mut fresh_fund = fund("F", "特定", 100_000, 5_000);
    fresh_fund.nav_is_latest = true;
    assert!(home_has_pending(
        std::slice::from_ref(&unpriced),
        std::slice::from_ref(&fresh_fund),
        None
    ));
    assert!(!home_has_pending(&[priced], &[fresh_fund], None));
}

#[test]
fn home_pending_ignores_missing_prev_close_when_priced() {
    let mut no_prev_close = stock("1111", "A", 100, 200, 20_000);
    no_prev_close.prev_close = None;
    let mut fresh_fund = fund("F", "特定", 100_000, 5_000);
    fresh_fund.nav_is_latest = true;
    assert!(!home_has_pending(
        std::slice::from_ref(&no_prev_close),
        std::slice::from_ref(&fresh_fund),
        None
    ));
}

#[test]
fn home_pending_ignores_daily_change_flag_when_nothing_unpriced() {
    let priced = stock("1111", "A", 100, 200, 20_000);
    let mut fresh_fund = fund("F", "特定", 100_000, 5_000);
    fresh_fund.nav_is_latest = true;
    let summary = AssetBalanceSummary {
        total_market_value: dec!(20_000),
        total_purchase_amount: dec!(20_000),
        total_daily_change: dec!(0),
        priced_market_value: dec!(20_000),
        priced_purchase_amount: dec!(20_000),
        has_missing_daily_change: true,
        total_profit_loss: None,
        daily_change_count: None,
    };
    assert!(!home_has_pending(
        std::slice::from_ref(&priced),
        std::slice::from_ref(&fresh_fund),
        Some(&summary)
    ));
}
