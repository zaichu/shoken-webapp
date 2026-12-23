use super::*;
use crate::features::receipts::kind;
use crate::features::receipts::kind::{ReceiptItem, ReceiptRow};
use rust_decimal::Decimal;

fn saved_dividend_row() -> ReceiptRow {
    ReceiptItem::Dividend(
        serde_json::from_value(serde_json::json!({
            "id": "id1",
            "settlement_date": "2024-06-15",
            "product": "NISA",
            "account": "特定",
            "security_code": "9910",
            "security_name": "TELE",
            "unit_price": 150,
            "shares": 100,
            "dividends_before_tax": 5000,
            "taxes": 1000,
            "net_amount_received": 4000,
            "created_at": "2024-06-15T00:00:00Z"
        }))
        .expect("dividend"),
    )
}

fn saved_domestic_row() -> ReceiptRow {
    ReceiptItem::DomesticStock(
        serde_json::from_value(serde_json::json!({
            "id": "id2",
            "trade_date": "2024-06-15",
            "settlement_date": "2024-06-15",
            "security_code": "9904",
            "security_name": "架空",
            "account": "NISA",
            "shares": 100,
            "asked_price": 3000.00,
            "proceeds": 300_000.00,
            "purchase_price": 2500.00,
            "realized_profit_and_loss": 50000.00,
            "taxes": 10000.00,
            "realized_profit_and_loss_after_tax": 40000.00,
            "created_at": "2024-06-15T00:00:00Z"
        }))
        .expect("domestic stock"),
    )
}

fn saved_mutualfund_row() -> ReceiptRow {
    ReceiptItem::MutualFund(
        serde_json::from_value(serde_json::json!({
            "id": "id3",
            "trade_date": "2024-06-15",
            "settlement_date": "2024-06-15",
            "fund_name": "ABC Fund",
            "dividends": "0",
            "account": "特定",
            "shares": 10000,
            "exchange_rate": 100,
            "cancellation_unit_price_yen": 15000,
            "cancellation_amount_yen": 1_500_000,
            "average_acquisition_price_yen": 14000,
            "realized_profit_and_loss": 100_000,
            "taxes": 20000,
            "realized_profit_and_loss_after_tax": 80000,
            "created_at": "2024-06-15T00:00:00Z"
        }))
        .expect("mutualfund"),
    )
}

#[test]
fn tab_columns_and_card_fields_match_row_cells() {
    for (tab, row) in [
        (ReceiptsTab::Dividend, saved_dividend_row()),
        (ReceiptsTab::DomesticStock, saved_domestic_row()),
        (ReceiptsTab::MutualFund, saved_mutualfund_row()),
    ] {
        let count = row.cells().len();
        assert_eq!(tab.columns().len(), count, "{tab:?}");
        let fields = tab.card_fields();
        for field in [fields.name, fields.date, fields.account] {
            assert!(field < count, "{tab:?}: {field}");
        }
    }
}

fn fraction_digits(text: &str) -> usize {
    text.split('.').nth(1).map_or(0, str::len)
}

fn dividend_row_with_amounts(before_tax: f64, taxes: f64, net: f64) -> ReceiptRow {
    ReceiptItem::Dividend(
        serde_json::from_value(serde_json::json!({
            "id": "id-dec",
            "settlement_date": "2024-06-15",
            "product": "NISA",
            "account": "特定",
            "security_code": "9910",
            "security_name": "TELE",
            "unit_price": 150,
            "shares": 100,
            "dividends_before_tax": before_tax,
            "taxes": taxes,
            "net_amount_received": net,
            "created_at": "2024-06-15T00:00:00Z"
        }))
        .expect("dividend"),
    )
}

#[test]
fn dividend_row_amounts_pad_fraction_to_two_digits() {
    for row in [
        dividend_row_with_amounts(1213.1, 246.4, 966.7),
        dividend_row_with_amounts(1213.11, 246.44, 966.67),
    ] {
        let cells = row.cells();
        for cell in [&cells[7], &cells[8], &cells[9]] {
            assert_eq!(fraction_digits(cell.text()), 2, "{}", cell.text());
        }
    }
    let cells = saved_dividend_row().cells();
    for cell in [&cells[7], &cells[8], &cells[9]] {
        assert_eq!(fraction_digits(cell.text()), 0, "{}", cell.text());
    }
}

