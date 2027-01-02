use super::*;
use crate::features::home;
use crate::features::receipts::filter::SearchKey;
use crate::testing::receipts;
use rust_decimal_macros::dec;

fn payment(date: &str, code: &str, net: Decimal) -> Dividend {
    let ReceiptRow::Dividend(mut row) = receipts::dividends().remove(0) else {
        unreachable!()
    };
    row.settlement_date = date.into();
    row.security_code = code.into();
    row.net_amount_received = net;
    row
}

fn review(rows: Vec<Dividend>, year: i32) -> Review {
    let rows: Vec<_> = rows.into_iter().map(ReceiptRow::Dividend).collect();
    monthly_dividends(&rows, &ReceiptSearch::default(), year, (2026, 11))
}

#[test]
fn sums_unrounded_net_per_product_and_security_like_home() {
    let previous = [
        payment("2025-10-01", "9901", dec!(1100000)),
        payment("2025-10-02", "9902", dec!(300)),
        payment("2025-01-01", "9903", dec!(50)),
    ];
    let mut second = payment("2026-10-02", "9901", dec!(0.45));
    second.account = "NISA".parse().unwrap();
    second.security_name = "架空電信電話ホールディングス".into();
    let fund = Dividend {
        product: "投資信託".into(),
        security_name: "架空投信".into(),
        ..payment("2026-10-03", "", dec!(1))
    };
    let current = [
        payment("2026-10-01", "9901", dec!(1100000.34)),
        second,
        Dividend {
            security_name: "架空投信B".into(),
            ..fund.clone()
        },
        Dividend {
            security_code: "9901".into(),
            ..fund.clone()
        },
        fund.clone(),
        fund,
        payment("2026-05-01", "9902", dec!(25)),
    ];
    let result = review(previous.iter().chain(&current).cloned().collect(), 2026);
    assert_eq!(result.count, 7);
    assert_eq!(result.months.len(), 3);
    let october = &result.months[0];
    assert_eq!(october.amounts.current, Some(dec!(1100004.79)));
    assert_eq!(october.amounts.change, Change::Amount(dec!(-295.21)));
    assert_eq!(october.securities.len(), 5);
    assert_eq!(
        october.securities[0].amounts.change,
        Change::Amount(dec!(-300))
    );
    assert_eq!(
        october.securities[1].amounts.change,
        Change::Amount(dec!(2))
    );
    assert_eq!(
        october.securities[4].amounts.change,
        Change::Amount(dec!(0.79))
    );
    assert_eq!(october.securities[4].payments.len(), 3);
    let mut totals = [[Decimal::ZERO; 12]; 2];
    for m in result.months {
        let index = (m.number - 1) as usize;
        totals[0][index] = m.amounts.previous.unwrap_or_default();
        totals[1][index] = m.amounts.current.unwrap_or_default();
    }
    assert_eq!(
        totals,
        [
            home::monthly_net_totals(&previous),
            home::monthly_net_totals(&current)
        ]
    );
}

#[test]
fn detail_sums_both_years_across_accounts_and_keeps_distinct_dates_and_prices() {
    let result = review(
        vec![
            payment("2025-10-01", "9901", dec!(400)),
            payment("2026-10-01", "9901", dec!(400)),
            Dividend {
                account: "NISA".parse().unwrap(),
                taxes: Decimal::ZERO,
                ..payment("2026-10-01", "9901", dec!(500))
            },
            Dividend {
                security_name: "架空新電信".into(),
                shares: dec!(25),
                unit_price: dec!(4.25),
                dividends_before_tax: dec!(106.25),
                taxes: dec!(21),
                ..payment("2026-10-02", "9901", dec!(85.25))
            },
        ],
        2026,
    );
    let security = &result.months[0].securities[0];
    let [Some(previous), Some(current)] = security.totals(2026) else {
        panic!()
    };
    assert_eq!(Some(previous.net), security.amounts.previous);
    assert_eq!(Some(current.net), security.amounts.current);
    assert_eq!(previous.gross - previous.tax, previous.net);
    assert_eq!(current.gross - current.tax, current.net);
    assert_eq!((previous.shares, current.shares), (dec!(100), dec!(225)));
    assert_eq!(current.gross, dec!(1106.25));
    assert_eq!(current.tax, dec!(121));
    assert_eq!(current.dates, BTreeSet::from(["2026-10-01", "2026-10-02"]));
    assert_eq!(current.prices, [Some(dec!(5)), Some(dec!(4.25))]);
    assert_eq!(security.payments[0].security_name, "架空新電信");
}

