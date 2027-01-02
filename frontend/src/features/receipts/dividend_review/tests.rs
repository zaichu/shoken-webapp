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
fn renamed_fund_compares_both_years_under_current_name() {
    use shared::fund_name;
    let rows = [
        (fund_name::PREVIOUS, "2025-03-01", dec!(300)),
        (fund_name::CURRENT, "2026-03-01", dec!(500)),
    ]
    .map(|(name, date, amount)| Dividend {
        product: "投資信託".into(),
        security_name: name.into(),
        ..payment(date, "", amount)
    });
    let result = review(rows.into(), 2026);
    let securities = &result.months[0].securities;
    assert_eq!(securities.len(), 1);
    assert_eq!(
        securities[0].amounts.growth().unwrap().round_dp(1),
        dec!(66.7)
    );
    assert_eq!(result.securities.len(), 1);
    assert_eq!(result.securities[0].amounts, securities[0].amounts);
    assert_eq!(securities[0].name(), fund_name::CURRENT);
    assert_eq!(securities[0].payments[1].security_name, fund_name::PREVIOUS);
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
    assert_eq!(october.amounts.previous, Some(dec!(1100300)));
    assert_eq!(october.securities.len(), 5);
    assert_eq!(october.securities[0].amounts.growth(), Some(dec!(-100)));
    assert_eq!(october.securities[1].amounts.current, Some(dec!(2)));
    assert_eq!(october.securities[1].amounts.growth(), None);
    assert_eq!(
        october.securities[4].amounts.current,
        Some(dec!(1100000.79))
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
fn growth_requires_a_nonzero_previous_amount_and_counts_missing_current_as_zero() {
    let result = review(
        vec![
            payment("2025-01-01", "9901", dec!(0)),
            payment("2026-01-01", "9901", dec!(30)),
            payment("2026-02-01", "9902", dec!(70)),
            payment("2025-03-01", "9903", dec!(40)),
            payment("2026-03-01", "9903", dec!(0)),
            payment("2025-12-01", "9904", dec!(80)),
            payment("2026-12-01", "9904", dec!(100)),
        ],
        2026,
    );
    assert_eq!(result.count, 3);
    let months = &result.months;
    assert_eq!(months[0].amounts.current, None);
    assert_eq!(months[1].amounts.current, Some(dec!(0)));
    for (month, expected) in months
        .iter()
        .zip([Some(dec!(-100)), Some(dec!(-100)), None, None])
    {
        assert_eq!(month.amounts.growth(), expected);
        assert_eq!(month.securities[0].amounts.growth(), expected);
    }
}

#[test]
fn securities_keep_amount_difference_order_when_growth_order_differs() {
    let result = review(
        vec![
            payment("2025-11-01", "9901", dec!(200)),
            payment("2026-11-01", "9901", dec!(260)),
            payment("2025-11-01", "9902", dec!(50)),
            payment("2026-11-01", "9902", dec!(30)),
            payment("2025-10-31", "9903", dec!(40)),
            payment("2026-11-01", "9903", dec!(400)),
        ],
        2026,
    );
    let november = &result.months[0];
    assert_eq!(november.amounts.growth(), Some(dec!(176)));
    assert_eq!(november.securities[0].amounts.growth(), Some(dec!(30)));
    assert_eq!(november.securities[1].amounts.growth(), Some(dec!(-40)));
    assert_eq!(november.securities[2].amounts.growth(), None);
    let [previous, current] = november.securities[2].totals(2026);
    assert!(previous.is_none());
    assert_eq!(current.unwrap().net, dec!(400));
    let october = &result.months[1];
    assert_eq!(october.amounts.growth(), Some(dec!(-100)));
    assert_eq!(october.securities[0].amounts.growth(), Some(dec!(-100)));
}

#[test]
fn filtered_growth_uses_matching_payments_in_both_years() {
    let rows = [
        payment("2025-10-08", "9901", dec!(300)),
        payment("2025-09-10", "9901", dec!(200)),
        payment("2026-09-30", "9902", dec!(90)),
        payment("2025-10-04", "9902", dec!(40)),
    ]
    .map(ReceiptRow::Dividend);
    let mut search = ReceiptSearch::default();
    let report = monthly_dividends(&rows, &search, 2026, (2026, 11));
    assert_eq!(report.months[0].amounts.growth(), Some(dec!(-100)));
    assert_eq!(report.months[1].amounts.growth(), Some(dec!(-55)));
    search.set_securities_query("9901".into());
    let filtered = monthly_dividends(&rows, &search, 2026, (2026, 11));
    assert_eq!(filtered.months[1].amounts.growth(), Some(dec!(-100)));
    assert_eq!(filtered.into_year().totals().growth(), Some(dec!(-100)));
}

#[test]
fn annual_growth_matches_history_even_for_empty_years_and_zero_previous_year() {
    use crate::features::receipts::review::{self, History};
    let rows = [
        payment("2023-12-31", "9901", dec!(0)),
        payment("2024-01-01", "9901", dec!(120)),
        payment("2024-11-30", "9902", dec!(10.25)),
        payment("2025-02-01", "9902", dec!(20.5)),
        payment("2026-12-31", "9902", dec!(100)),
    ]
    .map(ReceiptRow::Dividend);
    let today = (2026, 11);
    let history = History::new(ReceiptsTab::Dividend, &rows, today);
    for year in 2023..=2026 {
        let totals = monthly_dividends(&rows, &ReceiptSearch::default(), year, today)
            .into_year()
            .totals();
        assert_eq!(
            totals.growth(),
            review::growth(history.net(year), history.net(year - 1))
        );
    }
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
    assert_eq!(result.months[0].amounts.current, Some(dec!(400)));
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
    assert_eq!(january.amounts.growth(), Some(dec!(-100)));
    assert_eq!(january.securities[0].amounts, january.amounts);
    assert_eq!(january.securities[0].payments[0].security_code, "9903");
    let december = report.months[11].as_ref().unwrap();
    assert_eq!(december.amounts.previous, Some(dec!(80.25)));
    assert_eq!(december.amounts.current, None);
    assert_eq!(december.amounts.growth(), Some(dec!(-100)));
    assert_eq!(december.securities[0].payments.len(), 1);
    assert_eq!(report.selected(None), None);
    assert_eq!(report.selected(Some(3)), None);
    assert_eq!(report.selected(Some(11)), Some(11));
    let total = report.totals();
    assert_eq!(total.previous, Some(dec!(270.25)));
    assert_eq!(total.current, Some(dec!(350.75)));
    assert_eq!(total.growth().unwrap().round_dp(1), dec!(29.8));
}

#[test]
fn annual_growth_requires_previous_records_and_distinguishes_empty_years() {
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
        }
    );
    let prior_only = review(rows.clone(), 2026).into_year();
    assert_eq!(prior_only.count, 0);
    assert_eq!(prior_only.selected(None), None);
    assert_eq!(
        prior_only.months[8].as_ref().unwrap().amounts.growth(),
        Some(dec!(-100))
    );
    assert_eq!(
        prior_only.totals(),
        Comparison {
            previous: Some(dec!(130)),
            current: None,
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
