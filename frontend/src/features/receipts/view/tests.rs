use super::amounts::{
    amount_display, amount_kind_for_label, amount_tone_for_label, is_negative_text,
    is_positive_text, is_profit_label, labeled_value_tone, round_for_summary_display,
    signed_text_for_profit, tax_signed_text,
};
use super::cards::*;
use super::main_content::{self, is_filtered_empty, show_dividend_section};
use super::summary::*;
use super::tabs::*;
use crate::api::dto::{DividendSummary, DomesticStockSummary, MutualfundSummary};
use crate::features::receipts::filter;
use crate::features::receipts::filter::ReceiptSearch;

use crate::features::receipts::kind;
use crate::features::receipts::kind::ColumnTier;
use crate::features::receipts::{
    ReceiptCell, ReceiptItem, ReceiptRow, ReceiptSummary, ReceiptsTab,
};
use crate::testing::receipts;
use crate::ui::amount::AmountKind;
use crate::ui::card::StatTone;
use crate::ui::labels;
use crate::ui::summary::SummaryTone;
use leptos::prelude::*;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

// 絞り込み結果の共有先(配当情報の切り替え・集計・期間・件数・表)は同じ入力から同じ値を出す
#[test]
fn dividend_section_switch_needs_dividend_tab_and_exact_code() {
    let rows = receipts::dividends();
    let filtered = filter::filter_receipts(ReceiptsTab::Dividend, &rows, "9904");
    assert!(show_dividend_section(
        ReceiptsTab::Dividend,
        &filtered,
        "9904"
    ));

    assert!(!show_dividend_section(ReceiptsTab::Dividend, &rows, ""));
    assert!(!show_dividend_section(ReceiptsTab::Dividend, &rows, "架空"));

    let domestic_rows =
        filter::filter_receipts(ReceiptsTab::DomesticStock, &receipts::domestic(), "9904");
    assert_ne!(domestic_rows, [] as [ReceiptItem; 0]);
    assert!(!show_dividend_section(
        ReceiptsTab::DomesticStock,
        &domestic_rows,
        "9904"
    ));

    let fund_rows = filter::filter_receipts(ReceiptsTab::MutualFund, &receipts::funds(), "Alpha");
    assert_ne!(fund_rows, [] as [ReceiptItem; 0]);
    assert!(!show_dividend_section(
        ReceiptsTab::MutualFund,
        &fund_rows,
        "Alpha"
    ));
}

#[test]
fn dividend_section_excludes_mixed_codes_even_when_an_amount_matches() {
    let mut rows = receipts::dividends();
    let ReceiptItem::Dividend(other) = &mut rows[0] else {
        unreachable!()
    };
    other.account = "NISA".parse().unwrap();
    other.net_amount_received = dec!(9904);
    let tab = ReceiptsTab::Dividend;
    let filtered = filter::filter_receipts(tab, &rows, "9904");
    assert_eq!(filtered.len(), 2);
    assert!(!main_content::show_dividend_section(tab, &filtered, "9904"));
}

#[test]
fn dividend_section_accepts_one_security_across_accounts_by_name() {
    let mut rows = receipts::dividends();
    let ReceiptItem::Dividend(other) = &mut rows[0] else {
        unreachable!()
    };
    other.security_code = "9904".into();
    other.security_name = "架空自動車".into();
    let tab = ReceiptsTab::Dividend;
    let filtered = filter::filter_receipts(tab, &rows, "架空自動車");
    assert_eq!(filtered.len(), 2);
    assert!(main_content::show_dividend_section(
        tab,
        &filtered,
        "架空自動車"
    ));
}

#[test]
fn dividend_totals_match_filtered_rows_when_section_shows() {
    let filtered = filter::filter_receipts(ReceiptsTab::Dividend, &receipts::dividends(), "9904");
    assert!(show_dividend_section(
        ReceiptsTab::Dividend,
        &filtered,
        "9904"
    ));
    let totals = kind::dividend_totals(&filtered);
    assert_eq!(
        (
            totals.total_dividends_before_tax,
            totals.total_taxes,
            totals.total_net_amount_received
        ),
        (dec!(500), dec!(100), dec!(400))
    );
}

#[test]
fn filtered_empty_needs_rows_but_no_match() {
    assert!(is_filtered_empty(33, 0));
    assert!(!is_filtered_empty(0, 0));
    assert!(!is_filtered_empty(33, 1));
    assert!(!is_filtered_empty(33, 33));
}

#[test]
fn receipt_sheet_draft_apply_matches_direct_filter() {
    let owner = Owner::new();
    owner.with(|| {
        let search = RwSignal::new(ReceiptSearch::new(true));
        let mut draft = ReceiptSearch::new(true);
        draft.set_securities_query("9904".to_string());
        super::action_bar::dialog::apply_receipt_sheet_draft(search, &draft);
        let rows = receipts::dividends();
        let query = search.with(|s| s.query.clone());
        let applied = filter::filter_receipts(ReceiptsTab::Dividend, &rows, &query);
        let direct = filter::filter_receipts(ReceiptsTab::Dividend, &rows, &draft.query);
        assert_eq!(applied.len(), direct.len());
        assert_ne!(applied, [] as [ReceiptItem; 0]);
    });
}

#[test]
fn receipt_dialog_clear_resets_search() {
    let owner = Owner::new();
    owner.with(|| {
        let draft = RwSignal::new({
            let mut search = ReceiptSearch::new(true);
            search.set_securities_query("9904".to_string());
            search.select_quick(
                crate::features::receipts::filter::SearchKey::Accounts,
                "SBI証券".to_string(),
            );
            search
        });
        super::action_bar::dialog::clear_receipt_dialog_draft(draft, true);
        assert!(draft.with(|s| s.query.is_empty()));
    });
}

#[test]
fn receipt_sort_order_round_trips() {
    use crate::features::receipts::filter::ReceiptSortOrder;
    assert_eq!(
        ReceiptSortOrder::from_value(ReceiptSortOrder::Newest.value()),
        Some(ReceiptSortOrder::Newest)
    );
    assert_eq!(
        ReceiptSortOrder::from_value(ReceiptSortOrder::Oldest.value()),
        Some(ReceiptSortOrder::Oldest)
    );
    assert_eq!(ReceiptSortOrder::from_value("other"), None);
}

#[test]
fn receipt_sheet_date_label_matches_tab() {
    assert_eq!(
        super::action_bar::dialog::receipt_date_label(ReceiptsTab::Dividend),
        labels::PAYMENT_DATE
    );
    assert_eq!(
        super::action_bar::dialog::receipt_date_label(ReceiptsTab::DomesticStock),
        labels::TRADE_DATE
    );
    assert_eq!(
        super::action_bar::dialog::receipt_date_label(ReceiptsTab::MutualFund),
        labels::TRADE_DATE
    );
}

#[test]
fn period_note_short_spans_filtered_rows() {
    let filtered = filter::filter_receipts(ReceiptsTab::Dividend, &receipts::dividends(), "9910");
    assert_eq!(filtered.len(), 2);
    assert_eq!(
        period_note_short(&filtered),
        Some("2024/06 〜 2026/06".to_string())
    );
    let single =
        filter::filter_receipts(ReceiptsTab::Dividend, &receipts::dividends(), "9904 2026");
    assert_eq!(single.len(), 1);
    assert_eq!(
        period_note_short(&single),
        Some("2026/06 〜 2026/06".to_string())
    );
}

#[test]
fn header_skips_row_addition_when_api_totals_are_available() {
    let mut rows = receipts::dividends();
    if let ReceiptItem::Dividend(row) = &mut rows[0] {
        row.dividends_before_tax = Decimal::MAX;
    }
    let summary = ReceiptSummary::Dividend(DividendSummary {
        total_dividends_before_tax: dec!(100),
        total_taxes: dec!(20),
        total_net_amount_received: dec!(80),
    });
    assert_eq!(
        super::summary::header_summary(ReceiptsTab::Dividend, &rows, Some(&summary), false)[0].1,
        dec!(100)
    );
}

#[test]
fn headers_use_api_when_empty_and_filtered_client_for_search_and_whitespace() {
    let cases = [
        (
            ReceiptsTab::Dividend,
            receipts::dividends(),
            ReceiptSummary::Dividend(DividendSummary {
                total_dividends_before_tax: dec!(9999),
                total_taxes: dec!(9999),
                total_net_amount_received: dec!(9999),
            }),
            "9910 2024",
            [dec!(500), dec!(100), dec!(400)],
        ),
        (
            ReceiptsTab::DomesticStock,
            receipts::domestic(),
            ReceiptSummary::DomesticStock(DomesticStockSummary {
                total_realized_profit_and_loss: dec!(9999),
                total_taxes: dec!(9999),
                total_realized_profit_and_loss_after_tax: dec!(9999),
            }),
            "9904",
            [dec!(1000), dec!(888), dec!(112)],
        ),
        (
            ReceiptsTab::MutualFund,
            receipts::funds(),
            ReceiptSummary::MutualFund(MutualfundSummary {
                total_realized_profit_and_loss: dec!(9999),
                total_taxes: dec!(9999),
                total_realized_profit_and_loss_after_tax: dec!(9999),
            }),
            "NISA",
            [dec!(900), dec!(0), dec!(900)],
        ),
    ];
    for (tab, rows, summary, query, expected) in cases {
        let summary = Some(&summary);
        assert_eq!(
            super::summary::header_summary(tab, &rows, summary, false)
                .iter()
                .map(|v| v.1)
                .collect::<Vec<_>>(),
            [dec!(9999); 3]
        );
        let filtered = filter::filter_receipts(tab, &rows, query);
        assert_eq!(
            super::summary::header_summary(tab, &filtered, summary, true)
                .iter()
                .map(|v| v.1)
                .collect::<Vec<_>>(),
            expected
        );
        let filtered = filter::filter_receipts(tab, &rows, "　");
        assert_ne!(
            super::summary::header_summary(tab, &filtered, summary, true)[0].1,
            dec!(9999)
        );
        let filtered = filter::filter_receipts(tab, &rows, "該当なし");
        assert_eq!(
            super::summary::header_summary(tab, &filtered, summary, true)
                .iter()
                .map(|v| v.1)
                .collect::<Vec<_>>(),
            [Decimal::ZERO; 3]
        );
        assert_eq!(
            super::summary::header_summary(tab, &filtered, summary, false)[0].1,
            dec!(9999)
        );
    }
}

