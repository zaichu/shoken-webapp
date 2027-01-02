use super::*;
use crate::api::dto::Dividend;
use crate::features::receipts::ReceiptItem;
use crate::ui::labels;
use crate::ui::summary::SummaryTone;
use rust_decimal_macros::dec;

fn dividend(code: &str, name: &str) -> ReceiptRow {
    ReceiptItem::Dividend(Dividend {
        current_fund_name: None,
        id: "id".to_string().into(),
        settlement_date: "2024-03-01".to_string(),
        product: "特定口座".to_string(),
        account: "SBI証券".parse().unwrap(),
        security_code: code.to_string(),
        security_name: name.to_string(),
        unit_price: dec!(30),
        shares: dec!(100),
        dividends_before_tax: dec!(3000),
        taxes: dec!(609),
        net_amount_received: dec!(2391),
        created_at: String::new(),
    })
}

fn authenticated_session() -> SessionStore {
    let session = SessionStore::new();
    session.user.set(Some(crate::api::dto::SessionUser {
        id: "a".to_string(),
        email: "a@example.com".to_string(),
        name: None,
        picture_url: None,
    }));
    session
}

fn init_test_executor() {
    let _ = any_spawner::Executor::init_futures_executor();
}

#[test]
fn search_security_code_gates_on_exact_code_or_name_match() {
    let rows = vec![
        dividend("9904", "架空自動車"),
        dividend("9914", "架空エレクトロニクス"),
    ];
    assert_eq!(search_security_code(&rows, "9904"), "9904");
    assert_eq!(search_security_code(&rows, "架空自動車"), "9904");
    assert_eq!(search_security_code(&rows, "9904: 架空自動車"), "9904");
    assert_eq!(search_security_code(&rows, "架空"), "");
    assert_eq!(search_security_code(&rows, ""), "");
    assert_eq!(search_security_code(&rows, "9999"), "");
    assert_eq!(search_security_code(&[], "9904"), "");
}

#[test]
fn search_security_code_rejects_non_ascii_codes() {
    let rows = vec![dividend("７２０３", "架空自動車")];
    assert_eq!(search_security_code(&rows, "７２０３"), "");
}

#[test]
fn set_code_dedupes_same_generation_code_and_clears_when_disabled() {
    let owner = Owner::new();
    owner.with(|| {
        let session = authenticated_session();
        let generation = session.generation.get_untracked();
        let store = DividendInfoStore::new(session);

        store.set_code(generation, false, "9904");
        assert!(store.current.get_untracked().is_none());

        store.set_code(generation, true, "７２０３");
        assert!(store.current.get_untracked().is_none());

        store.current.set(Some((generation, "9904".to_string())));
        store.set_code(generation, true, " 9904 ");
        assert_eq!(
            store.current.get_untracked(),
            Some((generation, "9904".to_string()))
        );

        store.set_code(generation, false, "9904");
        assert!(store.current.get_untracked().is_none());
        assert_eq!(store.balances.get_untracked(), Vec::<AssetBalance>::new());
        assert!(store.per_share.get_untracked().is_none());
    });
}

#[test]
fn disposed_dividend_section_rejects_balance_and_poll_responses() {
    let owner = Owner::new();
    owner.with(|| {
        let session = authenticated_session();
        let generation = session.generation.get_untracked();
        let section = Owner::new();
        let store = section.with(|| DividendInfoStore::new(session));
        store.current.set(Some((generation, "9904".to_string())));
        assert!(store.is_balance_active(generation, 0, "9904"));
        assert!(store.is_poll_active(generation, 0, "9904"));
        section.cleanup();
        assert!(!store.is_balance_active(generation, 0, "9904"));
        assert!(!store.is_poll_active(generation, 0, "9904"));
    });
}

#[test]
fn set_code_bumps_revisions_so_stale_requests_stay_inactive() {
    init_test_executor();
    let owner = Owner::new();
    owner.with(|| {
        let session = authenticated_session();
        let generation = session.generation.get_untracked();
        let store = DividendInfoStore::new(session);

        store.set_code(generation, true, "9904");
        let first_poll = store.code_revision.get_untracked();
        let first_balance = store.balance_revision.get_untracked();

        store.set_code(generation, true, "9914");
        store.set_code(generation, true, "9904");
        let latest_poll = store.code_revision.get_untracked();
        assert!(latest_poll > first_poll);

        // A→B→A と戻っても、先に投げたポーリング・保有数取得は再有効化しない
        assert!(!store.is_poll_active(generation, first_poll, "9904"));
        assert!(!store.is_balance_active(generation, first_balance, "9904"));
        assert!(store.is_poll_active(generation, latest_poll, "9904"));
    });
}

