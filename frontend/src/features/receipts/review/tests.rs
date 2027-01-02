use super::*;
use crate::api::dto::DomesticStock;
use crate::features::receipts::ReceiptsTab;
use crate::features::receipts::filter::{ReceiptSearch, SearchKey};
use crate::testing::receipts;
use rust_decimal_macros::dec;

fn monthly_sales(rows: &[ReceiptRow]) -> Vec<Month> {
    super::monthly_sales(fills::merge(rows))
}

fn row(date: &str, code: &str, account: &str, amount: i32) -> ReceiptRow {
    let ReceiptRow::DomesticStock(mut stock) = receipts::domestic().remove(0) else {
        unreachable!()
    };
    stock.trade_date = date.into();
    stock.security_code = code.parse().unwrap();
    stock.account = account.parse().unwrap();
    stock.realized_profit_and_loss = Decimal::from(amount);
    ReceiptRow::DomesticStock(stock)
}

#[test]
fn groups_by_trade_date_code_and_account_before_counting() {
    let rows = [
        row("2025-12-30", "9901", "特定", 80),
        row("2026-01-05", "9901", "特定", 50),
        row("2026-01-05", "9901", "特定", -100),
        row("2026-01-05", "9901", "NISA", 50),
        row("2026-01-05", "9902", "特定", -300),
        row("2026-01-06", "9901", "特定", 50),
        row("2026-01-06", "9901", "特定", 50),
        row("2026-01-07", "9901", "特定", 100),
        row("2026-01-07", "9901", "特定", -100),
    ];
    let months = monthly_sales(&rows);
    assert_eq!(months.len(), 2);
    let january = &months[0];
    assert_eq!(january.key, "2026-01");
    assert_eq!(january.wins, 2);
    assert_eq!(january.profit, Decimal::from(150));
    assert_eq!(january.loss, Decimal::from(-350));
    assert_eq!(
        january
            .sales
            .iter()
            .map(|sale| sale.total.realized_profit_and_loss)
            .collect::<Vec<_>>(),
        [100, 50, -50, -300].map(Decimal::from)
    );
    assert_eq!(months[1].key, "2025-12");
    assert_eq!(months[1].profit, Decimal::from(80));
    assert_eq!(monthly_sales(&rows[7..]), [] as [Month; 0]);
    assert_eq!(monthly_sales(&receipts::dividends()), [] as [Month; 0]);
}

fn fill(
    shares: i32,
    price: Decimal,
    proceeds: i32,
    gross: i32,
    tax: i32,
    net: i32,
) -> DomesticStock {
    let ReceiptRow::DomesticStock(mut stock) = receipts::domestic().remove(0) else {
        unreachable!()
    };
    stock.shares = shares.into();
    stock.purchase_price = price;
    stock.proceeds = proceeds.into();
    stock.realized_profit_and_loss = gross.into();
    stock.taxes = tax.into();
    stock.realized_profit_and_loss_after_tax = net.into();
    stock
}

#[test]
fn single_sale_keeps_the_receipt_including_a_tax_refund() {
    let stock = fill(100, dec!(2100.5), 200_000, -10_050, -2_000, -8_050);
    let months = monthly_sales(&[ReceiptRow::DomesticStock(stock.clone())]);
    assert_eq!(months[0].sales.len(), 1);
    assert_eq!(months[0].sales[0].total, stock);
    assert_eq!(months[0].sales[0].fills, [] as [DomesticStock; 0]);
}

#[test]
fn split_sale_keeps_the_common_purchase_price_and_sums_receipt_amounts() {
    let months = monthly_sales(&[
        fill(100, dec!(1800.5), 200_000, 19_950, 4_000, 15_950).into(),
        fill(200, dec!(1800.5), 350_000, -10_100, -2_000, -8_100).into(),
    ]);
    assert_eq!(months[0].sales.len(), 1);
    assert_eq!(
        months[0].sales[0].total,
        fill(300, dec!(1800.5), 550_000, 9_850, 2_000, 7_850)
    );
}

#[test]
fn new_year_extends_the_calendar_without_new_receipts() {
    let rows = [
        row("2025-02-01", "9901", "特定", 100),
        row("2026-11-01", "9902", "特定", 400),
    ];
    let history = |year| History::new(ReceiptsTab::DomesticStock, &rows, (year, 12));
    let previous = history(2026);
    let current = history(2027);
    assert_ne!(previous, current);
    assert_eq!(current.first(), 2025);
    assert_eq!(current.current, 2027);
    assert_eq!(current.total, previous.total);
    assert_eq!(current.window(2025), previous.window(2025));
    assert_eq!(current.window(2027)[3], previous.net(2026));
    assert_eq!(current.window(2027)[4], None);
}