// 帯に出す小さな期間は絞り込み後の明細の最初と最後の年月を出す。行が無いときは出さない
#[test]
fn period_note_short_spans_first_to_last_year_month() {
    assert_eq!(period_note_short(&[]), None);
    assert_eq!(
        period_note_short(&receipts::dividends()),
        Some("2024/06 〜 2026/06".to_string())
    );
    assert_eq!(
        period_note_short(&receipts::domestic()),
        Some("2024/03 〜 2024/03".to_string())
    );
}

#[test]
fn header_tones_mark_negative_profit_only() {
    let tones = |profit: Decimal, taxes: Decimal, after_tax: Decimal| {
        let summary = ReceiptSummary::DomesticStock(DomesticStockSummary {
            total_realized_profit_and_loss: profit,
            total_taxes: taxes,
            total_realized_profit_and_loss_after_tax: after_tax,
        });
        super::summary::header_summary(ReceiptsTab::DomesticStock, &[], Some(&summary), false)
            .iter()
            .map(|v| v.2)
            .collect::<Vec<_>>()
    };
    // 損益を持つ項目(前・税引)が負のときだけ Loss、0・正は Neutral
    assert_eq!(
        tones(dec!(-100), dec!(0), dec!(100)),
        [StatTone::Loss, StatTone::Neutral, StatTone::Neutral]
    );
    assert_eq!(
        tones(dec!(0), dec!(0), dec!(-50)),
        [StatTone::Neutral, StatTone::Neutral, StatTone::Loss]
    );
}
#[test]
fn dividend_search_uses_own_name_when_code_is_empty() {
    let mut rows = receipts::dividends();
    for row in &mut rows {
        if let ReceiptItem::Dividend(dividend) = row {
            dividend.security_code.clear();
        }
    }
    let query = rows[0].name();
    let filtered = filter::filter_receipts(ReceiptsTab::Dividend, &rows, query);
    let groups = ReceiptsTab::Dividend.table_groups(
        &filtered,
        &rows,
        query,
        filter::ReceiptSortOrder::Newest,
    );
    assert_eq!(groups.len(), 1);
    assert_eq!(
        groups[0].label,
        shared::normalize::normalize_display_name(query)
    );
}

#[test]
fn dividend_search_groups_by_latest_name_from_unfiltered_rows() {
    let rows = receipts::dividends();
    let filtered = filter::filter_receipts(ReceiptsTab::Dividend, &rows, "9910 2024");
    let groups = ReceiptsTab::Dividend.table_groups(
        &filtered,
        &rows,
        "9910 2024",
        crate::features::receipts::filter::ReceiptSortOrder::Newest,
    );
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].label, "TELE");
    assert_eq!(groups[0].summary, ["¥500", "¥100", "¥400"]);
    let filtered = filter::filter_receipts(ReceiptsTab::Dividend, &rows, "9910");
    let groups = ReceiptsTab::Dividend.table_groups(
        &filtered,
        &rows,
        "9910",
        crate::features::receipts::filter::ReceiptSortOrder::Newest,
    );
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].rows.len(), 2);
    assert_eq!(groups[0].summary, ["¥1,000", "¥200", "¥800"]);
}

#[test]
fn monthly_subtotal_uses_the_same_fractional_yen_format_as_its_row() {
    let mut rows = receipts::dividends();
    rows.truncate(1);
    let ReceiptItem::Dividend(row) = &mut rows[0] else {
        unreachable!()
    };
    row.dividends_before_tax = dec!(500.2);
    row.net_amount_received = dec!(400.2);
    let groups =
        ReceiptsTab::Dividend.table_groups(&rows, &rows, "", filter::ReceiptSortOrder::Newest);
    let group = &groups[0];
    assert_eq!(group.rows[0].last().unwrap().text(), group.summary[2]);
}

// 表示単位は合計欄(グループ小計)だけに使い、明細の行は1円単位のまま出す
#[test]
fn receipt_rows_stay_in_yen_while_group_summary_follows_the_unit() {
    use crate::settings;
    use crate::settings::AmountUnit;
    use leptos::prelude::Set;
    let unit = settings::amount_unit_signal();
    unit.set(AmountUnit::Man);
    let texts = |rows: &[ReceiptRow]| {
        rows[0]
            .cells()
            .into_iter()
            .filter_map(|cell| match cell {
                ReceiptCell::Text(text) => Some(text),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let dividend_texts = texts(&receipts::dividends());
    assert!(dividend_texts.iter().any(|text| text == "¥500"));
    assert!(dividend_texts.iter().any(|text| text == "¥400"));
    assert!(!dividend_texts.iter().any(|text| text.contains("万円")));
    let domestic_texts = texts(&receipts::domestic());
    assert!(domestic_texts.iter().any(|text| text == "¥200,000"));
    assert!(!domestic_texts.iter().any(|text| text.contains("万円")));
    let fund_texts = texts(&receipts::funds());
    assert!(!fund_texts.iter().any(|text| text.contains("万円")));
    // 合計欄は単位に従う
    let rows = receipts::dividends();
    let groups = ReceiptsTab::Dividend.table_groups(
        &rows,
        &rows,
        "",
        crate::features::receipts::filter::ReceiptSortOrder::Newest,
    );
    assert!(
        groups
            .iter()
            .any(|group| group.summary.iter().any(|text| text.ends_with("万円")))
    );
    unit.set(AmountUnit::Yen);
}
#[test]
fn dividend_product_and_account_group_keys_follow_priority() {
    let rows = receipts::dividends();
    for (query, expected) in [
        ("国内株式 特定", "国内株式"),
        ("特定", "特定"),
        ("2024", "2024年6月"),
    ] {
        let filtered = filter::filter_receipts(ReceiptsTab::Dividend, &rows, query);
        let groups = ReceiptsTab::Dividend.table_groups(
            &filtered,
            &rows,
            query,
            crate::features::receipts::filter::ReceiptSortOrder::Newest,
        );
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].label, expected);
    }
}
#[test]
fn mutual_fund_name_groups_and_domestic_monthly_groups() {
    let rows = receipts::funds();
    assert_eq!(
        ReceiptsTab::MutualFund.table_groups(
            &rows,
            &rows,
            "\"Alpha Fund A\"",
            crate::features::receipts::filter::ReceiptSortOrder::Newest,
        )[0]
        .label,
        "Alpha Fund A"
    );
    let rows = receipts::domestic();
    let groups = ReceiptsTab::DomesticStock.table_groups(
        &rows,
        &rows,
        "9904",
        crate::features::receipts::filter::ReceiptSortOrder::Newest,
    );
    assert_eq!(groups[0].label, "2024年3月");
    assert_eq!(groups[0].summary_values, [dec!(1000), dec!(888), dec!(112)]);
    assert_eq!(groups[0].row_amounts[0], (dec!(1000), dec!(888), dec!(112)));
}

#[test]
fn yearly_tax_matches_month_groups_and_filtered_band() {
    let tab = ReceiptsTab::DomesticStock;
    let ReceiptItem::DomesticStock(mut january) = receipts::domestic().remove(0) else {
        unreachable!()
    };
    january.trade_date = "2026-01-05".into();
    january.settlement_date = "2026-01-07".into();
    january.realized_profit_and_loss = dec!(100000);
    january.taxes = dec!(20315);
    january.realized_profit_and_loss_after_tax = dec!(79685);
    let mut june = january.clone();
    june.id = "june".to_string().into();
    june.trade_date = "2026-06-01".into();
    june.settlement_date = "2026-06-03".into();
    june.realized_profit_and_loss = dec!(-90000);
    june.taxes = dec!(-18284);
    june.realized_profit_and_loss_after_tax = dec!(-71716);
    let rows = [
        ReceiptItem::DomesticStock(january),
        ReceiptItem::DomesticStock(june),
    ];
    let groups = tab.table_groups(&rows, &rows, "", filter::ReceiptSortOrder::Newest);
    let band = |rows: &[ReceiptRow]| {
        super::summary::header_summary(tab, rows, None, true)
            .into_iter()
            .map(|item| item.1)
            .collect::<Vec<_>>()
    };
    assert_eq!(band(&rows), [dec!(10000), dec!(2031), dec!(7969)]);
    assert_eq!(groups.len(), 2);
    for (group, month) in groups.iter().zip(["2026-06", "2026-01"]) {
        let filtered = filter::filter_receipts(tab, &rows, month);
        assert_eq!(group.summary_values, band(&filtered));
        assert_eq!(group.summary_values, tab.client_summary_triple(&filtered));
    }
    assert_eq!(
        groups[0].summary_values,
        [dec!(-90000), dec!(-18284), dec!(-71716)]
    );
    assert_eq!(
        groups[1].summary_values,
        [dec!(100000), dec!(20315), dec!(79685)]
    );
}

#[test]
fn domestic_monthly_summary_groups_by_month() {
    let mut rows = receipts::domestic();
    let mut second = match &rows[0] {
        ReceiptItem::DomesticStock(row) => row.clone(),
        _ => unreachable!(),
    };
    second.id = "second".to_string().into();
    rows.push(ReceiptItem::DomesticStock(second.clone()));
    second.id = "next-day".to_string().into();
    second.trade_date = "2024-03-02".into();
    rows.push(ReceiptItem::DomesticStock(second));
    let groups = ReceiptsTab::DomesticStock.table_groups(
        &rows,
        &rows,
        "",
        crate::features::receipts::filter::ReceiptSortOrder::Newest,
    );
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].label, "2024年3月");
    assert_eq!(groups[0].rows.len(), 3);
    assert_eq!(
        groups[0].summary_values,
        [dec!(3000), dec!(2664), dec!(336)]
    );
}
#[test]
fn hyphenated_instrument_names_are_not_formatted_as_dates() {
    assert_eq!(
        kind::group_label("架空インデックス-Slim"),
        "架空インデックス-Slim"
    );
    assert_eq!(kind::group_label("Alpha-Fund-A"), "Alpha-Fund-A");
}
#[test]
fn next_tab_index_cycles_through_tabs() {
    assert_eq!(next_tab_index(0, "ArrowRight"), Some(1));
    assert_eq!(next_tab_index(2, "ArrowRight"), Some(0));
    assert_eq!(next_tab_index(0, "ArrowLeft"), Some(2));
    assert_eq!(next_tab_index(1, "ArrowLeft"), Some(0));
    assert_eq!(next_tab_index(1, "Home"), Some(0));
    assert_eq!(next_tab_index(0, "End"), Some(2));
    assert_eq!(next_tab_index(1, "Enter"), None);
    assert_eq!(next_tab_index(1, "Escape"), None);
}