#[test]
fn refresh_balance_supersedes_balance_fetch_and_keeps_poll_alive() {
    init_test_executor();
    let owner = Owner::new();
    owner.with(|| {
        let session = authenticated_session();
        let generation = session.generation.get_untracked();
        let store = DividendInfoStore::new(session);
        store.set_code(generation, true, "9904");
        let poll = store.code_revision.get_untracked();
        let balance = store.balance_revision.get_untracked();

        store.refresh_balance();
        assert_eq!(store.balance_revision.get_untracked(), balance + 1);
        assert!(!store.is_balance_active(generation, balance, "9904"));
        assert!(store.is_balance_active(generation, balance + 1, "9904"));
        assert_eq!(store.code_revision.get_untracked(), poll);
        assert!(store.is_poll_active(generation, poll, "9904"));

        store.set_code(generation, false, "9904");
        let bumped = store.balance_revision.get_untracked();
        store.refresh_balance();
        assert_eq!(store.balance_revision.get_untracked(), bumped);
    });
}

#[test]
fn per_share_display_uses_short_decimal_digits() {
    assert_eq!(per_share_display(Some(50.1), false), "¥50.1");
    assert_eq!(per_share_display(Some(50.0), false), "¥50");
    assert_eq!(per_share_display(Some(50.12345), false), "¥50.12");
    assert_eq!(per_share_display(Some(f64::NAN), false), labels::MISSING);
}

#[test]
fn per_share_display_distinguishes_no_dividend_from_missing_and_loading() {
    assert_eq!(per_share_display(Some(0.0), false), labels::NO_DIVIDEND);
    assert_eq!(per_share_display(None, false), labels::MISSING);
    for value in [None, Some(0.0), Some(50.1)] {
        assert_eq!(
            per_share_display(value, true),
            labels::CSV_MANAGE_FETCH_RUNNING
        );
    }
}

#[test]
fn is_current_code_requires_matching_session_generation_and_code() {
    let owner = Owner::new();
    owner.with(|| {
        let session = authenticated_session();
        let generation = session.generation.get_untracked();
        let store = DividendInfoStore::new(session);

        assert!(!store.is_current_code(generation, "9904"));
        store.current.set(Some((generation, "9904".to_string())));
        assert!(store.is_current_code(generation, "9904"));
        assert!(!store.is_current_code(generation, "9914"));
        assert!(!store.is_current_code(generation.next(), "9904"));
        session.mark_unauthenticated();
        assert!(!store.is_current_code(generation, "9904"));
    });
}

#[test]
fn holdings_use_the_displayed_accounts_and_weight_prices_by_shares() {
    let rows = [
        balance("特定口座", dec!(1000), dec!(100)),
        balance("ＮＩＳＡ口座", dec!(2000), dec!(50)),
        balance("一般", dec!(1500), dec!(20)),
    ];
    let group = holding_for_accounts(&rows, &["特定".into(), "NISA".into()]).unwrap();
    assert_eq!(group.total_shares, dec!(150));
    assert_eq!(group.total_purchase, dec!(200000));
    assert_eq!(group.average_price(), dec!(200000) / dec!(150));
    let taxable = holding_for_accounts(&rows, &["特定・一般".into()]).unwrap();
    assert_eq!(taxable.total_purchase, dec!(130000));
    assert!(holding_for_accounts(&rows, &["旧NISA".into()]).is_none());
    assert!(holding_for_accounts(&[], &["特定".into()]).is_none());
}

#[test]
fn details_round_only_the_displayed_average_price() {
    let rows = [
        self::balance("特定", dec!(1000), dec!(100)),
        self::balance("NISA成長投資枠", dec!(2000), dec!(50)),
    ];
    let group = super::holding_for_accounts(&rows, &["特定".into(), "NISA".into()]).unwrap();
    let details = super::holding_details(
        &self::totals(dec!(6000), dec!(0), dec!(6000)),
        Some(&group),
        None,
        false,
    );
    let expected = crate::ui::format::format_price(group.average_price(), 2);
    assert_eq!(details[0].value, expected);
    assert_eq!(group.average_price(), dec!(200000) / dec!(150));
}