#[test]
fn split_sale_keeps_each_purchase_price() {
    let months = monthly_sales(&[
        fill(100, dec!(1200), 150_000, 30_000, 6_000, 24_000).into(),
        fill(300, dec!(1400), 480_000, 60_000, 12_000, 48_000).into(),
    ]);
    assert_eq!(
        months[0].sales[0]
            .fills
            .iter()
            .map(|fill| fill.purchase_price)
            .collect::<Vec<_>>(),
        [dec!(1200), dec!(1400)]
    );
}

#[test]
fn same_amount_rows_from_rakuten_are_not_deduplicated() {
    let months = monthly_sales(&[
        row("2026-11-10", "9901", "特定", 25_000),
        row("2026-10-06", "9902", "旧NISA", -3_950),
        row("2026-10-06", "9902", "旧NISA", -3_950),
    ]);
    assert_eq!(months[0].profit, Decimal::from(25_000));
    assert_eq!(months[1].sales.len(), 1);
    assert_eq!(months[1].loss, Decimal::from(-7_900));
    assert_eq!(months[1].wins, 0);
}

#[test]
fn review_matches_receipts_even_when_numeric_search_leaves_one_fill() {
    let rows = [
        row("2026-12-01", "9901", "特定", 12_345_678),
        row("2026-12-01", "9901", "特定", -250),
        row("2026-12-01", "9901", "NISA", 100),
        row("2026-12-01", "9902", "特定", 500),
        row("2026-11-01", "9901", "特定", 200),
    ];
    let tab = ReceiptsTab::DomesticStock;
    let check = |search: &ReceiptSearch, expected| {
        let filtered = search.filter_rows(tab, &rows);
        let sum: Decimal = monthly_sales(&filtered)
            .iter()
            .map(|m| m.profit + m.loss)
            .sum();
        assert_eq!(sum, Decimal::from(expected));
        assert_eq!(sum, tab.client_summary_triple(&filtered)[0]);
    };
    let mut search = ReceiptSearch::default();
    check(&search, 12_346_228);
    search.select_quick(SearchKey::Date, "2026-12".into());
    check(&search, 12_346_028);
    search.select_quick(SearchKey::Accounts, "特定".into());
    check(&search, 12_345_928);
    search.set_securities_query("9901".into());
    check(&search, 12_345_428);
    search.set_securities_query("345678".into());
    check(&search, 12_345_678);
    search.set_securities_query("該当なし".into());
    check(&search, 0);
}

#[test]
fn annual_sales_fill_the_calendar_and_only_total_visible_months() {
    let rows = [
        row("2024-02-01", "9901", "特定", 500),
        row("2026-03-01", "9901", "特定", 300),
        row("2026-03-01", "9901", "特定", -100),
        row("2026-11-12", "9902", "特定", -30),
        row("2026-12-15", "9901", "特定", 400),
    ];
    let report = yearly_sales(&rows, 2026, (2026, 11));
    assert_eq!(report.months.len(), 12);
    assert_eq!(report.count, 2);
    assert!(report.months[11].is_none());
    assert_eq!(report.selected(None), None);
    assert_eq!(report.selected(Some(1)), None);
    assert_eq!(report.selected(Some(2)), Some(2));
    let total = report.totals();
    assert_eq!((total.wins, total.losses), (1, 1));
    assert_eq!(total.profit, Some(dec!(200)));
    assert_eq!(total.loss, Some(dec!(-30)));
    assert_eq!(total.net, Some(dec!(170)));
    assert_eq!(
        total.net.unwrap(),
        report
            .months
            .iter()
            .flatten()
            .map(|m| m.profit + m.loss)
            .sum::<Decimal>()
    );
    let empty = yearly_sales(&rows, 2025, (2026, 11));
    assert_eq!(empty.selected(Some(2)), None);
    assert!(empty.months.iter().all(Option::is_none));
    assert_eq!(empty.count, 0);
}

#[test]
fn entry_uses_latest_match_or_chosen_year_within_bounds() {
    let rows = [
        row("2024-01-02", "9901", "特定", 100),
        row("2022-01-01", "9902", "特定", 200),
    ];
    assert_eq!(entry_year(&rows, None, 2022, 2026), 2024);
    assert_eq!(entry_year(&rows[1..], None, 2022, 2026), 2022);
    assert_eq!(entry_year(&rows, Some(2023), 2022, 2026), 2023);
    assert_eq!(entry_year(&rows, Some(2020), 2022, 2026), 2022);
    assert_eq!(entry_year(&rows, Some(2028), 2022, 2026), 2026);
    assert_eq!(entry_year(&[], Some(2023), 2022, 2026), 2026);
}