#[test]
fn negative_text_detection_matches_formatted_values() {
    assert!(is_negative_text("-¥1,234"));
    assert!(is_negative_text("¥ -1,234"));
    assert!(is_negative_text("-500"));
    assert!(is_negative_text("-1.5"));
    assert!(!is_negative_text("¥1,234"));
    assert!(!is_negative_text("¥ 1,234"));
    assert!(!is_negative_text("-¥0"));
    assert!(!is_negative_text("¥ -0"));
    assert!(!is_negative_text("+3"));
    assert!(!is_negative_text(""));
    assert!(!is_negative_text("ＴＥＬＥ"));
    assert!(!is_negative_text("-"));
    assert!(!is_negative_text("12."));
    assert!(!is_negative_text("1.2.3"));
    // f64 としてパースできても桁チェックを通らない表記は負数扱いしない
    assert!(!is_negative_text("-1e5"));
    assert!(!is_negative_text("-inf"));
}

#[test]
fn card_fields_point_at_expected_columns() {
    let cases = [
        (
            ReceiptsTab::Dividend,
            ("銘柄名", "入金日", "口座", Some("銘柄コード")),
        ),
        (
            ReceiptsTab::DomesticStock,
            ("銘柄名", "約定日", "口座", Some("銘柄コード")),
        ),
        (
            ReceiptsTab::MutualFund,
            ("ファンド名", "約定日", "口座", None),
        ),
    ];
    for (tab, expected) in cases {
        let fields = tab.card_fields();
        let columns = tab.columns();
        assert_eq!(
            (
                columns[fields.name].header,
                columns[fields.date].header,
                columns[fields.account].header,
                fields.code.map(|index| columns[index].header)
            ),
            expected
        );
    }
    for (cells, index) in [
        (receipts::dividends()[0].cells(), 1),
        (receipts::domestic()[0].cells(), 1),
    ] {
        assert!(matches!(cells[index], ReceiptCell::SecurityCode(_)));
        // 銘柄コードのすぐ右が銘柄名
        assert!(matches!(
            cells[index + 1],
            ReceiptCell::InstrumentName { .. }
        ));
    }
    assert!(
        !receipts::funds()[0]
            .cells()
            .iter()
            .any(|cell| matches!(cell, ReceiptCell::SecurityCode(_)))
    );
}

#[test]
fn wide_tier_has_a_distinct_non_empty_class() {
    assert_eq!(ColumnTier::Core.class().trim(), "");

    assert_ne!(ColumnTier::Wide.class().trim(), "");
}

// span_masks が `tier <= max` で集計見出しの結合幅を数えるため、宣言順の大小関係に依存する
#[test]
fn column_tier_declares_core_as_narrowest_then_widening() {
    assert!(ColumnTier::Core < ColumnTier::Wide);
}

#[test]
fn card_row_data_maps_card_fields() {
    let rows = receipts::dividends();
    let cells = rows[0].cells();
    let order = filter::column_order(ReceiptsTab::Dividend, &rows, "");
    let card = card_row_data(
        ReceiptsTab::Dividend,
        &cells,
        &order,
        ReceiptsTab::Dividend.card_fields(),
        rows[0].summary_amounts(),
    );
    assert_eq!(card.name, "架空電信電話");
    assert_eq!(card.code.as_deref(), Some("9910"));
    assert_eq!(card.date, "2024/06/21");
    assert_eq!(card.account, "特定");
    // 見出し(銘柄コード・銘柄名・入金日・口座)を除き、商品を含む残り6列を表の列順で入れる
    assert_eq!(card.details.len(), 6);
    assert_eq!(card.details[0].label, "商品");
    assert!(card.details.iter().all(|detail| {
        !["銘柄コード", "銘柄名", "入金日", "口座"].contains(&detail.label.as_str())
    }));
    // 税額は符号を反転するため、保存済みの符号付き表示からは再計算しない。既知の値で確かめる
    let (gross_text, gross_tone) = detail_value(&card, "配当金");
    assert_eq!(gross_text, "+¥500");
    assert_eq!(gross_tone, SummaryTone::Gain);
    let (tax_text, tax_tone) = detail_value(&card, "税額");
    assert_eq!(tax_text, "-¥100");
    assert_eq!(tax_tone, SummaryTone::Loss);
}

fn detail_value(card: &CardRowData, label: &str) -> (String, SummaryTone) {
    compact_value(&card.details, label)
}

fn card_for(tab: ReceiptsTab, row: ReceiptRow) -> CardRowData {
    let rows = vec![row];
    let cells = rows[0].cells();
    let order = filter::column_order(tab, &rows, "");
    let amounts = rows[0].summary_amounts();
    card_row_data(tab, &cells, &order, tab.card_fields(), amounts)
}

#[test]
fn tax_outflow_uses_inverted_sign() {
    let ReceiptItem::DomesticStock(mut stock) = receipts::domestic().remove(0) else {
        unreachable!()
    };
    stock.realized_profit_and_loss = rust_decimal::Decimal::from(-1000);
    stock.taxes = rust_decimal::Decimal::from(-203);
    stock.realized_profit_and_loss_after_tax = rust_decimal::Decimal::from(-797);
    let card = card_for(
        ReceiptsTab::DomesticStock,
        ReceiptItem::DomesticStock(stock.clone()),
    );
    assert_eq!(detail_value(&card, "実現損益").1, SummaryTone::Loss);
    let (refund_text, refund_tone) = detail_value(&card, "税額");
    assert_eq!(refund_text, format!("+¥203 {}", labels::TAX_REFUND));
    assert_eq!(refund_tone, SummaryTone::Neutral);

    stock.taxes = rust_decimal::Decimal::from(203);
    let card = card_for(
        ReceiptsTab::DomesticStock,
        ReceiptItem::DomesticStock(stock),
    );
    assert_eq!(detail_value(&card, "税額").1, SummaryTone::Loss);
    assert_eq!(detail_value(&card, "税額").0, "-¥203");

    let ReceiptItem::Dividend(mut dividend) = receipts::dividends().remove(0) else {
        unreachable!()
    };
    dividend.taxes = rust_decimal::Decimal::from(-100);
    dividend.net_amount_received = rust_decimal::Decimal::from(-50);
    let card = card_for(ReceiptsTab::Dividend, ReceiptItem::Dividend(dividend));
    assert_eq!(detail_value(&card, "税額").1, SummaryTone::Neutral);
    assert_eq!(detail_value(&card, "税引後").1, SummaryTone::Loss);
}

#[test]
fn dividend_receipt_counts_as_inflow() {
    assert!(is_profit_label(ReceiptsTab::Dividend, "税引後"));
    assert!(is_profit_label(ReceiptsTab::Dividend, "配当金"));
    assert!(is_profit_label(ReceiptsTab::Dividend, "税引前"));
    assert!(!is_profit_label(ReceiptsTab::Dividend, "税額"));
    assert!(is_profit_label(ReceiptsTab::DomesticStock, "税引後"));
    assert!(is_profit_label(ReceiptsTab::DomesticStock, "税引前"));
    assert!(is_profit_label(ReceiptsTab::MutualFund, "税引後"));
    assert!(!is_profit_label(ReceiptsTab::DomesticStock, "税額"));
    assert_eq!(
        amount_kind_for_label(ReceiptsTab::Dividend, "税額", "¥100"),
        AmountKind::Delta
    );
    assert_eq!(
        amount_kind_for_label(ReceiptsTab::Dividend, "税額", "¥0"),
        AmountKind::Plain
    );
}

#[test]
fn labeled_value_tone_colors_profit_and_paid_tax_only() {
    for (tab, label, text, tone) in [
        (
            ReceiptsTab::DomesticStock,
            "税引後",
            "-¥1,234",
            SummaryTone::Loss,
        ),
        (
            ReceiptsTab::DomesticStock,
            "税引後",
            "¥1,234",
            SummaryTone::Gain,
        ),
        (
            ReceiptsTab::DomesticStock,
            "税引後",
            "¥0",
            SummaryTone::Neutral,
        ),
        (
            ReceiptsTab::DomesticStock,
            "税引後",
            "—",
            SummaryTone::Neutral,
        ),
        (
            ReceiptsTab::DomesticStock,
            "税額",
            "-¥1,234",
            SummaryTone::Neutral,
        ),
        (
            ReceiptsTab::DomesticStock,
            "税額",
            "¥1,234",
            SummaryTone::Loss,
        ),
        (
            ReceiptsTab::DomesticStock,
            "税額",
            "¥0",
            SummaryTone::Neutral,
        ),
        (
            ReceiptsTab::DomesticStock,
            "数量",
            "-¥1,234",
            SummaryTone::Neutral,
        ),
        (
            ReceiptsTab::Dividend,
            "税引後",
            "-¥1,234",
            SummaryTone::Loss,
        ),
    ] {
        assert_eq!(
            labeled_value_tone(tab, label, text),
            tone,
            "{tab:?} {label} {text}"
        );
    }
}