#[test]
fn detail_distinguishes_zero_price_from_missing_price_in_the_same_month() {
    let result = review(
        vec![
            Dividend {
                unit_price: Decimal::ZERO,
                dividends_before_tax: Decimal::ZERO,
                taxes: Decimal::ZERO,
                ..payment("2025-10-01", "9901", dec!(0))
            },
            Dividend {
                unit_price: Decimal::ZERO,
                ..payment("2025-10-02", "9901", dec!(400))
            },
        ],
        2025,
    );
    let [previous, current] = result.months[0].securities[0].totals(2025);
    assert!(previous.is_none());
    assert_eq!(current.unwrap().prices, [Some(Decimal::ZERO), None]);
}

#[test]
fn detail_deduplicates_prices_before_rounding() {
    let rows = [dec!(4.251), dec!(4.254), dec!(4.2540)]
        .into_iter()
        .enumerate()
        .map(|(index, unit_price)| Dividend {
            unit_price,
            ..payment(&format!("2026-10-0{}", index + 1), "9901", dec!(400))
        })
        .collect();
    let result = review(rows, 2026);
    let [_, current] = result.months[0].securities[0].totals(2026);
    assert_eq!(
        current.unwrap().prices,
        [Some(dec!(4.251)), Some(dec!(4.254))]
    );
}

#[test]
fn months_with_history_compare_missing_payments_to_zero_through_today() {
    let rows = vec![
        payment("2025-03-01", "9901", dec!(100)),
        payment("2026-02-01", "9902", dec!(70)),
        payment("2026-03-01", "9902", dec!(101)),
        payment("2026-04-01", "9903", dec!(0)),
        payment("2026-11-01", "9904", dec!(50)),
        payment("2025-12-01", "9905", dec!(80)),
    ];
    let result = review(rows.clone(), 2026);
    assert_eq!(
        result
            .months
            .iter()
            .map(|m| m.amounts.change)
            .collect::<Vec<_>>(),
        [
            Change::Missing,
            Change::Amount(dec!(50)),
            Change::Amount(dec!(0)),
            Change::Amount(dec!(1)),
            Change::Missing
        ]
    );
    assert_eq!(result.months[2].amounts.current, Some(dec!(0)));
    assert_eq!(
        result.months[3].securities[1].amounts.change,
        Change::Missing
    );
    assert_eq!(
        result.months[0].securities[0].amounts.change,
        Change::Missing
    );
    assert_eq!(
        result.months[1].securities[0].amounts.change,
        Change::Amount(dec!(50))
    );
    let prior = review(rows, 2025);
    assert_eq!(prior.count, 2);
    assert_eq!(prior.months[0].amounts.change, Change::Missing);

    let future = review(
        vec![
            payment("2025-12-01", "9905", dec!(80)),
            payment("2026-12-01", "9905", dec!(100)),
        ],
        2026,
    );
    assert_eq!(future.months[0].amounts.change, Change::Missing);
}

#[test]
fn current_month_compares_payments_and_recognizes_a_shift_from_the_previous_month() {
    let result = review(
        vec![
            payment("2025-11-01", "9901", dec!(100)),
            payment("2026-11-01", "9901", dec!(160)),
            payment("2025-11-01", "9902", dec!(100)),
            payment("2026-11-01", "9902", dec!(80)),
            payment("2025-10-31", "9903", dec!(40)),
            payment("2026-11-01", "9903", dec!(50)),
        ],
        2026,
    );
    let november = &result.months[0];
    assert_eq!(november.amounts.change, Change::Amount(dec!(90)));
    assert_eq!(
        november.securities[0].amounts.change,
        Change::Amount(dec!(60))
    );
    assert_eq!(
        november.securities[1].amounts.change,
        Change::Amount(dec!(-20))
    );
    assert_eq!(
        november.securities[2].amounts.change,
        Change::Shifted((2025, 10))
    );
    let [previous, current] = november.securities[2].totals(2026);
    assert!(previous.is_none());
    assert_eq!(current.unwrap().net, dec!(50));
}