#[test]
fn grouped_dividend_accounts_use_combined_purchase_for_yield() {
    use rust_decimal::prelude::ToPrimitive;

    let rows = [
        self::balance("特定", dec!(1000), dec!(100)),
        self::balance("NISA成長投資枠", dec!(2000), dec!(50)),
        self::balance("旧NISA", dec!(3000), dec!(100)),
    ];
    let accounts = ["特定・一般".into(), "NISA".into()];
    let group = super::holding_for_accounts(&rows, &accounts).unwrap();
    assert_eq!(group.total_shares, dec!(150));
    assert_eq!(group.total_purchase, dec!(200000));
    let rate = super::dividend_rate(6000.0, group.total_purchase.to_f64().unwrap());
    assert!((rate - 3.0).abs() < 1e-9);
}

#[test]
fn overlapping_nisa_accounts_count_each_holding_once() {
    let rows = [
        self::balance("NISA成長投資枠", dec!(1000), dec!(100)),
        self::balance("NISAつみたて投資枠", dec!(2000), dec!(50)),
    ];
    let growth = super::holding_for_accounts(&rows, &["NISA成長".into()]).unwrap();
    assert_eq!(growth.total_purchase, dec!(100000));
    let both = super::holding_for_accounts(&rows, &["NISA".into(), "NISA成長".into()]).unwrap();
    assert_eq!(both.total_purchase, dec!(200000));
}

#[test]
fn missing_one_dividend_account_cannot_use_the_other_accounts_cost() {
    let accounts = ["特定".into(), "NISA".into()];
    let specific = balance("特定", dec!(1000), dec!(100));
    let sold = balance("NISA", dec!(1500), dec!(0));
    assert!(holding_for_accounts(&[specific, sold], &accounts).is_none());
}

#[test]
fn dividend_rate_requires_positive_investment_and_amount() {
    assert_eq!(dividend_rate(400.0, 10_000.0), 4.0);
    assert_eq!(dividend_rate(0.0, 10_000.0), 0.0);
    assert_eq!(dividend_rate(400.0, 0.0), 0.0);
    assert_eq!(dividend_rate(0.0, 0.0), 0.0);
    assert!((dividend_rate(400.0, 10_000.0) - 4.0).abs() < 1e-9);
}

fn balance(
    account: &str,
    price: rust_decimal::Decimal,
    shares: rust_decimal::Decimal,
) -> AssetBalance {
    AssetBalance {
        id: "id".to_string().into(),
        security_code: "9904".parse().unwrap(),
        security_name: "銘柄".to_string(),
        account: Some(account.parse().unwrap()),
        shares,
        average_purchase_price: price,
        total_purchase_amount: price * shares,
        current_price: dec!(2600),
        daily_change: dec!(50),
        price_as_of: Some("2024-01-16".to_string()),
        prev_close: Some(dec!(2550)),
        created_at: String::new(),
    }
}

fn asset(price: rust_decimal::Decimal, shares: rust_decimal::Decimal) -> HoldingGroup {
    holding_for_accounts(&[balance("特定", price, shares)], &["特定".into()]).unwrap()
}

fn totals(
    gross: rust_decimal::Decimal,
    taxes: rust_decimal::Decimal,
    net: rust_decimal::Decimal,
) -> DividendTotals {
    DividendTotals {
        total_dividends_before_tax: gross,
        total_taxes: taxes,
        total_net_amount_received: net,
    }
}

#[test]
fn details_list_the_holding_then_the_yields() {
    let details = holding_details(
        &totals(dec!(3000), dec!(609), dec!(2391)),
        Some(&asset(dec!(2500), dec!(100))),
        Some(50.0),
        false,
    );
    let shown: Vec<_> = details
        .iter()
        .map(|item| (item.label, item.value.as_str(), item.tone))
        .collect();
    assert_eq!(
        shown,
        [
            (labels::AVERAGE_PRICE, "¥2,500", SummaryTone::Neutral),
            (labels::QUANTITY, "100", SummaryTone::Neutral),
            (labels::PER_SHARE_DIVIDEND, "¥50", SummaryTone::Neutral),
            (
                labels::GROSS_ACQUISITION_YIELD,
                "1.20%",
                SummaryTone::Neutral
            ),
            (labels::NET_ACQUISITION_YIELD, "0.96%", SummaryTone::Neutral),
        ]
    );
}

#[test]
fn details_without_a_holding_show_placeholders_and_no_yield() {
    let details = holding_details(
        &totals(dec!(3000), dec!(609), dec!(2391)),
        None,
        None,
        false,
    );
    assert_eq!(details.len(), 3);
    assert!(details.iter().all(|item| item.value == labels::MISSING));
}