#[test]
fn amount_tone_for_label_colors_profit_and_paid_tax_only() {
    for (tab, label, amount, tone) in [
        (
            ReceiptsTab::DomesticStock,
            "税引後",
            dec!(-1),
            SummaryTone::Loss,
        ),
        (
            ReceiptsTab::DomesticStock,
            "税引後",
            dec!(1),
            SummaryTone::Gain,
        ),
        (
            ReceiptsTab::DomesticStock,
            "税引後",
            dec!(0),
            SummaryTone::Neutral,
        ),
        (
            ReceiptsTab::DomesticStock,
            "税額",
            dec!(-1),
            SummaryTone::Neutral,
        ),
        (
            ReceiptsTab::DomesticStock,
            "税額",
            dec!(1),
            SummaryTone::Loss,
        ),
        (
            ReceiptsTab::DomesticStock,
            "税額",
            dec!(0),
            SummaryTone::Neutral,
        ),
        (
            ReceiptsTab::DomesticStock,
            "数量",
            dec!(-1),
            SummaryTone::Neutral,
        ),
    ] {
        assert_eq!(
            amount_tone_for_label(tab, label, amount),
            tone,
            "{tab:?} {label} {amount}"
        );
    }
}

#[test]
fn tax_signed_text_inverts_outflow() {
    assert_eq!(tax_signed_text("¥1,234"), "-¥1,234");
    assert_eq!(
        tax_signed_text("-¥1,234"),
        format!("+¥1,234 {}", labels::TAX_REFUND)
    );
    assert_eq!(tax_signed_text("¥0"), "¥0");
    assert_eq!(tax_signed_text("—"), "—");
    assert_eq!(
        signed_text_for_profit(ReceiptsTab::Dividend, "税額", "¥100"),
        "-¥100"
    );
    assert_eq!(
        signed_text_for_profit(ReceiptsTab::Dividend, "配当金", "¥500"),
        "+¥500"
    );
    assert_eq!(
        signed_text_for_profit(ReceiptsTab::Dividend, "税引前", "¥500"),
        "+¥500"
    );
}

#[test]
fn card_header_carries_code_and_name() {
    let rows = receipts::dividends();
    let cells = rows[0].cells();
    let order = filter::column_order(ReceiptsTab::Dividend, &rows, "");
    let card = card_row_data(
        ReceiptsTab::Dividend,
        &cells,
        &order,
        ReceiptsTab::Dividend.card_fields(),
        rows[0].summary_amounts(),
    );
    // 銘柄コードは見出しのバッジに出すため明細には入れない
    assert_eq!(card.code.as_deref(), Some("9910"));
    assert!(
        card.details
            .iter()
            .all(|detail| detail.label != "銘柄コード")
    );
    assert_eq!(card.name, "架空電信電話");
    assert!(
        card.details
            .iter()
            .all(|detail| detail.label != labels::SECURITY_NAME)
    );

    let rows = receipts::funds();
    let cells = rows[0].cells();
    let order = filter::column_order(ReceiptsTab::MutualFund, &rows, "");
    let card = card_row_data(
        ReceiptsTab::MutualFund,
        &cells,
        &order,
        ReceiptsTab::MutualFund.card_fields(),
        rows[0].summary_amounts(),
    );
    assert_eq!(card.code, None);
    assert_eq!(
        card.name,
        cells[ReceiptsTab::MutualFund.card_fields().name].text()
    );

    // コード列を持つタブで空コードは欠損値としてバッジに残す
    let row: crate::api::dto::Dividend = serde_json::from_value(serde_json::json!({
        "id": "no-code", "settlement_date": "2024-06-21", "product": "投資信託",
        "account": "特定", "security_code": "", "security_name": "コードなし銘柄",
        "unit_price": 5, "shares": 100, "dividends_before_tax": 500, "taxes": 100,
        "net_amount_received": 400, "created_at": ""
    }))
    .unwrap();
    let rows = vec![ReceiptItem::Dividend(row)];
    let cells = rows[0].cells();
    let order = filter::column_order(ReceiptsTab::Dividend, &rows, "");
    let card = card_row_data(
        ReceiptsTab::Dividend,
        &cells,
        &order,
        ReceiptsTab::Dividend.card_fields(),
        rows[0].summary_amounts(),
    );
    assert_eq!(card.code.as_deref(), Some(""));
}

#[test]
fn table_rows_ignore_record_ids_but_keep_both_receipts() {
    let mut rows = receipts::dividends();
    rows[0] = rows[1].clone();
    let ReceiptItem::Dividend(other) = &mut rows[0] else {
        unreachable!()
    };
    other.id = "another".to_string().into();
    let groups =
        ReceiptsTab::Dividend.table_groups(&rows, &rows, "", filter::ReceiptSortOrder::Newest);
    assert_eq!(groups[0].rows.len(), rows.len());
    assert_eq!(groups[0].rows[0], groups[0].rows[1]);
}

#[test]
fn table_groups_keep_cells_in_date_order() {
    let rows = receipts::dividends();
    let groups = ReceiptsTab::Dividend.table_groups(
        &rows,
        &rows,
        "",
        crate::features::receipts::filter::ReceiptSortOrder::Newest,
    );
    assert_eq!(groups[0].rows, [rows[1].cells(), rows[2].cells()]);
    assert_eq!(groups[1].rows, [rows[0].cells()]);
}

#[test]
fn group_label_formats_iso_keys_only() {
    assert!(kind::grouping::is_date_group_key("2026-06"));
    assert!(kind::grouping::is_date_group_key("2024-03-05"));
    assert!(!kind::grouping::is_date_group_key("架空電信電話"));
    assert!(!kind::grouping::is_date_group_key("SBI証券"));
    assert!(!kind::grouping::is_date_group_key("2026-6"));
    assert_eq!(kind::group_label("2026-06"), "2026年6月");
    assert_eq!(kind::group_label("2024-03-05"), "2024年3月5日");
    assert_eq!(kind::group_label("特定"), "特定");
    assert_eq!(kind::group_label("2026-6"), "2026-6");
}

#[test]
fn latest_name_uses_newest_settlement_per_code() {
    let mut rows = receipts::dividends();
    let mut same_date = match &rows[1] {
        ReceiptItem::Dividend(row) => row.clone(),
        _ => panic!("dividend row"),
    };
    same_date.security_name = "別名".into();
    rows.push(ReceiptItem::Dividend(same_date));
    let groups = ReceiptsTab::Dividend.table_groups(
        &rows,
        &rows,
        "9910",
        crate::features::receipts::filter::ReceiptSortOrder::Newest,
    );
    assert_eq!(groups[0].label, "TELE");
}

#[test]
fn cells_normalize_full_width_security_names() {
    let rows = receipts::dividends();
    assert!(rows[1].cells().iter().any(|cell| matches!(
        cell,
        ReceiptCell::InstrumentName { name, .. } if name == "TELE"
    )));
}

#[test]
fn group_rows_contain_only_matching_rows() {
    let domestic_rows = receipts::domestic();
    let groups = ReceiptsTab::DomesticStock.table_groups(
        &domestic_rows,
        &domestic_rows,
        "",
        crate::features::receipts::filter::ReceiptSortOrder::Newest,
    );
    assert_eq!(groups[0].rows.len(), 1);
    let fund_rows = receipts::funds();
    let groups = ReceiptsTab::MutualFund.table_groups(
        &fund_rows,
        &fund_rows,
        "",
        crate::features::receipts::filter::ReceiptSortOrder::Newest,
    );
    assert_eq!(groups[0].rows.len(), 1);
}

#[test]
fn card_row_data_details_follow_column_reorder() {
    let rows = receipts::dividends();
    let query = "特定";
    let order = filter::column_order(ReceiptsTab::Dividend, &rows, query);
    assert_eq!(order[1], 3);
    let cells = rows[0].cells();
    let card = card_row_data(
        ReceiptsTab::Dividend,
        &cells,
        &order,
        ReceiptsTab::Dividend.card_fields(),
        rows[0].summary_amounts(),
    );
    // 口座は前に出ても見出し側の項目なので明細には入らない
    assert_eq!(card.details[0].label, "商品");
    assert!(card.details.iter().all(|detail| detail.label != "口座"));
    assert_eq!(card.name, "架空電信電話");
    assert_eq!(card.account, "特定");
}

#[test]
fn receipt_dialog_follows_specified_order_and_uses_row_values() {
    for tab in ReceiptsTab::ALL {
        let rows = match tab {
            ReceiptsTab::Dividend => receipts::dividends(),
            ReceiptsTab::DomesticStock => receipts::domestic(),
            ReceiptsTab::MutualFund => receipts::funds(),
        };
        let cells = rows[0].cells();
        let order = filter::column_order(tab, &rows, "");
        let card = card_row_data(
            tab,
            &cells,
            &order,
            tab.card_fields(),
            rows[0].summary_amounts(),
        );
        let (left, right) = receipt_detail_cells(tab, &card);
        let left_labels: Vec<&str> = left.iter().map(|cell| cell.label).collect();
        let right_labels: Vec<&str> = right.iter().map(|cell| cell.label).collect();
        match tab {
            ReceiptsTab::Dividend => {
                assert_eq!(
                    left_labels,
                    [
                        labels::PAYMENT_DATE,
                        labels::QUANTITY,
                        labels::PER_SHARE_DIVIDEND
                    ]
                );
                assert_eq!(
                    right_labels,
                    [labels::BEFORE_TAX, labels::TAX, labels::AFTER_TAX]
                );
            }
            ReceiptsTab::DomesticStock => {
                assert_eq!(
                    left_labels,
                    [
                        labels::TRADE_DATE,
                        labels::QUANTITY,
                        labels::SELLING_AMOUNT,
                        labels::ACQUISITION_PRICE
                    ]
                );
                assert_eq!(
                    right_labels,
                    [labels::BEFORE_TAX, labels::TAX, labels::AFTER_TAX]
                );
            }
            ReceiptsTab::MutualFund => {
                assert_eq!(
                    left_labels,
                    [
                        labels::TRADE_DATE,
                        labels::QUANTITY,
                        labels::REDEMPTION_AMOUNT,
                        labels::AVERAGE_PRICE_PER_10K
                    ]
                );
                assert_eq!(
                    right_labels,
                    [labels::BEFORE_TAX, labels::TAX, labels::AFTER_TAX]
                );
            }
        }
        assert!(right[2].bold, "{tab:?}: 税引後は太字");
        assert_eq!(
            right[2].kind,
            AmountKind::Delta,
            "{tab:?}: 税引後は実現損益として符号と色"
        );
        assert_eq!(
            right[0].kind,
            AmountKind::Delta,
            "{tab:?}: 税引前は実現損益として符号と色"
        );
        assert!(!right[0].bold, "{tab:?}: 税引前は太字にしない");
        assert!(
            right[1].kind == AmountKind::Delta || right[1].kind == AmountKind::Plain,
            "{tab:?}: 税額は符号に応じて色を出す"
        );
        let (hero, _) = detail_value(&card, "税引後");
        assert!(!hero.is_empty(), "{tab:?}: 行の主役が無い");
        assert_eq!(right[2].value, hero, "{tab:?}: ダイアログは行と同じ基準");
    }
}