#[test]
fn tab_filters_keep_distinct_amount_and_category_rules() {
    for tab in ReceiptsTab::ALL {
        let config = tab.filter_config();
        assert_eq!(
            config.string_fields.unwrap().len(),
            match tab {
                ReceiptsTab::Dividend => 4,
                ReceiptsTab::DomesticStock => 3,
                ReceiptsTab::MutualFund => 2,
            }
        );
        assert_eq!(
            config.amount_fields.map(|fields| fields.len()),
            match tab {
                ReceiptsTab::Dividend | ReceiptsTab::DomesticStock => Some(5),
                ReceiptsTab::MutualFund => None,
            }
        );
        assert_eq!(tab.product_category(), tab == ReceiptsTab::Dividend);
        assert!(tab.account_category());
        assert!(
            config.year_search
                && config.year_month_search
                && config.date_search
                && config.date_range_search
        );
    }
}

#[test]
fn tab_definitions_cover_display_labels() {
    let mut slugs = Vec::new();
    for tab in ReceiptsTab::ALL {
        slugs.push(tab.slug());
        assert!(!tab.date_label().is_empty(), "{tab:?}");
        assert!(!tab.headline_label().is_empty(), "{tab:?}");
        assert!(!tab.summary_primary_label().is_empty(), "{tab:?}");
        for header in tab.compact_headers() {
            assert!(
                tab.columns().iter().any(|column| column.header == *header),
                "{tab:?}: {header}"
            );
        }
    }
    assert_eq!(slugs, ["dividend", "domesticstock", "mutualfund"]);
}

#[test]
fn api_summaries_accept_only_the_matching_tab() {
    let values = [
        Decimal::new(100, 0),
        Decimal::new(20, 0),
        Decimal::new(80, 0),
    ];
    let summaries = [
        ReceiptSummary::Dividend(DividendSummary {
            total_dividends_before_tax: values[0],
            total_taxes: values[1],
            total_net_amount_received: values[2],
        }),
        ReceiptSummary::DomesticStock(DomesticStockSummary {
            total_realized_profit_and_loss: values[0],
            total_taxes: values[1],
            total_realized_profit_and_loss_after_tax: values[2],
        }),
        ReceiptSummary::MutualFund(MutualfundSummary {
            total_realized_profit_and_loss: values[0],
            total_taxes: values[1],
            total_realized_profit_and_loss_after_tax: values[2],
        }),
    ];
    for (index, tab) in ReceiptsTab::ALL.into_iter().enumerate() {
        for (summary_index, summary) in summaries.iter().enumerate() {
            assert_eq!(
                tab.api_summary_triple(summary),
                (index == summary_index).then_some(values)
            );
        }
    }
}

#[test]
fn tab_label_shows_count_only_when_ready() {
    for tab in ReceiptsTab::ALL {
        assert_eq!(tab.tab_label(None), tab.label());
    }
    assert_eq!(
        ReceiptsTab::Dividend.tab_label(Some(33)),
        format!(
            "{} {}",
            ReceiptsTab::Dividend.label(),
            crate::ui::labels::count(33)
        )
    );
    assert!(
        ReceiptsTab::DomesticStock
            .tab_label(Some(0))
            .contains("0件")
    );
}

#[test]
fn dividend_totals_keeps_signed_amounts_and_empty_totals() {
    let row = |before_tax: i64, taxes: i64, net: i64| {
        ReceiptItem::Dividend(
            serde_json::from_value(serde_json::json!({
                "id": "id1",
                "settlement_date": "2024-06-15",
                "product": "特定口座",
                "account": "特定",
                "security_code": "9910",
                "security_name": "TELE",
                "unit_price": 30.0,
                "shares": 100,
                "dividends_before_tax": before_tax,
                "taxes": taxes,
                "net_amount_received": net,
                "created_at": "2024-06-15T00:00:00Z"
            }))
            .expect("dividend"),
        )
    };
    let rows = vec![row(15000, 3047, 11953), row(-5000, -1000, -4000)];
    assert_eq!(
        dividend_totals(&rows),
        DividendSummary {
            total_dividends_before_tax: Decimal::from(10000),
            total_taxes: Decimal::from(2047),
            total_net_amount_received: Decimal::from(7953),
        }
    );
    assert_eq!(
        dividend_totals(&[]),
        DividendSummary {
            total_dividends_before_tax: Decimal::ZERO,
            total_taxes: Decimal::ZERO,
            total_net_amount_received: Decimal::ZERO,
        }
    );
}

#[test]
fn receipt_item_delegates_all_accessors() {
    let item = ReceiptItem::Dividend(
        serde_json::from_value(serde_json::json!({
            "id": "id1",
            "settlement_date": "2024-06-15",
            "product": "NISA",
            "account": "特定",
            "security_code": "9910",
            "security_name": "TELE",
            "unit_price": 150.00,
            "shares": 100,
            "dividends_before_tax": 50.00,
            "taxes": 10.00,
            "net_amount_received": 40.00,
            "created_at": "2024-06-15T00:00:00Z"
        }))
        .expect("deserialize"),
    );

    assert_eq!(item.date(), "2024-06-15");
    assert_eq!(item.code(), "9910");
    assert_eq!(item.name(), "TELE");
    assert_eq!(item.account(), "特定");
    assert_eq!(item.product(), "NISA");
    assert!(item.is_specific());
    assert_ne!(item.cells(), [] as [ReceiptCell; 0]);
    assert_ne!(item.raw_key(), "");
    assert_eq!(item.search_amount(0), Decimal::new(15000, 2));
    let (a, b, c) = item.summary_amounts();
    assert_eq!(a, Decimal::new(5000, 2));
    assert_eq!(b, Decimal::new(1000, 2));
    assert_eq!(c, Decimal::new(4000, 2));
    assert_eq!(item.realized_pnl(), Decimal::ZERO);
}

