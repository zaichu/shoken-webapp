use super::*;
use crate::api::dto::AssetBalance;
use crate::features::asset_balance::csv::AssetBalanceRow;
use crate::testing::asset_balance;
use rust_decimal_macros::dec;

#[test]
fn no_dividend_judges_zero_missing_and_positive() {
    let zero = HoldingDividend {
        per_share: Some(0.0),
        annual: Some(0.0),
        yield_value: Some(0.0),
        status: Some("zero".to_string()),
        responded: true,
    };
    assert!(is_no_dividend(&zero));
    let missing = HoldingDividend {
        per_share: None,
        annual: None,
        yield_value: None,
        status: None,
        responded: true,
    };
    assert!(!is_no_dividend(&missing));
    let positive = HoldingDividend {
        per_share: Some(90.0),
        annual: Some(9_000.0),
        yield_value: Some(3.6),
        status: Some("ok".to_string()),
        responded: true,
    };
    assert!(!is_no_dividend(&positive));
}

#[test]
fn known_zero_dividend_has_zero_yield() {
    let mut maps = DividendMaps {
        responded: true,
        ..DividendMaps::default()
    };
    maps.status.insert("9904".to_string(), "zero".to_string());
    for average_price in [2500.0, 0.0] {
        let dividend = holding_dividend("9904", 100.0, average_price, &maps);
        assert_eq!(dividend.per_share, Some(0.0));
        assert_eq!(dividend.annual, Some(0.0));
        assert_eq!(dividend.yield_value, Some(0.0));
    }
}

#[test]
fn dividend_display_distinguishes_no_dividend_and_unavailable() {
    use crate::ui::labels::{self, UnavailableKind};
    let mut maps = DividendMaps {
        responded: true,
        ..DividendMaps::default()
    };
    maps.status
        .insert("zero-code".to_string(), "zero".to_string());
    maps.status
        .insert("error-code".to_string(), "error".to_string());
    maps.per_share.insert("ok-code".to_string(), 90.0);
    let zero = holding_dividend("zero-code", 100.0, 2500.0, &maps);
    assert_eq!(
        dividend_display_kind(&zero),
        Some(UnavailableKind::NoDividend)
    );
    assert_eq!(format_dividend_per_share(&zero, 0), labels::NO_DIVIDEND);
    let error = holding_dividend("error-code", 100.0, 2500.0, &maps);
    assert_eq!(
        dividend_display_kind(&error),
        Some(UnavailableKind::Unavailable)
    );
    assert_eq!(
        format_dividend_per_share(&error, 0),
        labels::FETCH_UNAVAILABLE
    );
    let missing = holding_dividend("missing-code", 100.0, 2500.0, &maps);
    assert_eq!(
        dividend_display_kind(&missing),
        Some(UnavailableKind::Unavailable)
    );
    assert_eq!(
        format_dividend_per_share(&missing, 0),
        labels::FETCH_UNAVAILABLE
    );
    let ok = holding_dividend("ok-code", 100.0, 2500.0, &maps);
    assert_eq!(dividend_display_kind(&ok), None);
}

#[test]
fn error_with_previous_dividend_uses_it_for_the_row_and_yield() {
    let mut maps = DividendMaps {
        responded: true,
        ..DividendMaps::default()
    };
    maps.status.insert("9904".to_owned(), "error".to_owned());
    maps.per_share.insert("9904".to_owned(), 50.0);
    let dividend = super::holding_dividend("9904", 100.0, 2500.0, &maps);
    assert_eq!(dividend.per_share, Some(50.0));
    assert_eq!(dividend.annual, Some(5000.0));
    assert_eq!(dividend.yield_value, Some(2.0));
    assert_eq!(super::dividend_display_kind(&dividend), None);
}

#[test]
fn missing_dividend_keeps_yield_unknown() {
    for status in [None, Some("pending"), Some("error")] {
        let mut maps = DividendMaps {
            responded: true,
            ..DividendMaps::default()
        };
        if let Some(status) = status {
            maps.status.insert("9904".to_string(), status.to_string());
        }
        let dividend = holding_dividend("9904", 100.0, 2500.0, &maps);
        assert!(dividend.per_share.is_none());
        assert!(dividend.annual.is_none());
        assert!(dividend.yield_value.is_none());
    }
}