// 1件だけの特定口座の行では帯・月見出し・行の税引後が一致する
#[test]
fn single_specific_row_keeps_band_group_and_row_after_tax_equal() {
    use crate::api::dto::DomesticStock;
    let row: DomesticStock = serde_json::from_value(serde_json::json!({"id":"single", "trade_date":"2024-03-18", "settlement_date":"2024-03-18", "security_code":"9905", "security_name":"架空ゲーム", "account":"特定口座", "shares":10, "asked_price":5500, "proceeds":55000, "purchase_price":5000, "realized_profit_and_loss":5000, "taxes":1015, "realized_profit_and_loss_after_tax":3985, "created_at":""})).unwrap();
    let rows = vec![ReceiptItem::DomesticStock(row)];
    let query = "9905";
    let filtered = filter::filter_receipts(ReceiptsTab::DomesticStock, &rows, query);
    assert_eq!(filtered.len(), 1);
    assert_eq!(
        super::summary::header_summary(ReceiptsTab::DomesticStock, &filtered, None, true)
            .iter()
            .map(|v| v.1)
            .collect::<Vec<_>>(),
        [dec!(5000), dec!(1015), dec!(3985)]
    );
    let groups = ReceiptsTab::DomesticStock.table_groups(
        &filtered,
        &rows,
        query,
        crate::features::receipts::filter::ReceiptSortOrder::Newest,
    );
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].summary, ["¥5,000", "¥1,015", "¥3,985"]);
    let card = card_for(ReceiptsTab::DomesticStock, filtered[0].clone());
    assert_eq!(
        single_row_headline(std::slice::from_ref(&card)),
        vec![(labels::AFTER_TAX, "+¥3,985".to_string())]
    );
    assert_eq!(detail_value(&card, "税引後").0, "+¥3,985");
    let (left, right) = receipt_detail_cells(ReceiptsTab::DomesticStock, &card);
    assert_eq!(left[0].label, "約定日");
    assert_eq!(left[2].label, "売却額(合計)");
    assert_eq!(right[0].label, "税引前");
    assert_eq!(right[0].value, "+¥5,000");
    assert_eq!(right[2].label, "税引後");
    assert!(right[2].bold);
}

#[test]
fn condition_count_covers_structured_filters_only() {
    use super::action_bar::condition::condition_count;
    use crate::features::receipts::filter::{ReceiptSearch, SearchKey};

    let mut search = ReceiptSearch::new(false);
    assert_eq!(condition_count(&search), 0);
    // 銘柄名・コードの検索は一覧側の入力欄で扱うため、帯の件数には入れない
    search.set_securities_query("TELE".to_string());
    assert_eq!(condition_count(&search), 0);
    search.select_quick(SearchKey::Products, "国内株式".to_string());
    search.select_quick(SearchKey::Accounts, "特定".to_string());
    assert_eq!(condition_count(&search), 2);
    search.set_date_query("2024".to_string());
    assert_eq!(condition_count(&search), 3);
    search.clear_key(SearchKey::Accounts, false);
    assert_eq!(condition_count(&search), 2);
}

#[test]
fn profit_sign_uses_plus_minus_and_zero_has_no_sign() {
    assert!(is_positive_text("¥1,234"));
    assert!(is_positive_text("+¥1,234"));
    assert!(!is_positive_text("-¥1,234"));
    assert!(!is_positive_text("¥0"));
    assert!(!is_positive_text("—"));
    assert!(is_negative_text("-¥1,234"));
    assert!(!is_negative_text("¥1,234"));
    assert!(!is_negative_text("-¥0"));
}

#[test]
fn unit_suffixed_amounts_keep_sign_detection() {
    assert!(is_positive_text("10.0千円"));
    assert!(is_negative_text("-10.0千円"));
    assert!(!is_positive_text("0.0千円"));
    assert!(!is_negative_text("0.0千円"));
    assert!(is_positive_text("1.0万円"));
    assert!(is_negative_text("-1.0万円"));
    assert!(is_negative_text("-0.0千円"));
    assert!(!is_positive_text("-0.0千円"));
    assert!(!is_positive_text("—"));
    assert!(!is_negative_text("—"));
}

#[test]
fn profit_zero_has_no_sign() {
    let ReceiptItem::DomesticStock(mut stock) = receipts::domestic().remove(0) else {
        unreachable!()
    };
    stock.realized_profit_and_loss = dec!(0);
    stock.taxes = dec!(0);
    stock.realized_profit_and_loss_after_tax = dec!(0);
    let card = card_for(
        ReceiptsTab::DomesticStock,
        ReceiptItem::DomesticStock(stock),
    );
    let (text, tone) = detail_value(&card, "実現損益");
    assert_eq!(text, "¥0");
    assert_eq!(tone, SummaryTone::Neutral);
}

#[test]
fn profit_positive_gets_plus_and_green_only_for_profit_labels() {
    let ReceiptItem::DomesticStock(mut stock) = receipts::domestic().remove(0) else {
        unreachable!()
    };
    stock.realized_profit_and_loss = dec!(1000);
    stock.taxes = dec!(203);
    stock.realized_profit_and_loss_after_tax = dec!(797);
    let card = card_for(
        ReceiptsTab::DomesticStock,
        ReceiptItem::DomesticStock(stock),
    );
    let (text, tone) = detail_value(&card, "実現損益");
    assert_eq!(text, "+¥1,000");
    assert_eq!(tone, SummaryTone::Gain);
    let (after_text, after_tone) = detail_value(&card, "税引後");
    assert_eq!(after_text, "+¥797");
    assert_eq!(after_tone, SummaryTone::Gain);
    let (tax_text, tax_tone) = detail_value(&card, "税額");
    assert_eq!(tax_text, "-¥203");
    assert_eq!(tax_tone, SummaryTone::Loss);
}

#[test]
fn tax_zero_uses_plain_and_refund_uses_plus() {
    let ReceiptItem::DomesticStock(mut stock) = receipts::domestic().remove(0) else {
        unreachable!()
    };
    stock.realized_profit_and_loss = dec!(1000);
    stock.taxes = dec!(0);
    stock.realized_profit_and_loss_after_tax = dec!(1000);
    let card = card_for(
        ReceiptsTab::DomesticStock,
        ReceiptItem::DomesticStock(stock.clone()),
    );
    let (zero_text, zero_tone) = detail_value(&card, "税額");
    assert_eq!(zero_text, "¥0");
    assert_eq!(zero_tone, SummaryTone::Neutral);
    assert_eq!(
        amount_kind_for_label(ReceiptsTab::DomesticStock, "税額", "¥0"),
        AmountKind::Plain
    );

    stock.taxes = dec!(-100);
    stock.realized_profit_and_loss_after_tax = dec!(1100);
    let card = card_for(
        ReceiptsTab::DomesticStock,
        ReceiptItem::DomesticStock(stock),
    );
    let (refund_text, refund_tone) = detail_value(&card, "税額");
    assert_eq!(refund_text, format!("+¥100 {}", labels::TAX_REFUND));
    assert_eq!(refund_tone, SummaryTone::Neutral);
    assert_eq!(
        amount_kind_for_label(ReceiptsTab::DomesticStock, "税額", "-¥100"),
        AmountKind::Plain
    );
}

#[test]
fn before_tax_loss_uses_minus_and_delta() {
    let ReceiptItem::DomesticStock(mut stock) = receipts::domestic().remove(0) else {
        unreachable!()
    };
    stock.realized_profit_and_loss = dec!(-1000);
    stock.taxes = dec!(0);
    stock.realized_profit_and_loss_after_tax = dec!(-1000);
    let card = card_for(
        ReceiptsTab::DomesticStock,
        ReceiptItem::DomesticStock(stock),
    );
    let (text, tone) = detail_value(&card, "実現損益");
    assert_eq!(text, "-¥1,000");
    assert_eq!(tone, SummaryTone::Loss);
    let (left, right) = receipt_detail_cells(ReceiptsTab::DomesticStock, &card);
    let _ = left;
    let before = right
        .iter()
        .find(|cell| cell.label == "税引前")
        .expect("税引前がある");
    assert_eq!(before.value, "-¥1,000");
    assert_eq!(before.kind, AmountKind::Delta);
    assert_eq!(before.tone, SummaryTone::Loss);
}

#[test]
fn dividend_receipt_gets_plus_as_inflow() {
    let ReceiptItem::Dividend(mut dividend) = receipts::dividends().remove(0) else {
        unreachable!()
    };
    dividend.dividends_before_tax = dec!(500);
    dividend.net_amount_received = dec!(400);
    dividend.taxes = dec!(100);
    let card = card_for(ReceiptsTab::Dividend, ReceiptItem::Dividend(dividend));
    let (gross_text, gross_tone) = detail_value(&card, "配当金");
    assert_eq!(gross_text, "+¥500");
    assert_eq!(gross_tone, SummaryTone::Gain);
    let (net_text, net_tone) = detail_value(&card, "税引後");
    assert_eq!(net_text, "+¥400");
    assert_eq!(net_tone, SummaryTone::Gain);
    let (tax_text, tax_tone) = detail_value(&card, "税額");
    assert_eq!(tax_text, "-¥100");
    assert_eq!(tax_tone, SummaryTone::Loss);
}

#[test]
fn summary_band_keeps_primary_last_and_breakdown_order() {
    for tab in ReceiptsTab::ALL {
        let labels: Vec<&str> = tab
            .header_items()
            .into_iter()
            .map(|(label, _)| label)
            .collect();
        assert_eq!(labels.len(), 3);
        let primary = labels[2];
        let breakdown = &labels[..2];
        match tab {
            ReceiptsTab::Dividend => {
                assert_eq!(primary, "税引後");
                assert_eq!(breakdown, ["配当金", "税額"]);
            }
            ReceiptsTab::DomesticStock | ReceiptsTab::MutualFund => {
                assert_eq!(primary, "税引後");
                assert_eq!(breakdown[0], "実現損益");
                assert_eq!(breakdown[1], "税額");
            }
        }
    }
}