#[test]
fn receipt_row_saved_delegates_all_accessors() {
    let row = saved_domestic_row();

    assert_eq!(row.date(), "2024-06-15");
    assert_eq!(row.code(), "9904");
    assert_eq!(row.name(), "架空");
    assert_eq!(row.account(), "NISA");
    assert_eq!(row.product(), "");
    assert!(!row.is_specific());
    assert_ne!(row.cells(), [] as [ReceiptCell; 0]);
    assert_ne!(row.raw_key(), "");
    assert_eq!(row.search_amount(0), Decimal::new(100, 0));
    let (a, b, c) = row.summary_amounts();
    assert_eq!(a, Decimal::new(5_000_000, 2));
    assert_eq!(b, Decimal::new(1_000_000, 2));
    assert_eq!(c, Decimal::new(4_000_000, 2));
    assert_eq!(row.realized_pnl(), Decimal::new(5_000_000, 2));
    assert_eq!(row.saved_id(), Some("id2"));
}

#[test]
fn receipt_row_dividend_saved_delegates_all_accessors() {
    let row = saved_dividend_row();

    assert_eq!(row.date(), "2024-06-15");
    assert_eq!(row.code(), "9910");
    assert_eq!(row.name(), "TELE");
    assert_eq!(row.account(), "特定");
    assert_eq!(row.product(), "NISA");
    assert!(row.is_specific());
    assert_ne!(row.cells(), [] as [ReceiptCell; 0]);
    assert_ne!(row.raw_key(), "");
    assert_eq!(row.search_amount(0), Decimal::from(150));
    let (a, b, c) = row.summary_amounts();
    assert_eq!(a, Decimal::from(5000));
    assert_eq!(b, Decimal::from(1000));
    assert_eq!(c, Decimal::from(4000));
    assert_eq!(row.realized_pnl(), Decimal::ZERO);
    assert_eq!(row.saved_id(), Some("id1"));
}

#[test]
fn mutualfund_item_delegates_all_accessors() {
    let item = ReceiptItem::MutualFund(
        serde_json::from_value(serde_json::json!({
            "id": "id3",
            "trade_date": "2024-06-15",
            "settlement_date": "2024-06-15",
            "fund_name": "ABC Fund",
            "dividends": "0",
            "account": "特定",
            "shares": 10000,
            "exchange_rate": 100,
            "cancellation_unit_price_yen": 15000,
            "cancellation_amount_yen": 1_500_000,
            "average_acquisition_price_yen": 14000,
            "realized_profit_and_loss": 100_000,
            "taxes": 20000,
            "realized_profit_and_loss_after_tax": 80000,
            "created_at": "2024-06-15T00:00:00Z"
        }))
        .expect("deserialize"),
    );

    assert_eq!(item.date(), "2024-06-15");
    assert_eq!(item.code(), "");
    assert_eq!(item.name(), "ABC Fund");
    assert_eq!(item.account(), "特定");
    assert_eq!(item.product(), "");
    assert!(item.is_specific());
    assert_ne!(item.cells(), [] as [ReceiptCell; 0]);
    assert_ne!(item.raw_key(), "");
    assert_eq!(item.search_amount(0), Decimal::ZERO);
    let (a, b, c) = item.summary_amounts();
    assert_eq!(a, Decimal::from(100_000));
    assert_eq!(b, Decimal::from(20000));
    assert_eq!(c, Decimal::from(80000));
    assert_eq!(item.realized_pnl(), Decimal::ZERO);
}

#[test]
fn product_matches_returns_true_for_matching_product() {
    let row = saved_dividend_row();
    assert!(kind::product_matches(&row, "nisa"));
}