#[test]
fn dividend_before_first_response_shows_pending() {
    use crate::ui::labels::{self, UnavailableKind};
    // 推定の応答前は空のマップ。取得失敗ではなく取得中と出す
    let maps = DividendMaps::default();
    assert!(!maps.responded);
    let loading = holding_dividend("9904", 100.0, 2500.0, &maps);
    assert_eq!(
        dividend_display_kind(&loading),
        Some(UnavailableKind::Pending)
    );
    assert_eq!(
        format_dividend_per_share(&loading, 0),
        labels::CSV_MANAGE_FETCH_RUNNING
    );
    assert_eq!(
        format_dividend_annual(&loading),
        labels::CSV_MANAGE_FETCH_RUNNING
    );
}

fn saved(prev_close: Option<rust_decimal::Decimal>) -> AssetBalanceRow {
    AssetBalance {
        id: "id1".to_string().into(),
        security_code: "9904".parse().unwrap(),
        security_name: "架空自動車".to_string(),
        account: None,
        shares: dec!(100),
        average_purchase_price: dec!(2500),
        total_purchase_amount: dec!(250000),
        current_price: dec!(2600),
        daily_change: dec!(50),
        price_as_of: Some("2024-01-16".to_string()),
        prev_close,
        created_at: String::new(),
    }
}

#[test]
fn holding_view_keeps_saved_record_id_for_detail() {
    let row = self::saved(None);
    assert_eq!(
        super::holding_view(&row).id.as_deref(),
        Some(row.id.as_str())
    );
}

#[test]
fn day_change_maps_per_share_value() {
    let view = holding_view(&saved(Some(dec!(2550))));
    assert_eq!(view.day_change, Some(dec!(50)));
}

#[test]
fn day_change_is_none_without_prev_close() {
    // 上場直後・取得失敗で前日終値が取れない銘柄は「—」・合計から除く
    let view = holding_view(&saved(None));
    assert_eq!(view.day_change, None);
}

#[test]
fn day_change_uses_row_value_without_price_date() {
    // 基準日を持たない行は前日終値の有無を見ず取込値をそのまま使う
    let mut balance = asset_balance::balance_row(9904);
    balance.price_as_of = None;
    let view = holding_view(&balance);
    assert_eq!(view.day_change, Some(dec!(50)));
}

#[test]
fn day_change_keeps_present_value_and_none_without_it() {
    // 値がある行はそのまま使い、基準日があっても前日終値がなければ出さない
    let mut with_value = asset_balance::balance_row(9904);
    with_value.daily_change = dec!(-20);
    assert_eq!(holding_view(&with_value).day_change, Some(dec!(-20)));

    let mut without_prev_close = asset_balance::balance_row(9904);
    without_prev_close.prev_close = None;
    without_prev_close.daily_change = dec!(30);
    assert_eq!(holding_view(&without_prev_close).day_change, None);
}

#[test]
fn stock_href_points_to_search_page_with_code() {
    assert_eq!(holding_stock_href("9904"), "/search?code=9904");
}

fn grouped_view(
    code: &str,
    account: Option<&str>,
    shares: Decimal,
    purchase: Decimal,
) -> HoldingView {
    HoldingView {
        id: None,
        code: code.to_string(),
        name: "架空自動車".to_string(),
        account: account.map(str::to_string),
        shares,
        average_price: dec!(2500),
        purchase,
        current_price: dec!(2600),
        day_change: None,
        price_as_of: Some("2024-01-16".to_string()),
    }
}

#[test]
fn grouped_valuation_adds_each_accounts_yen_amount() {
    let mut views = [
        grouped_view("9911", Some("特定"), dec!(3), dec!(300)),
        grouped_view("9911", Some("NISA成長"), dec!(5), dec!(500)),
    ];
    for row in &mut views {
        row.current_price = dec!(100.5);
    }
    let group = &group_holdings_by_code(&views)[0];
    assert_eq!(group.market_value(), Some(dec!(805)));
    assert_eq!(group.valuation().profit_loss.amount, Some(dec!(5)));
    assert_eq!(group.valuation().profit_loss.rate, Some(0.625));
}

#[test]
fn group_holdings_collects_same_code_keeping_first_order() {
    let views = vec![
        grouped_view("9904", Some("特定"), dec!(100), dec!(250_000)),
        grouped_view("9914", Some("特定"), dec!(50), dec!(150_000)),
        grouped_view("9904", Some("NISA成長"), dec!(50), dec!(130_000)),
    ];
    let groups = group_holdings_by_code(&views);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].code, "9904");
    assert_eq!(groups[0].rows.len(), 2);
    assert_eq!(groups[0].total_shares, dec!(150));
    assert_eq!(groups[0].total_purchase, dec!(380_000));
    assert_eq!(groups[0].average_price(), dec!(380_000) / dec!(150));
    assert_eq!(groups[1].code, "9914");
    assert_eq!(groups[1].rows.len(), 1);
}