#[test]
fn summary_breakdown_labels_show_tax_basis() {
    assert_eq!(
        breakdown_label(labels::DIVIDEND_AMOUNT),
        labels::DIVIDEND_BEFORE_TAX
    );
    assert_eq!(
        breakdown_label(labels::REALIZED_PROFIT_LOSS),
        labels::REALIZED_BEFORE_TAX
    );
    assert_eq!(breakdown_label(labels::TAX), labels::TAX);
    assert_eq!(breakdown_label(labels::AFTER_TAX), labels::AFTER_TAX);
}

#[test]
fn summary_band_pc_and_mobile_share_tax_basis_labels() {
    for tab in ReceiptsTab::ALL {
        let items: Vec<(&str, bool)> = tab.header_items().into_iter().collect();
        let pc: Vec<&str> = items[..2]
            .iter()
            .map(|(label, _)| breakdown_label(label))
            .collect();
        match tab {
            ReceiptsTab::Dividend => assert_eq!(pc, [labels::DIVIDEND_BEFORE_TAX, labels::TAX]),
            ReceiptsTab::DomesticStock | ReceiptsTab::MutualFund => {
                assert_eq!(pc, [labels::REALIZED_BEFORE_TAX, labels::TAX]);
            }
        }
    }
}

#[test]
fn primary_value_tone_follows_value_for_dividend_too() {
    use crate::ui::summary::SummaryTone;
    assert_eq!(super::summary::value_tone(dec!(-1200)), SummaryTone::Loss);
    assert_eq!(super::summary::value_tone(dec!(1200)), SummaryTone::Gain);
    assert_eq!(
        super::summary::value_tone(Decimal::ZERO),
        SummaryTone::Neutral
    );
}

#[test]
fn band_breakdown_signs_match_detail_dialog() {
    use crate::ui::summary::SummaryTone;
    let (text, tone) = band_value(labels::DIVIDEND_AMOUNT, dec!(2000));
    assert_eq!(text, "+¥2,000");
    assert_eq!(tone, SummaryTone::Gain);
    let (text, tone) = band_value(labels::REALIZED_PROFIT_LOSS, dec!(-500));
    assert_eq!(text, "-¥500");
    assert_eq!(tone, SummaryTone::Loss);
    let (text, tone) = band_value(labels::TAX, dec!(406));
    assert_eq!(text, "-¥406");
    assert_eq!(tone, SummaryTone::Loss);
    let (text, tone) = band_value(labels::TAX, dec!(-100));
    assert_eq!(text, format!("+¥100 {}", labels::TAX_REFUND));
    assert_eq!(tone, SummaryTone::Neutral);
    let (text, tone) = band_value(labels::TAX, Decimal::ZERO);
    assert_eq!(text, "¥0");
    assert_eq!(tone, SummaryTone::Neutral);
}

#[test]
fn band_breakdown_treats_dust_as_neutral() {
    use crate::ui::summary::SummaryTone;
    let (text, tone) = band_value(labels::DIVIDEND_AMOUNT, dec!(0.4));
    assert_eq!(text, "¥0.4");
    assert_eq!(tone, SummaryTone::Neutral);
    let (text, tone) = band_value(labels::REALIZED_PROFIT_LOSS, dec!(-0.4));
    assert_eq!(text, "¥0.4");
    assert_eq!(tone, SummaryTone::Neutral);
    let (text, tone) = band_value(labels::TAX, dec!(0.4));
    assert_eq!(text, "¥0.4");
    assert_eq!(tone, SummaryTone::Neutral);
    let (text, tone) = band_value(labels::TAX, dec!(-0.4));
    assert_eq!(text, format!("¥0.4 {}", labels::TAX_REFUND));
    assert_eq!(tone, SummaryTone::Neutral);
    assert_eq!(value_tone(dec!(0.4)), SummaryTone::Neutral);
    assert_eq!(value_tone(dec!(-0.4)), SummaryTone::Neutral);
}

#[test]
fn band_value_keeps_man_decimal_for_dust_loss() {
    use crate::settings;
    use crate::settings::AmountUnit;
    use leptos::prelude::Set;
    let unit = settings::amount_unit_signal();
    unit.set(AmountUnit::Man);
    let (text, tone) = band_value(labels::DIVIDEND_AMOUNT, dec!(-99));
    assert_eq!(text, "-0.0万円");
    assert_eq!(tone, crate::ui::summary::SummaryTone::Loss);
    let (text, tone) = band_value(labels::DIVIDEND_AMOUNT, dec!(99));
    assert_eq!(text, "+0万円");
    assert_eq!(tone, crate::ui::summary::SummaryTone::Gain);
    unit.set(AmountUnit::Yen);
}

#[test]
fn domestic_month_sums_same_day_refunds_and_excludes_nisa_from_tax() {
    let trade = |day: &str, account: &str, profit: Decimal, tax: Decimal| {
        let mut item = receipts::domestic().remove(0);
        if let ReceiptItem::DomesticStock(row) = &mut item {
            row.trade_date = day.into();
            row.account = account.parse().unwrap();
            row.realized_profit_and_loss = profit;
            row.taxes = tax;
            row.realized_profit_and_loss_after_tax = profit - tax;
        }
        item
    };
    let rows = [
        trade("2024-03-01", "特定", dec!(10000), dec!(1828)),
        trade("2024-03-01", "特定", dec!(-10000), dec!(-1828)),
        trade("2024-03-01", "NISA", dec!(500), dec!(0)),
        trade("2024-03-02", "特定", dec!(3), dec!(0)),
        trade("2024-03-02", "特定", dec!(3), dec!(0)),
        trade("2024-02-29", "特定", dec!(-1000), dec!(0)),
    ];
    let tab = ReceiptsTab::DomesticStock;
    let groups = tab.table_groups(&rows, &rows, "", filter::ReceiptSortOrder::Newest);
    assert_eq!(groups[0].summary_values, [dec!(506), dec!(0), dec!(506)]);
    assert_eq!(
        groups[0].summary_values,
        tab.client_summary_triple(&rows[..5])
    );
    assert!(
        groups[0]
            .row_amounts
            .contains(&(dec!(10000), dec!(1828), dec!(8172)))
    );
    let subset = tab.table_groups(&rows[..2], &rows, "", filter::ReceiptSortOrder::Oldest);
    assert_eq!(subset[0].summary_values, [Decimal::ZERO; 3]);
}

#[test]
fn row_group_band_share_after_tax_total() {
    let mut domestic_row = receipts::domestic().remove(0);
    if let ReceiptItem::DomesticStock(row) = &mut domestic_row {
        row.taxes = dec!(203);
        row.realized_profit_and_loss_after_tax = dec!(797);
    }
    let domestic_rows = vec![domestic_row];
    let domestic_card = card_for(ReceiptsTab::DomesticStock, domestic_rows[0].clone());
    assert_eq!(detail_value(&domestic_card, "税引後").0, "+¥797");
    let fund_card = card_for(ReceiptsTab::MutualFund, receipts::funds().remove(0));
    assert_eq!(detail_value(&fund_card, "税引後").0, "+¥900");
    let dividend_card = card_for(ReceiptsTab::Dividend, receipts::dividends().remove(0));
    assert_eq!(detail_value(&dividend_card, "税引後").0, "+¥400");
    for (tab, rows) in [
        (ReceiptsTab::Dividend, receipts::dividends()),
        (ReceiptsTab::DomesticStock, domestic_rows),
        (ReceiptsTab::MutualFund, receipts::funds()),
    ] {
        let band_after_tax = tab.client_summary_triple(&rows)[2];
        let row_sum: Decimal = rows.iter().map(|row| row.summary_amounts().2).sum();
        assert_eq!(band_after_tax, row_sum);
    }
}

#[test]
fn month_headline_uses_after_tax_total() {
    // 税引前と税引後が違う集計でも月見出しは税引後を選ぶ
    let stock = vec![
        ("実現損益", "+¥1,000".to_string()),
        ("税額", "¥203".to_string()),
        ("税引後", "+¥797".to_string()),
    ];
    assert_eq!(group_headline_value(&stock), "+¥797");
    let dividend = vec![
        ("配当金", "¥500".to_string()),
        ("税額", "¥100".to_string()),
        ("税引後", "¥400".to_string()),
    ];
    assert_eq!(group_headline_value(&dividend), "¥400");
}

#[test]
fn group_headline_amount_uses_delta_kind() {
    // 月見出しの金額は配当金・実現損益とも Delta の種別で出す
    let dividend = vec![
        ("配当金", "¥500".to_string()),
        ("税額", "¥100".to_string()),
        ("税引後", "¥400".to_string()),
    ];
    let dividend_values = vec![dec!(500), dec!(100), dec!(400)];
    let item = group_headline_summary(ReceiptsTab::Dividend, &dividend, &dividend_values)
        .expect("見出しがある");
    assert_eq!(item.label, ReceiptsTab::Dividend.summary_primary_label());
    assert_eq!(item.value, "+¥400");
    assert_eq!(item.kind, AmountKind::Delta);
    assert_eq!(item.tone, SummaryTone::Gain);
    let stock = vec![
        ("実現損益", "+¥1,000".to_string()),
        ("税額", "¥203".to_string()),
        ("税引後", "+¥797".to_string()),
    ];
    let stock_values = vec![dec!(1000), dec!(203), dec!(797)];
    let item = group_headline_summary(ReceiptsTab::DomesticStock, &stock, &stock_values)
        .expect("見出しがある");
    assert_eq!(
        item.label,
        ReceiptsTab::DomesticStock.summary_primary_label()
    );
    assert_eq!(item.value, "+¥797");
    assert_eq!(item.kind, AmountKind::Delta);
    assert_eq!(item.tone, SummaryTone::Gain);
    assert!(group_headline_summary(ReceiptsTab::Dividend, &[], &[]).is_none());
}