#[test]
fn mutualfund_exchange_rate_keeps_display_search_and_summary() {
    let row_with_rate = |exchange_rate: i64| {
        ReceiptItem::MutualFund(
            serde_json::from_value(serde_json::json!({
                "id": "id3",
                "trade_date": "2024-06-15",
                "settlement_date": "2024-06-15",
                "fund_name": "ABC Fund",
                "dividends": "0",
                "account": "特定",
                "shares": 10000,
                "exchange_rate": exchange_rate,
                "cancellation_unit_price_yen": 15000,
                "cancellation_amount_yen": 1_500_000,
                "average_acquisition_price_yen": 14000,
                "realized_profit_and_loss": 100_000,
                "taxes": 20000,
                "realized_profit_and_loss_after_tax": 80000,
                "created_at": "2024-06-15T00:00:00Z"
            }))
            .expect("mutualfund"),
        )
    };
    let first = row_with_rate(100);
    let second = row_with_rate(150);
    assert_eq!(first.cells(), second.cells());
    assert_eq!(first.summary_amounts(), second.summary_amounts());
    assert_eq!(first.raw_key(), second.raw_key());
    assert_eq!(first.search_amount(0), second.search_amount(0));
}

#[test]
fn raw_key_follows_displayed_amounts() {
    let first_dividend = dividend_row_with_amounts(5000.0, 1000.0, 4000.0);
    let second_dividend = dividend_row_with_amounts(6000.0, 1000.0, 5000.0);
    assert_ne!(first_dividend.raw_key(), second_dividend.raw_key());
    assert_ne!(
        first_dividend.summary_amounts(),
        second_dividend.summary_amounts()
    );
    let first_domestic = saved_domestic_row();
    let mut second_domestic = saved_domestic_row();
    if let ReceiptItem::DomesticStock(row) = &mut second_domestic {
        row.realized_profit_and_loss += Decimal::from(1);
        row.realized_profit_and_loss_after_tax += Decimal::from(1);
    }
    assert_ne!(first_domestic.raw_key(), second_domestic.raw_key());
    assert_ne!(
        first_domestic.summary_amounts(),
        second_domestic.summary_amounts()
    );
    let first_fund = saved_mutualfund_row();
    let mut second_fund = saved_mutualfund_row();
    if let ReceiptItem::MutualFund(row) = &mut second_fund {
        row.realized_profit_and_loss += Decimal::from(1);
        row.realized_profit_and_loss_after_tax += Decimal::from(1);
    }
    assert_ne!(first_fund.raw_key(), second_fund.raw_key());
    assert_ne!(first_fund.summary_amounts(), second_fund.summary_amounts());
}

#[test]
fn domestic_table_groups_keep_totals_and_sorted_order() {
    use crate::features::receipts::filter::ReceiptSortOrder;
    let row = |id: &str, date: &str, pnl: i64, taxes: i64, net: i64| {
        ReceiptItem::DomesticStock(
            serde_json::from_value(serde_json::json!({
                "id": id,
                "trade_date": date,
                "settlement_date": date,
                "security_code": "9904",
                "security_name": "架空",
                "account": "NISA",
                "shares": 100,
                "asked_price": 3000.00,
                "proceeds": 300_000.00,
                "purchase_price": 2500.00,
                "realized_profit_and_loss": pnl,
                "taxes": taxes,
                "realized_profit_and_loss_after_tax": net,
                "created_at": "2024-06-15T00:00:00Z"
            }))
            .expect("domestic stock"),
        )
    };
    let rows = vec![
        row("a", "2024-06-20", 50000, 10000, 40000),
        row("b", "2024-06-10", 30000, 6000, 24000),
        row("c", "2024-05-01", 10000, 2000, 8000),
    ];
    let newest =
        ReceiptsTab::DomesticStock.table_groups(&rows, &rows, "", ReceiptSortOrder::Newest);
    assert_eq!(
        newest
            .iter()
            .map(|group| group.key.clone())
            .collect::<Vec<_>>(),
        ["2024-06", "2024-05"]
    );
    assert_eq!(newest[0].rows.len(), 2);
    assert_eq!(newest[0].row_amounts.len(), 2);
    let oldest =
        ReceiptsTab::DomesticStock.table_groups(&rows, &rows, "", ReceiptSortOrder::Oldest);
    assert_eq!(
        oldest
            .iter()
            .map(|group| group.key.clone())
            .collect::<Vec<_>>(),
        ["2024-05", "2024-06"]
    );
    for groups in [&newest, &oldest] {
        for group in groups {
            let mut sum = (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO);
            for amount in &group.row_amounts {
                sum = (sum.0 + amount.0, sum.1 + amount.1, sum.2 + amount.2);
            }
            assert_eq!(group.summary_values, [sum.0, sum.1, sum.2]);
            assert_eq!(group.rows.len(), group.row_amounts.len());
        }
        let mut total = (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO);
        for group in groups {
            total = (
                total.0 + group.summary_values[0],
                total.1 + group.summary_values[1],
                total.2 + group.summary_values[2],
            );
        }
        assert_eq!(
            total,
            (
                Decimal::from(90000),
                Decimal::from(18000),
                Decimal::from(72000)
            )
        );
    }
}