#[test]
fn current_month_without_payments_counts_as_zero_only_when_imported() {
    let rows = [
        ReceiptRow::Dividend(payment("2025-11-01", "9901", dec!(100))),
        ReceiptRow::Dividend(payment("2026-11-01", "9902", dec!(40))),
    ];
    let mut search = ReceiptSearch::default();
    search.set_securities_query("9901".into());
    let imported = monthly_dividends(&rows, &search, 2026, (2026, 11));
    let november = &imported.months[0];
    assert_eq!(november.amounts.change, Change::Amount(dec!(-100)));
    assert_eq!(
        november.securities[0].amounts.change,
        Change::Amount(dec!(-100))
    );

    let pending = monthly_dividends(&rows[..1], &search, 2026, (2026, 11));
    assert_eq!(pending.months[0].amounts.change, Change::Missing);
    assert_eq!(
        pending.months[0].securities[0].amounts.change,
        Change::Missing
    );
}

#[test]
fn missing_payments_count_as_zero_only_through_the_last_unfiltered_month() {
    let rows = [
        payment("2025-10-08", "9901", dec!(300)),
        payment("2025-09-10", "9901", dec!(200)),
        payment("2026-09-30", "9902", dec!(90)),
        payment("2025-10-04", "9902", dec!(40)),
    ];
    let result = review(rows.to_vec(), 2026);
    let october = &result.months[0];
    assert_eq!(october.amounts.previous, Some(dec!(340)));
    assert_eq!(october.amounts.current, None);
    assert_eq!(october.amounts.change, Change::Missing);
    assert_eq!(october.securities[0].amounts.change, Change::Missing);
    assert_eq!(
        october.securities[1].amounts.change,
        Change::Shifted((2026, 9))
    );
    assert_eq!(result.months[1].amounts.change, Change::Amount(dec!(-110)));

    let rows = rows.map(ReceiptRow::Dividend);
    let mut search = ReceiptSearch::default();
    search.set_securities_query("9901".into());
    let filtered = monthly_dividends(&rows, &search, 2026, (2026, 11));
    assert_eq!(filtered.months[0].amounts.change, Change::Missing);
    let september = &filtered.months[1];
    assert_eq!(september.amounts.change, Change::Amount(dec!(-200)));
    assert_eq!(
        september.securities[0].amounts.change,
        Change::Amount(dec!(-200))
    );
}

#[test]
fn nearby_payments_only_explain_shifts_without_entering_the_detail() {
    let rows = vec![
        payment("2024-12-31", "9901", dec!(30)),
        payment("2026-01-02", "9901", dec!(40)),
        payment("2025-09-30", "9902", dec!(50)),
        payment("2025-09-30", "9902", dec!(10)),
        payment("2026-10-01", "9902", dec!(70)),
        payment("2025-12-30", "9903", dec!(80)),
        payment("2026-01-01", "9901", dec!(90)),
    ];
    let result = review(rows.clone(), 2026);
    assert_eq!(result.count, 3);
    assert_eq!(result.months[1].amounts.change, Change::Amount(dec!(70)));
    let [previous, current] = result.months[2].securities[0].totals(2026);
    assert_eq!(previous.unwrap().net, dec!(60));
    assert!(current.is_none());
    let [previous, current] = result.months[3].securities[0].totals(2026);
    assert!(previous.is_none());
    assert_eq!(current.unwrap().net, dec!(130));
    assert_eq!(
        result.months[1].securities[0].amounts.change,
        Change::Shifted((2025, 9))
    );
    assert_eq!(result.months[2].amounts.change, Change::Amount(dec!(-60)));
    assert_eq!(
        result.months[2].securities[0].amounts.change,
        Change::Shifted((2026, 10))
    );
    assert_eq!(
        result.months[3].securities[0].amounts.change,
        Change::Shifted((2024, 12))
    );
    let prior = review(rows, 2025);
    assert_eq!(
        prior.months[0]
            .securities
            .iter()
            .find(|s| s.payments[0].security_code == "9901")
            .unwrap()
            .amounts
            .change,
        Change::Shifted((2026, 1))
    );
}