#[test]
fn amount_display_matches_formatted_text_signs() {
    use crate::settings;
    for value in [
        dec!(0),
        dec!(1),
        dec!(-1),
        dec!(123456789),
        dec!(-123456789),
        dec!(1.5),
        dec!(-1.5),
        dec!(0.01),
        dec!(-0.01),
    ] {
        let raw = settings::format_amount(value);
        let cases = [
            (
                ReceiptsTab::Dividend,
                labels::DIVIDEND_AMOUNT,
                (value, Decimal::ZERO, Decimal::ZERO),
            ),
            (
                ReceiptsTab::Dividend,
                labels::AFTER_TAX,
                (Decimal::ZERO, Decimal::ZERO, value),
            ),
            (
                ReceiptsTab::DomesticStock,
                labels::REALIZED_PROFIT_LOSS,
                (value, Decimal::ZERO, Decimal::ZERO),
            ),
            (
                ReceiptsTab::DomesticStock,
                labels::AFTER_TAX,
                (Decimal::ZERO, Decimal::ZERO, value),
            ),
            (
                ReceiptsTab::MutualFund,
                labels::AFTER_TAX,
                (Decimal::ZERO, Decimal::ZERO, value),
            ),
            (
                ReceiptsTab::Dividend,
                labels::TAX,
                (Decimal::ZERO, value, Decimal::ZERO),
            ),
            (
                ReceiptsTab::DomesticStock,
                labels::TAX,
                (Decimal::ZERO, value, Decimal::ZERO),
            ),
        ];
        for (tab, label, amounts) in cases {
            let amount = if label == labels::TAX {
                amounts.1
            } else if label == labels::AFTER_TAX {
                amounts.2
            } else {
                amounts.0
            };
            let (text, tone, _) = amount_display(tab, label, &raw, Some(amount));
            assert_eq!(
                (text.clone(), tone),
                (
                    signed_text_for_profit(tab, label, &raw),
                    labeled_value_tone(tab, label, &raw),
                ),
                "{tab:?} {label} {value} {raw}",
            );
        }
    }
    for missing in ["—", "", "ＴＥＬＥ"] {
        for tab in ReceiptsTab::ALL {
            let (text, tone, _) = amount_display(tab, labels::AFTER_TAX, missing, None);
            assert_eq!(text, missing);
            assert_eq!(tone, SummaryTone::Neutral);
        }
    }
}

#[test]
fn scaled_subtotals_keep_unsigned_zero_for_positive_rounding() {
    use crate::settings::AmountUnit;
    use leptos::prelude::Set;
    let unit = crate::settings::amount_unit_signal();
    let prev = crate::settings::current_amount_unit();
    for (amount_unit, tiny, visible) in [
        (AmountUnit::Sen, dec!(40), dec!(400)),
        (AmountUnit::Man, dec!(400), dec!(4000)),
    ] {
        unit.set(amount_unit);
        // 表示がゼロに丸まる正値は符号なし・中立のまま
        let raw = crate::settings::format_amount(tiny);
        assert!(
            raw.starts_with('0'),
            "{amount_unit:?} {tiny} {raw}: 丸めゼロの表示のはず"
        );
        let zero = group_headline_summary(
            ReceiptsTab::Dividend,
            &[
                ("配当金", raw.clone()),
                ("税額", raw.clone()),
                ("税引後", raw.clone()),
            ],
            &[tiny, tiny, tiny],
        )
        .expect("見出しがある");
        assert_eq!(zero.value, raw, "{amount_unit:?} {tiny}");
        assert_eq!(zero.tone, SummaryTone::Neutral);
        // 同じ丸めでも負値は "-0.0" と出て負のまま
        let raw = crate::settings::format_amount(-tiny);
        assert!(raw.starts_with("-0"), "{amount_unit:?} {raw}");
        let loss = group_headline_summary(
            ReceiptsTab::Dividend,
            &[
                ("配当金", raw.clone()),
                ("税額", raw.clone()),
                ("税引後", raw.clone()),
            ],
            &[-tiny, -tiny, -tiny],
        )
        .expect("見出しがある");
        assert_eq!(loss.value, raw, "{amount_unit:?}");
        assert_eq!(loss.tone, SummaryTone::Loss);
        // "0.4" と残る値は符号を保つ
        let raw = crate::settings::format_amount(visible);
        assert!(raw.starts_with("0.4"), "{amount_unit:?} {raw}");
        let kept = group_headline_summary(
            ReceiptsTab::Dividend,
            &[
                ("配当金", raw.clone()),
                ("税額", raw.clone()),
                ("税引後", raw.clone()),
            ],
            &[visible, visible, visible],
        )
        .expect("見出しがある");
        assert_eq!(kept.value, format!("+{raw}"));
        assert_eq!(kept.tone, SummaryTone::Gain);
    }
    unit.set(prev);
}

#[test]
fn single_day_group_headline_uses_row_after_tax() {
    // 集計が無い単発の日はその行の税引後を見出しに出す
    let card = card_for(ReceiptsTab::DomesticStock, receipts::domestic().remove(0));
    let headline = single_row_headline(std::slice::from_ref(&card));
    assert_eq!(headline, [(labels::AFTER_TAX, "+¥112".to_string())]);
    assert_eq!(single_row_headline(&[]), [] as [(&str, String); 0]);
}

#[test]
fn detail_dialog_keeps_aux_amounts_removed_from_row() {
    for tab in ReceiptsTab::ALL {
        let mut rows = match tab {
            ReceiptsTab::Dividend => receipts::dividends(),
            ReceiptsTab::DomesticStock => receipts::domestic(),
            ReceiptsTab::MutualFund => receipts::funds(),
        };
        let card = card_for(tab, rows.remove(0));
        let (left, right) = receipt_detail_cells(tab, &card);
        let (label, expected) = match tab {
            ReceiptsTab::Dividend => (
                labels::BEFORE_TAX,
                detail_value(&card, labels::DIVIDEND_AMOUNT).0,
            ),
            ReceiptsTab::DomesticStock => (
                labels::SELLING_AMOUNT,
                detail_value(&card, labels::SELLING_AMOUNT).0,
            ),
            ReceiptsTab::MutualFund => (
                labels::REDEMPTION_AMOUNT,
                detail_value(&card, labels::REDEMPTION_AMOUNT).0,
            ),
        };
        assert!(!expected.is_empty(), "{tab:?}: 行の補助の金額が無い");
        let shown = left
            .iter()
            .chain(right.iter())
            .find(|cell| cell.label == label)
            .unwrap_or_else(|| panic!("{tab:?}: ダイアログに{label}が無い"));
        assert_eq!(
            shown.value, expected,
            "{tab:?}: ダイアログは行と同じ補助の金額"
        );
    }
}

#[test]
fn period_draft_apply_carries_segment_and_inputs_to_search() {
    use super::action_bar::popover::apply_period_draft;
    use crate::features::receipts::filter::{DateSegment, ReceiptSearch};
    let owner = Owner::new();
    owner.with(|| {
        let search = RwSignal::new(ReceiptSearch::new(true));
        let mut draft = ReceiptSearch::new(true);
        draft.change_date_segment(DateSegment::Month);
        draft.select_year("2024".to_string());
        draft.date_inputs.month_value = "06".to_string();
        draft.set_date_query("2024-06".to_string());
        apply_period_draft(search, &draft, true);
        search.with(|s| {
            assert!(!s.date_all);
            assert_eq!(s.date_segment, DateSegment::Month);
            assert_eq!(s.date_inputs.year_value, "2024");
            assert_eq!(s.date_inputs.month_value, "06");
            assert_eq!(s.selected_queries.date, "2024-06");
            assert_eq!(s.query, "");
        });
    });
}

#[test]
fn period_draft_apply_with_all_clears_date_condition() {
    use super::action_bar::popover::apply_period_draft;
    use crate::features::receipts::filter::{ReceiptSearch, SearchKey};
    let owner = Owner::new();
    owner.with(|| {
        let search = RwSignal::new({
            let mut initial = ReceiptSearch::new(true);
            initial.set_date_query("2024".to_string());
            initial
        });
        let mut draft = ReceiptSearch::new(true);
        draft.clear_key(SearchKey::Date, true);
        assert!(draft.date_all);
        apply_period_draft(search, &draft, true);
        search.with(|s| {
            assert!(s.date_all);
            assert_eq!(s.selected_queries.date, "");
            assert!(!s.query.contains("2024"));
        });
    });
}

#[test]
fn date_tag_text_splits_range_ends_into_parts() {
    use super::action_bar::search_row::date_tag_text;
    let full = date_tag_text("2024..2025");
    assert!(full.contains("2024"));
    assert!(full.contains("2025"));
    let until = date_tag_text("..2025");
    assert!(!until.contains("2024"));
    assert!(until.contains("2025"));
    let from = date_tag_text("2024..");
    assert!(from.contains("2024"));
    assert!(!from.contains("2025"));
    assert_ne!(full, until);
    assert_ne!(full, from);
    assert_ne!(until, from);
    assert!(date_tag_text("2024").contains("2024"));
    assert_eq!(date_tag_text(""), "");
}

#[test]
fn fund_acquisition_uses_per_10k_label_everywhere() {
    let columns: Vec<&str> = ReceiptsTab::MutualFund
        .columns()
        .iter()
        .map(|c| c.header)
        .collect();
    assert!(columns.contains(&labels::AVERAGE_PRICE_PER_10K));
    assert!(!columns.contains(&labels::ACQUISITION_PRICE));
    let compact = ReceiptsTab::MutualFund.compact_headers();
    assert!(compact.contains(&labels::AVERAGE_PRICE_PER_10K));
    let rows = receipts::funds();
    let cells = rows[0].cells();
    let order = filter::column_order(ReceiptsTab::MutualFund, &rows, "");
    let card = card_row_data(
        ReceiptsTab::MutualFund,
        &cells,
        &order,
        ReceiptsTab::MutualFund.card_fields(),
        rows[0].summary_amounts(),
    );
    assert!(
        card.details
            .iter()
            .any(|d| d.label == labels::AVERAGE_PRICE_PER_10K)
    );
    let (left, _) = receipt_detail_cells(ReceiptsTab::MutualFund, &card);
    assert!(
        left.iter()
            .any(|c| c.label == labels::AVERAGE_PRICE_PER_10K)
    );
    assert!(
        ReceiptsTab::DomesticStock
            .columns()
            .iter()
            .any(|c| c.header == labels::ACQUISITION_PRICE)
    );
}

