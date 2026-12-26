use super::*;
use crate::api::dto::Dividend;
use crate::features::receipts::ReceiptItem;
use crate::ui::summary::SummaryTone;
use rust_decimal_macros::dec;

fn dividend(code: &str, name: &str) -> ReceiptRow {
    ReceiptItem::Dividend(Dividend {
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
    assert_eq!(per_share_display(None, false), "—");
    assert_eq!(per_share_display(Some(50.1), true), "取得中…");
    assert_eq!(per_share_display(Some(f64::NAN), false), "—");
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
fn filtered_band_rounds_only_the_displayed_average_price() {
    let rows = [
        self::balance("特定", dec!(1000), dec!(100)),
        self::balance("NISA成長投資枠", dec!(2000), dec!(50)),
    ];
    let group = super::holding_for_accounts(&rows, &["特定".into(), "NISA".into()]).unwrap();
    let band = super::filtered_band_values(
        &self::totals(dec!(6000), dec!(0), dec!(6000)),
        Some(&group),
        None,
        false,
    );
    let pc = band
        .pc_items
        .iter()
        .find(|item| item.label == labels::AVERAGE_PRICE)
        .unwrap();
    let mobile = band
        .details
        .iter()
        .find(|item| item.label == labels::AVERAGE_PRICE)
        .unwrap();
    let expected = crate::ui::format::format_price(group.average_price(), 2);
    assert_eq!(pc.value, expected);
    assert_eq!(mobile.value, expected);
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
fn filtered_band_uses_band_labels_and_order() {
    let band = filtered_band_values(
        &totals(dec!(3000), dec!(609), dec!(2391)),
        Some(&asset(dec!(2500), dec!(100))),
        Some(50.0),
        false,
    );
    assert_eq!(band.primary_label, labels::RECEIVED_DIVIDEND_AFTER_TAX);
    let labels: Vec<&str> = band
        .pc_items
        .iter()
        .map(|item| item.label.as_str())
        .collect();
    assert_eq!(
        labels,
        vec![
            labels::DIVIDEND_BEFORE_TAX,
            labels::TAX,
            labels::AVERAGE_PRICE,
            labels::QUANTITY,
            labels::PER_SHARE_DIVIDEND,
        ]
    );
    let breakdown: Vec<&str> = band
        .breakdown
        .iter()
        .map(|entry| entry.label.as_str())
        .collect();
    assert_eq!(breakdown, labels[..2]);
    assert_eq!(band.details[0].label, labels::AVERAGE_PRICE);
    assert_eq!(band.details[1].label, labels::QUANTITY);
    assert_eq!(band.details[2].label, labels::PER_SHARE_DIVIDEND);
    assert_eq!(band.details[3].label, labels::NET_ACQUISITION_YIELD);
    assert_eq!(band.details[4].label, labels::GROSS_ACQUISITION_YIELD);
    assert_eq!(band.details[3].value, band.primary_note);
    assert_eq!(band.details[4].value, band.pc_items[0].note);
}

#[test]
fn filtered_band_rates_have_no_parentheses() {
    let band = filtered_band_values(
        &totals(dec!(3000), dec!(609), dec!(2391)),
        Some(&asset(dec!(2500), dec!(100))),
        Some(50.0),
        false,
    );
    for rate in std::iter::once(band.primary_note.as_str()).chain(
        band.pc_items
            .iter()
            .map(|item| item.note.as_str())
            .chain(band.breakdown.iter().map(|entry| entry.rate.as_str())),
    ) {
        assert!(!rate.contains('('));
        assert!(!rate.contains(')'));
    }
    assert_ne!(band.primary_note, "");
    assert_ne!(band.pc_items[0].note, "");
    let empty = filtered_band_values(
        &totals(dec!(3000), dec!(609), dec!(2391)),
        None,
        None,
        false,
    );
    assert_eq!(empty.primary_note, "");
    assert_eq!(empty.pc_items[0].note, "");
}

#[test]
fn filtered_band_tax_uses_band_signs() {
    let band = filtered_band_values(
        &totals(dec!(3000), dec!(609), dec!(2391)),
        Some(&asset(dec!(2500), dec!(100))),
        Some(50.0),
        false,
    );
    assert_eq!(band.breakdown[1].tone, SummaryTone::Loss);
    assert_eq!(band.pc_items[1].tone, SummaryTone::Loss);
}

#[test]
fn filtered_band_missing_asset_shows_placeholder_without_rate() {
    let band = filtered_band_values(
        &totals(dec!(3000), dec!(609), dec!(2391)),
        None,
        None,
        false,
    );
    assert_eq!(band.pc_items[2].value, labels::MISSING);
    assert_eq!(band.pc_items[3].value, labels::MISSING);
    assert_eq!(band.pc_items[4].value, labels::MISSING);
    assert_eq!(band.primary_note, "");
}

#[test]
fn filtered_band_primary_signs_follow_value() {
    let positive = filtered_band_values(
        &totals(dec!(3000), dec!(609), dec!(2391)),
        None,
        None,
        false,
    );
    assert_eq!(positive.primary_tone, SummaryTone::Gain);
    let negative =
        filtered_band_values(&totals(dec!(-100), dec!(0), dec!(-100)), None, None, false);
    assert_eq!(negative.primary_tone, SummaryTone::Loss);
}

#[test]
fn filtered_band_formats_values() {
    let band = filtered_band_values(
        &totals(dec!(3000), dec!(609), dec!(2391)),
        Some(&asset(dec!(2500), dec!(100))),
        Some(50.0),
        false,
    );
    assert_eq!(band.primary_label, labels::RECEIVED_DIVIDEND_AFTER_TAX);
    assert_eq!(band.primary_value, "+¥2,391");
    assert_eq!(band.primary_tone, SummaryTone::Gain);
    assert_eq!(band.primary_note, "0.96%");
    assert_eq!(band.primary_note_tone, SummaryTone::Gain);

    assert_eq!(band.pc_items[0].value, "+¥3,000");
    assert_eq!(band.pc_items[0].note, "1.20%");
    assert_eq!(band.pc_items[0].note_tone, SummaryTone::Gain);
    assert_eq!(band.pc_items[1].value, "-¥609");
    assert_eq!(band.pc_items[1].note, "");
    assert_eq!(band.pc_items[2].value, "¥2,500");
    assert_eq!(band.pc_items[3].value, "100");
    assert_eq!(band.pc_items[4].value, "¥50");

    assert_eq!(band.breakdown[0].value, "+¥3,000");
    assert_eq!(band.breakdown[0].rate, "");
    assert_eq!(band.breakdown[0].tone, SummaryTone::Gain);
    assert_eq!(band.breakdown[1].value, "-¥609");
    assert_eq!(band.breakdown[1].tone, SummaryTone::Loss);
    assert_eq!(band.breakdown[1].rate, "");
    assert_eq!(band.details[0].value, "¥2,500");
    assert_eq!(band.details[1].value, "100");
    assert_eq!(band.details[2].value, "¥50");
}