#[test]
fn annual_sales_distinguish_missing_outcomes_from_break_even() {
    let rows = [
        row("2026-01-01", "9901", "特定", 100),
        row("2026-02-01", "9902", "特定", -100),
        row("2026-03-01", "9903", "特定", 0),
    ];
    let amounts = |rows: &[ReceiptRow]| {
        let total = yearly_sales(rows, 2026, (2026, 11)).totals();
        (total.profit, total.loss, total.net)
    };
    assert_eq!(amounts(&[]), (None, None, None));
    assert_eq!(
        amounts(&rows[..1]),
        (Some(dec!(100)), None, Some(dec!(100)))
    );
    assert_eq!(
        amounts(&rows[1..]),
        (None, Some(dec!(-100)), Some(dec!(-100)))
    );
    assert_eq!(
        amounts(&rows),
        (Some(dec!(100)), Some(dec!(-100)), Some(dec!(0)))
    );
    assert_eq!(amounts(&rows[2..]), (None, None, Some(dec!(0))));
}

#[test]
fn annual_history_uses_receipt_tax_without_filtering_and_keeps_gaps() {
    let rows = [
        row("2018-12-01", "9901", "特定", 100),
        row("2023-06-02", "9901", "特定", 200),
        row("2026-01-01", "9902", "NISA", 300),
        row("2026-01-01", "9902", "NISA", -150),
        row("2026-01-02", "9901", "特定", -25),
    ];
    let tab = ReceiptsTab::DomesticStock;
    let history = History::new(tab, &rows, (2026, 12));
    assert_eq!(history.years[&2026].count, 2);
    assert_eq!(history.total.count, 4);
    assert_eq!(history.total.amounts, tab.client_summary_triple(&rows));
    assert_eq!(
        history.years[&2026].amounts,
        tab.client_summary_triple(&rows[2..])
    );
    let first = history.net(2018);
    let prior = history.net(2023);
    assert_eq!(
        history.window(2026),
        [None, prior, None, None, history.net(2026)]
    );
    assert_eq!(history.window(2022), [first, None, None, None, None]);
    let mut search = ReceiptSearch::default();
    search.select_quick(SearchKey::Accounts, "NISA".into());
    let filtered = search.review_rows(tab, &rows);
    assert_eq!(yearly_sales(&filtered, 2026, (2026, 12)).count, 1);
    assert_eq!(history.years[&2026].amounts[0], dec!(125));
}

#[test]
fn annual_history_includes_receipts_through_the_current_month() {
    let rows = [
        row("2026-12-31", "9901", "特定", 50),
        row("2027-01-31", "9901", "特定", 100),
        row("2027-02-01", "9901", "特定", 200),
        row("2028-01-01", "9901", "特定", 400),
    ];
    let tab = ReceiptsTab::DomesticStock;
    for month in [1, 2] {
        let history = History::new(tab, &rows, (2027, month));
        let end = month as usize;
        let amounts = tab.client_summary_triple(&rows[1..=end]);
        assert_eq!(history.years[&2027].amounts, amounts);
        assert_eq!(history.window(2027)[4], Some(amounts[2]));
        assert_eq!(history.total.count, end + 1);
        assert_eq!(
            history.total.amounts,
            tab.client_summary_triple(&rows[..=end])
        );
        assert_eq!(history.net(2028), None);
    }
}

#[test]
fn single_year_and_missing_base() {
    let tab = ReceiptsTab::Dividend;
    let rows = receipts::dividends();
    let history = History::new(tab, &rows[..1], (9999, 12));
    assert_eq!(history.years.len(), 1);
    assert_eq!(history.total.amounts, tab.client_summary_triple(&rows[..1]));
    assert_eq!(history.total.count, 1);
    assert_eq!(growth(Some(dec!(10)), None), None);
    assert_eq!(growth(Some(dec!(10)), Some(dec!(0))), None);
    assert_eq!(growth(Some(dec!(0)), Some(dec!(10))), Some(dec!(-100)));
    assert_eq!(growth(Some(dec!(30)), Some(dec!(20))), Some(dec!(50)));
}

#[test]
fn securities_count_merged_sales_including_zero_and_sum_to_annual_profit() {
    let rows = [
        row("2025-01-02", "9901", "特定", 600),
        row("2026-01-02", "9901", "特定", 100),
        row("2026-01-02", "9901", "特定", -150),
        row("2026-02-02", "9901", "NISA", 0),
        row("2026-02-03", "9902", "特定", 300),
    ];
    let report = yearly_sales(&rows, 2026, (2026, 12));
    assert_eq!(report.securities.len(), 2);
    assert_eq!(report.securities[0].profit, dec!(300));
    assert_eq!(report.securities[1].sales.len(), 2);
    assert_eq!(report.securities[1].sales[0].fills.len(), 2);
    assert_eq!(
        report.securities.iter().map(|s| s.profit).sum::<Decimal>(),
        report.totals().net.unwrap()
    );
}