#[test]
fn tax_refund_shows_refund_word_and_stays_neutral() {
    let (text, tone, kind) = amount_display(
        ReceiptsTab::DomesticStock,
        labels::TAX,
        "-¥100",
        Some(Decimal::from(-100)),
    );
    assert!(text.contains(labels::TAX_REFUND));
    assert_eq!(tone, SummaryTone::Neutral);
    assert_eq!(kind, AmountKind::Plain);
    let (band_text, band_tone) = band_value(labels::TAX, dec!(-100));
    assert!(band_text.contains(labels::TAX_REFUND));
    assert_eq!(band_tone, crate::ui::summary::SummaryTone::Neutral);
    let (paid_text, paid_tone, paid_kind) = amount_display(
        ReceiptsTab::DomesticStock,
        labels::TAX,
        "¥100",
        Some(Decimal::from(100)),
    );
    assert!(!paid_text.contains(labels::TAX_REFUND));
    assert_eq!(paid_tone, SummaryTone::Loss);
    assert_eq!(paid_kind, AmountKind::Delta);
}

#[test]
fn amount_display_sign_and_tax_rules() {
    let cases = [
        (
            ReceiptsTab::DomesticStock,
            labels::REALIZED_PROFIT_LOSS,
            "¥1,000",
            Some(dec!(1000)),
            ("+¥1,000", SummaryTone::Gain, AmountKind::Delta),
        ),
        (
            ReceiptsTab::DomesticStock,
            labels::REALIZED_PROFIT_LOSS,
            "-¥500",
            Some(dec!(-500)),
            ("-¥500", SummaryTone::Loss, AmountKind::Delta),
        ),
        (
            ReceiptsTab::DomesticStock,
            labels::REALIZED_PROFIT_LOSS,
            "¥0",
            Some(dec!(0)),
            ("¥0", SummaryTone::Neutral, AmountKind::Delta),
        ),
        (
            ReceiptsTab::Dividend,
            labels::TAX,
            "¥100",
            Some(dec!(100)),
            ("-¥100", SummaryTone::Loss, AmountKind::Delta),
        ),
        (
            ReceiptsTab::Dividend,
            labels::TAX,
            "-¥100",
            Some(dec!(-100)),
            ("+¥100 還付", SummaryTone::Neutral, AmountKind::Plain),
        ),
        (
            ReceiptsTab::Dividend,
            labels::TAX,
            "¥0",
            Some(dec!(0)),
            ("¥0", SummaryTone::Neutral, AmountKind::Plain),
        ),
    ];
    for (tab, label, raw, amount, expected) in cases {
        let actual = amount_display(tab, label, raw, amount);
        assert_eq!(
            (actual.0.as_str(), actual.1, actual.2),
            expected,
            "label={label} raw={raw} amount={amount:?}"
        );
    }
}

#[test]
fn round_for_summary_display_zeroes_tiny_positive_by_unit() {
    use crate::settings;
    use crate::settings::AmountUnit;
    use leptos::prelude::Set;
    let unit = settings::amount_unit_signal();
    let prev = unit.get_untracked();
    unit.set(AmountUnit::Yen);
    assert_eq!(round_for_summary_display(dec!(0)), dec!(0));
    assert_eq!(round_for_summary_display(dec!(-1)), dec!(-1));
    assert_eq!(round_for_summary_display(dec!(1)), dec!(1));

    unit.set(AmountUnit::Man);
    assert_eq!(round_for_summary_display(dec!(1)), dec!(0));
    assert_eq!(round_for_summary_display(dec!(499)), dec!(0));
    assert_eq!(round_for_summary_display(dec!(500)), dec!(500));
    assert_eq!(round_for_summary_display(dec!(-1)), dec!(-1));
    unit.set(prev);
}

#[test]
fn band_value_rules_match_receipt_signs() {
    let (text, tone) = band_value(labels::REALIZED_PROFIT_LOSS, dec!(1000));
    assert_eq!(text, "+¥1,000");
    assert_eq!(tone, crate::ui::summary::SummaryTone::Gain);

    let (text, tone) = band_value(labels::REALIZED_PROFIT_LOSS, dec!(-500));
    assert_eq!(text, "-¥500");
    assert_eq!(tone, crate::ui::summary::SummaryTone::Loss);

    let (text, tone) = band_value(labels::TAX, dec!(100));
    assert_eq!(text, "-¥100");
    assert_eq!(tone, crate::ui::summary::SummaryTone::Loss);

    let (text, tone) = band_value(labels::TAX, dec!(0));
    assert_eq!(text, "¥0");
    assert_eq!(tone, crate::ui::summary::SummaryTone::Neutral);

    let (text, tone) = band_value(labels::DIVIDEND_AMOUNT, dec!(500));
    assert_eq!(text, "+¥500");
    assert_eq!(tone, crate::ui::summary::SummaryTone::Gain);
}

#[test]
fn receipt_detail_cells_dividend() {
    let row = receipts::dividends().remove(0);
    let card = card_for(ReceiptsTab::Dividend, row);
    let (left, right) = receipt_detail_cells(ReceiptsTab::Dividend, &card);
    let (qty, _) = detail_value(&card, labels::QUANTITY);
    let (per_share, _) = detail_value(&card, labels::PER_SHARE_DIVIDEND);

    assert_eq!(
        left,
        vec![
            crate::ui::detail_dialog::DetailCell::plain(
                labels::PAYMENT_DATE,
                crate::ui::format::format_iso_date("2024-06-21"),
            ),
            crate::ui::detail_dialog::DetailCell::plain(labels::QUANTITY, qty),
            crate::ui::detail_dialog::DetailCell::plain(labels::PER_SHARE_DIVIDEND, per_share,),
        ]
    );
    assert_eq!(right.len(), 3);
    assert_eq!(right[0].label, labels::BEFORE_TAX);
    assert_eq!(right[0].value, "+¥500");
    assert_eq!(right[0].tone, SummaryTone::Gain);
    assert!(!right[0].bold);
    assert_eq!(right[0].kind, AmountKind::Delta);
    assert_eq!(right[1].label, labels::TAX);
    assert_eq!(right[1].value, "-¥100");
    assert_eq!(right[1].tone, SummaryTone::Loss);
    assert_eq!(right[1].kind, AmountKind::Delta);
    assert_eq!(right[2].label, labels::AFTER_TAX);
    assert_eq!(right[2].value, "+¥400");
    assert_eq!(right[2].tone, SummaryTone::Gain);
    assert!(right[2].bold);
    assert_eq!(right[2].kind, AmountKind::Delta);
}

#[test]
fn receipt_detail_cells_domestic_stock() {
    let row = receipts::domestic().remove(0);
    let card = card_for(ReceiptsTab::DomesticStock, row);
    let (left, right) = receipt_detail_cells(ReceiptsTab::DomesticStock, &card);
    let (qty, _) = detail_value(&card, labels::QUANTITY);
    let (amount, _) = detail_value(&card, labels::SELLING_AMOUNT);
    let (cost, _) = detail_value(&card, labels::ACQUISITION_PRICE);

    assert_eq!(left[0].label, labels::TRADE_DATE);
    assert_eq!(
        left[1],
        crate::ui::detail_dialog::DetailCell::plain(labels::QUANTITY, qty)
    );
    assert_eq!(
        left[2],
        crate::ui::detail_dialog::DetailCell::plain(labels::SELLING_AMOUNT, amount)
    );
    assert_eq!(
        left[3],
        crate::ui::detail_dialog::DetailCell::plain(labels::ACQUISITION_PRICE, cost)
    );

    assert_eq!(right[0].label, labels::BEFORE_TAX);
    assert_eq!(right[0].value, "+¥1,000");
    assert_eq!(right[0].kind, AmountKind::Delta);
    assert_eq!(right[1].label, labels::TAX);
    assert_eq!(right[1].value, "-¥888");
    assert_eq!(right[1].tone, SummaryTone::Loss);
    assert_eq!(right[1].kind, AmountKind::Delta);
    assert_eq!(right[2].label, labels::AFTER_TAX);
    assert_eq!(right[2].value, "+¥112");
    assert!(right[2].bold);
    assert_eq!(right[2].kind, AmountKind::Delta);
}

#[test]
fn receipt_detail_cells_mutualfund_uses_average_price_label() {
    let row = receipts::funds().remove(0);
    let card = card_for(ReceiptsTab::MutualFund, row);
    let (left, right) = receipt_detail_cells(ReceiptsTab::MutualFund, &card);
    assert_eq!(left[2].label, labels::REDEMPTION_AMOUNT);
    assert_eq!(left[3].label, labels::AVERAGE_PRICE_PER_10K);
    assert_eq!(right[0].label, labels::BEFORE_TAX);
    assert_eq!(right[2].label, labels::AFTER_TAX);
}

#[test]
fn group_headline_helpers() {
    assert_eq!(group_headline_value(&[]), "");
    let summary = vec![
        (labels::DIVIDEND_AMOUNT, "¥500".to_string()),
        (labels::TAX, "¥100".to_string()),
        (labels::AFTER_TAX, "¥400".to_string()),
    ];
    assert_eq!(group_headline_value(&summary), "¥400");

    let row = receipts::dividends().remove(0);
    let card = card_for(ReceiptsTab::Dividend, row);
    let single = single_row_headline(&[card]);
    assert_eq!(single, vec![(labels::AFTER_TAX, "+¥400".to_string())]);
    assert_eq!(single_row_headline(&[]), Vec::<(&str, String)>::new());

    let values = vec![dec!(500), dec!(100), dec!(400)];
    let headline = group_headline_summary(ReceiptsTab::Dividend, &summary, &values).unwrap();
    assert_eq!(
        headline.label,
        ReceiptsTab::Dividend.summary_primary_label()
    );
    assert_eq!(headline.value, "+¥400");
    assert_eq!(headline.kind, AmountKind::Delta);
    assert_eq!(headline.tone, SummaryTone::Gain);
}