#[test]
fn both_years_share_filters_and_ignore_the_detail_period() {
    let rows = receipts::dividends();
    let mut search = ReceiptSearch::default();
    search.selected_queries.period.select_year("2023".into());
    search.select_quick(SearchKey::Accounts, "特定".into());
    search.select_quick(SearchKey::Products, "国内株式".into());
    search.set_securities_query("9910".into());
    let result = monthly_dividends(&rows, &search, 2026, (2026, 11));
    assert_eq!(result.count, 1);
    assert_eq!(result.months[0].amounts.change, Change::Amount(dec!(400)));
    assert_eq!(search.selected_queries.period.query, "2023");
}

#[test]
fn yearly_totals_keep_previous_payments_even_for_future_months() {
    let report = review(
        vec![
            payment("2025-01-01", "9903", dec!(90)),
            payment("2025-02-01", "9901", dec!(100)),
            payment("2025-12-01", "9904", dec!(80.25)),
            payment("2026-02-01", "9901", dec!(150.75)),
            payment("2026-07-01", "9902", dec!(200)),
            payment("2026-12-01", "9904", dec!(300)),
        ],
        2026,
    )
    .into_year();
    assert_eq!(report.count, 2);
    assert_eq!(report.months.len(), 12);
    let january = report.months[0].as_ref().unwrap();
    assert_eq!(january.amounts.previous, Some(dec!(90)));
    assert_eq!(january.amounts.current, None);
    assert_eq!(january.amounts.change, Change::Amount(dec!(-90)));
    assert_eq!(january.securities[0].amounts, january.amounts);
    assert_eq!(january.securities[0].payments[0].security_code, "9903");
    let december = report.months[11].as_ref().unwrap();
    assert_eq!(december.amounts.previous, Some(dec!(80.25)));
    assert_eq!(december.amounts.current, None);
    assert_eq!(december.amounts.change, Change::Missing);
    assert_eq!(december.securities[0].payments.len(), 1);
    assert_eq!(report.selected(None), None);
    assert_eq!(report.selected(Some(3)), None);
    assert_eq!(report.selected(Some(11)), Some(11));
    let total = report.totals();
    assert_eq!(total.previous, Some(dec!(270.25)));
    assert_eq!(total.current, Some(dec!(350.75)));
    assert_eq!(total.change, Change::Amount(dec!(80.50)));
}

#[test]
fn annual_difference_requires_previous_records_and_distinguishes_empty_years() {
    let rows = vec![
        payment("2025-05-01", "9901", dec!(50)),
        payment("2025-09-01", "9902", dec!(80)),
    ];
    let first = review(rows.clone(), 2025).into_year();
    assert_eq!(
        first.totals(),
        Comparison {
            previous: None,
            current: Some(dec!(130)),
            change: Change::Missing,
        }
    );
    let prior_only = review(rows.clone(), 2026).into_year();
    assert_eq!(prior_only.count, 0);
    assert_eq!(prior_only.selected(None), None);
    assert_eq!(
        prior_only.months[8].as_ref().unwrap().amounts.change,
        Change::Missing
    );
    assert_eq!(
        prior_only.totals(),
        Comparison {
            previous: Some(dec!(130)),
            current: None,
            change: Change::Amount(dec!(-130)),
        }
    );
    let empty = review(rows, 2024).into_year();
    assert!(empty.months.iter().all(Option::is_none));
    assert_eq!(empty.selected(None), None);
    assert_eq!(
        empty.totals(),
        Comparison {
            previous: None,
            current: None,
            change: Change::Missing,
        }
    );
}

#[test]
fn annual_securities_combine_months_and_compare_the_whole_previous_year() {
    let report = review(
        vec![
            payment("2025-01-02", "9902", dec!(20)),
            payment("2025-12-02", "9903", dec!(10)),
            payment("2026-03-01", "9901", dec!(30)),
            payment("2026-04-02", "9902", dec!(15)),
            payment("2026-06-02", "9902", dec!(55)),
        ],
        2026,
    )
    .into_year();
    assert_eq!(report.securities.len(), 2);
    let first = &report.securities[0];
    assert_eq!(first.amounts.previous, Some(dec!(20)));
    assert_eq!(first.amounts.current, Some(dec!(70)));
    assert_eq!(first.payments.len(), 3);
    let total = report.totals().current;
    assert_eq!(
        report
            .securities
            .iter()
            .filter_map(|s| s.amounts.current)
            .sum::<Decimal>(),
        total.unwrap()
    );
    assert_eq!(
        crate::features::receipts::review::percentage(first.amounts.current, total),
        Some(dec!(70))
    );
}
