use crate::db::{Db, QueryBuilder, Tx};
use crate::errors::ApiError;
use crate::models::common::BulkCreateResponse;
use crate::models::csv_import::CsvRowError;
use crate::models::domestic_stock::{
    CreateDomesticStockRequest, DomesticStock, DomesticStockSearchQueryParams, DomesticStockSummary,
};
use crate::services::csv::pipeline;
use crate::services::csv::pipeline::{CsvImport, CsvParserConfig, CsvTable};
use crate::services::csv::util;
use crate::services::csv::util::{CsvRowView, RowNumber};
use crate::services::domain::bulk;
use crate::services::domain::bulk::{BulkColumn, RowLimit};
use crate::services::domain::facets::{FacetOrder, FacetSlot, FacetSpec, GroupField};
use crate::services::domain::search::{self, Search};
use crate::services::domain::search_filters;
use crate::services::domain::search_filters::{FilterField, SearchFilter};
use crate::services::domain::{Domain, WriteMode};
use shared::csv_kind_stats::CsvKind;
use shared::value::UserId;

/// 国内株式ドメイン
pub struct DomesticStockDomain;

const DOMESTIC_STOCK_HASH_PARTS: &[&str] = &[
    "trade_date::text",
    "settlement_date::text",
    "security_code",
    "security_name",
    "account",
    "shares::text",
    "asked_price::text",
    "proceeds::text",
    "purchase_price::text",
    "realized_profit_and_loss::text",
    "taxes::text",
    "realized_profit_and_loss_after_tax::text",
];

fn bulk_columns(items: &[CreateDomesticStockRequest], user_id: UserId) -> Vec<BulkColumn> {
    vec![
        BulkColumn::user_id(user_id, items.len()),
        BulkColumn::date("trade_date", items, |i| i.trade_date),
        BulkColumn::date("settlement_date", items, |i| i.settlement_date),
        BulkColumn::text("security_code", items, |i| i.security_code.as_str()),
        BulkColumn::text("security_name", items, |i| i.security_name.as_str()),
        BulkColumn::text("account", items, |i| i.account.as_str()),
        BulkColumn::numeric("shares", items, |i| i.shares),
        BulkColumn::numeric("asked_price", items, |i| i.asked_price),
        BulkColumn::numeric("proceeds", items, |i| i.proceeds),
        BulkColumn::numeric("purchase_price", items, |i| i.purchase_price),
        BulkColumn::numeric("realized_profit_and_loss", items, |i| {
            i.realized_profit_and_loss
        }),
        BulkColumn::numeric("taxes", items, |i| i.taxes),
        BulkColumn::numeric("realized_profit_and_loss_after_tax", items, |i| {
            i.realized_profit_and_loss_after_tax
        }),
    ]
}

impl Domain for DomesticStockDomain {
    const NAME: &'static str = "domestic_stock";
    const TABLE: &'static str = "domestic_stocks";
    const WRITE_MODE: WriteMode = WriteMode::Append;
}

impl CsvImport for DomesticStockDomain {
    type Row = CreateDomesticStockRequest;
    const KIND: CsvKind = CsvKind::DomesticStock;
    const CSV_CONFIG: CsvParserConfig = CsvParserConfig {
        exclude_row_fn: None,
        header_marker: None,
        restore_pre_header_heading: false,
    };

    fn transform_rows(table: &CsvTable) -> (Vec<Self::Row>, Vec<CsvRowError>) {
        pipeline::validate_csv_rows(table, transform_domestic_stock_row)
    }

    async fn write_rows(
        tx: &mut Tx,
        user_id: UserId,
        items: &[Self::Row],
        limit: RowLimit,
    ) -> Result<BulkCreateResponse, ApiError> {
        bulk::append::<Self, _>(
            tx,
            user_id,
            items,
            limit,
            self::bulk_columns(items, user_id),
            DOMESTIC_STOCK_HASH_PARTS,
        )
        .await
    }
}

impl search::TaxedTrade for DomesticStockDomain {
    const KIND: &'static str = "domestic_stock";
}

impl Search for DomesticStockDomain {
    type Data = DomesticStock;
    type Params = DomesticStockSearchQueryParams;
    type Summary = DomesticStockSummary;

    const FROM: &'static str = "taxed";
    const COLUMNS: &'static str = "id, user_id, trade_date, settlement_date, security_code, \
        security_name, account, shares, asked_price, proceeds, purchase_price, \
        realized_profit_and_loss, created_at";
    const ORDER_BY: &'static str = " ORDER BY trade_date DESC, id DESC";
    const DATE_COLUMN: Option<&'static str> = Some("trade_date");
    const FILTER_FIELDS: &'static [FilterField] = &[
        FilterField::Account,
        FilterField::SecurityCode,
        FilterField::SecurityName,
    ];
    const FACETS: &'static [FacetSpec] = &[
        FacetSpec::group(FacetSlot::Accounts, GroupField::Account, FacetOrder::Asc),
        FacetSpec::security(FacetSlot::Securities, "trade_date DESC, id DESC"),
        FacetSpec::group(
            FacetSlot::Years,
            GroupField::TradeDateYear,
            FacetOrder::Desc,
        ),
        FacetSpec::group(
            FacetSlot::YearMonths,
            GroupField::TradeDateYearMonth,
            FacetOrder::Desc,
        ),
    ];

    fn filter_value(
        params: &DomesticStockSearchQueryParams,
        field: FilterField,
    ) -> &Option<String> {
        match field {
            FilterField::Account => &params.account,
            FilterField::SecurityCode => &params.security_code,
            FilterField::SecurityName => &params.security_name,
            _ => &search_filters::NO_FIELD,
        }
    }

    fn rows_query(user_id: UserId, filter: &SearchFilter) -> QueryBuilder {
        search::trade_rows::<Self>(user_id, filter)
    }

    async fn fetch_summary(
        tx: &mut Tx,
        user_id: UserId,
        filter: &SearchFilter,
    ) -> Result<DomesticStockSummary, ApiError> {
        search::trade_summary::<Self>(tx, user_id, filter).await
    }
}

pub async fn bulk_create(
    pool: &Db,
    user_id: UserId,
    items: &[CreateDomesticStockRequest],
    limit: RowLimit,
) -> Result<BulkCreateResponse, ApiError> {
    bulk::create::<DomesticStockDomain>(pool, user_id, items, limit).await
}

fn transform_domestic_stock_row(
    row: &CsvRowView<'_>,
    row_num: RowNumber,
) -> Result<CreateDomesticStockRequest, CsvRowError> {
    let trade_date = util::parse_required_date(row, "約定日", row_num)?;
    let settlement_date = util::parse_required_date(row, "受渡日", row_num)?;
    let (account, realized_pnl, tax) =
        util::parse_account_pnl_with_taxes(row, "口座", "実現損益[円]", row_num)?;
    Ok(CreateDomesticStockRequest {
        trade_date,
        settlement_date,
        security_code: util::parse_required_security_code(row, "銘柄コード", row_num)?,
        security_name: util::parse_required_normalized_string(row, "銘柄名", 200, row_num)?,
        account,
        shares: util::parse_required_positive_number(row, "数量[株]", row_num)?,
        asked_price: util::parse_required_number(row, "売却/決済単価[円]", row_num)?,
        proceeds: util::parse_required_number(row, "売却/決済額[円]", row_num)?,
        purchase_price: util::parse_required_number(row, "平均取得価額[円]", row_num)?,
        realized_profit_and_loss: realized_pnl,
        taxes: tax.taxes,
        realized_profit_and_loss_after_tax: tax.realized_profit_and_loss_after_tax,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Bind;
    use crate::models::csv_import::CsvPreviewResponse;
    use crate::services::csv::pipeline::CsvImport;
    use rust_decimal::Decimal;
    use rust_decimal_macros::dec;
    use shared::csv_columns;
    use time::Date;
    use uuid::Uuid;

    const HEADER: &str = csv_columns::DOMESTIC_STOCK_HEADER;
    const BASIC_ROW: &str = "\"2026/02/09\",\"2026/02/12\",\"9902\",\"架空エネルギーホールディングス\",\"特定\",\"-\",\"売付\",\"100\",\"1,500.0\",\"150,000\",\"1,400.00\",\"10,000\"";

    #[test]
    fn test_bulk_columns_match_table() {
        let columns = bulk_columns(&[make_test_item()], UserId::default());
        bulk::assert_column_names(
            &columns,
            &[
                "user_id",
                "trade_date",
                "settlement_date",
                "security_code",
                "security_name",
                "account",
                "shares",
                "asked_price",
                "proceeds",
                "purchase_price",
                "realized_profit_and_loss",
                "taxes",
                "realized_profit_and_loss_after_tax",
            ],
        );
        assert_eq!(DOMESTIC_STOCK_HASH_PARTS.len(), columns.len() - 1);
    }
    const NISA_ROW: &str = "\"2026/02/09\",\"2026/02/12\",\"9911\",\"A B C D\",\"NISA\",\"-\",\"売付\",\"100\",\"1500.0\",\"150000\",\"1400.00\",\"10000\"";
    const MISSING_NAME_HEADER: &str = "約定日,受渡日,銘柄コード,口座,信用区分,取引,数量[株],売却/決済単価[円],売却/決済額[円],平均取得価額[円],実現損益[円]";
    const MISSING_NAME_ROW: &str = "\"2026/02/09\",\"2026/02/12\",\"9902\",\"特定\",\"-\",\"売付\",\"100\",\"1,500.0\",\"150,000\",\"1,400.00\",\"10,000\"";
    const INVALID_PNL_ROW: &str = "\"2026/02/09\",\"2026/02/12\",\"9902\",\"架空エネルギー\",\"特定\",\"-\",\"売付\",\"100\",\"1500.0\",\"150000\",\"1400.00\",\"N/A\"";
    const ZERO_SHARES_ROW: &str = "\"2026/02/09\",\"2026/02/12\",\"9902\",\"架空エネルギー\",\"特定\",\"-\",\"売付\",\"0\",\"1500.0\",\"150000\",\"1400.00\",\"10000\"";
    const NEGATIVE_SHARES_ROW: &str = "\"2026/02/09\",\"2026/02/12\",\"9902\",\"架空エネルギー\",\"特定\",\"-\",\"売付\",\"-5\",\"1500.0\",\"150000\",\"1400.00\",\"10000\"";

    fn preview_with_header(
        header: &str,
        row: &str,
    ) -> CsvPreviewResponse<CreateDomesticStockRequest> {
        DomesticStockDomain::preview_csv(format!("{header}\n{row}").as_bytes()).unwrap()
    }

    fn assert_preview_ok(row: &str) -> CsvPreviewResponse<CreateDomesticStockRequest> {
        let preview = preview_with_header(HEADER, row);

        assert_eq!(
            (
                preview.total_rows,
                preview.valid_rows,
                preview.rows.len(),
                preview.errors.is_empty(),
            ),
            (1, 1, 1, true),
            "unexpected errors: {:?}",
            preview.errors
        );

        preview
    }

    fn assert_preview_error(header: &str, row: &str, expected_message: &str) {
        let preview = preview_with_header(header, row);

        assert_eq!(
            (
                preview.total_rows,
                preview.valid_rows,
                preview.errors.len(),
                preview
                    .errors
                    .first()
                    .is_some_and(|error| error.message.contains(expected_message)),
            ),
            (1, 0, 1, true)
        );
    }

    #[test]
    fn unquoted_thousands_separator_rejects_only_the_shifted_row() {
        let loss = "2026/03/02,2026/03/04,9904,架空株,特定,-,売付,100,1500,\"150,000\",1600,-10000";
        let shifted = loss.replace("\"150,000\"", "150,000");
        let preview = preview_with_header(HEADER, &format!("{loss},, \n{shifted}\n{BASIC_ROW}"));
        assert_eq!((preview.total_rows, preview.valid_rows), (3, 2));
        assert_eq!(preview.errors.len(), 1);
        assert_eq!(preview.errors[0].row, 2);
        let row = &preview.rows[0];
        assert_eq!(row.proceeds, dec!(150000));
        assert_eq!(row.realized_profit_and_loss, dec!(-10000));
        assert_eq!(row.taxes, dec!(0));
    }

    #[test]
    fn missing_proceeds_rejects_only_the_shifted_row() {
        let loss =
            "2026/10/06,2026/10/08,9902,架空製作所,旧NISA,-,売付,200,480.5,96100,500.25,-3950,200";
        let shifted = loss.replace(",96100", "");
        let preview = preview_with_header(
            &format!("{HEADER},手数料"),
            &format!("{BASIC_ROW},\n{loss}\n{shifted}"),
        );
        assert_eq!(preview.valid_rows, 2);
        assert_eq!(preview.errors.len(), 1);
        assert_eq!(preview.errors[0].row, 3);
        assert!(preview.errors[0].message.contains("列数"));
        assert_eq!(preview.rows[1].realized_profit_and_loss, dec!(-3950));
    }

    #[test]
    fn preview_preserves_both_occurrences_with_the_same_normalized_values() {
        let row = "2026/03/02,2026/03/04,9904,架空株,特定,-,売付,100,1500,150000,1490,1000";
        let other =
            "2026-3-2,2026/3/4,9904,架 空 株,特定,-,売付,\"100.0\",1500,\"150,000\",1490,1000";
        let preview = preview_with_header(HEADER, &format!("{row}\n{other}"));
        assert_eq!(preview.valid_rows, 2);
        let rows = serde_json::to_value(preview.rows).unwrap();
        assert_eq!(rows[0], rows[1]);
    }

    #[test]
    fn test_preview_csv() {
        assert_eq!(
            assert_preview_ok(BASIC_ROW).rows[0].security_name,
            "架空エネルギーホールディングス"
        );

        let preview = assert_preview_ok(NISA_ROW);
        assert_eq!(
            (
                preview.rows[0].security_name.as_str(),
                preview.rows[0].taxes,
                preview.rows[0].realized_profit_and_loss_after_tax,
            ),
            ("ABCD", dec!(0), dec!(10000))
        );

        for (header, row, expected_message) in [
            (MISSING_NAME_HEADER, MISSING_NAME_ROW, "銘柄名"),
            (HEADER, INVALID_PNL_ROW, "実現損益[円]"),
            // 数量が 0 以下は DB の CHECK 制約に当たるため行エラーにする
            (HEADER, ZERO_SHARES_ROW, "0より大きい値"),
            (HEADER, NEGATIVE_SHARES_ROW, "0より大きい値"),
        ] {
            assert_preview_error(header, row, expected_message);
        }

        assert!(matches!(
            DomesticStockDomain::preview_csv(b""),
            Err(ApiError::Csv(_))
        ));
    }

    #[test]
    fn test_preview_csv_security_code_whitespace_and_symbols() {
        // 前後の空白は trim してから検証する
        let preview = assert_preview_ok(&BASIC_ROW.replace("\"9902\"", "\" 9904 \""));
        assert_eq!(preview.rows[0].security_code.as_str(), "9904");

        // 記号入りの銘柄コードは行エラー(newtype 化後の仕様)
        assert_preview_error(
            HEADER,
            &BASIC_ROW.replace("\"9902\"", "\"9904-1\""),
            csv_columns::SECURITY_CODE,
        );
    }

    fn make_test_item() -> CreateDomesticStockRequest {
        CreateDomesticStockRequest {
            trade_date: Date::from_calendar_date(2026, time::Month::try_from(2).unwrap(), 12)
                .unwrap(),
            settlement_date: Date::from_calendar_date(2026, time::Month::try_from(2).unwrap(), 16)
                .unwrap(),
            security_code: "9913".parse().unwrap(),
            security_name: "架空電力西".to_string(),
            account: "特定".parse().unwrap(),
            shares: dec!(100),
            asked_price: dec!(1880),
            proceeds: dec!(188000),
            purchase_price: dec!(1770),
            realized_profit_and_loss: dec!(11000),
            taxes: dec!(2234),
            realized_profit_and_loss_after_tax: dec!(8766),
        }
    }

    #[tokio::test]
    #[ignore = "requires Docker"]
    async fn test_bulk_create_reupload_deduplication() {
        let (pool, _node) = crate::test_db::start_test_pool().await;

        let user_id = UserId::from(Uuid::new_v4());
        crate::db::query(
            "INSERT INTO users (id, google_id, email) VALUES ($1, $2, $3)",
            vec![
                Bind::from(user_id),
                Bind::from(format!("test_google_{user_id}")),
                Bind::from(format!("test_{user_id}@example.com")),
            ],
        )
        .execute(&pool)
        .await
        .unwrap();

        let items = vec![make_test_item(); 5];

        let first = bulk_create(&pool, user_id, &items, RowLimit::new(i64::MAX))
            .await
            .unwrap();
        assert_eq!((first.inserted, first.skipped), (5, 0));

        let second = bulk_create(&pool, user_id, &items, RowLimit::new(i64::MAX))
            .await
            .unwrap();
        assert_eq!((second.inserted, second.skipped), (0, 5));
    }

    fn make_summary_item(
        trade_date: Date,
        account: &str,
        security_code: &str,
        realized_profit_and_loss: Decimal,
    ) -> CreateDomesticStockRequest {
        CreateDomesticStockRequest {
            trade_date,
            settlement_date: trade_date,
            security_code: security_code.parse().unwrap(),
            security_name: "テスト株式会社".to_string(),
            account: account.parse().unwrap(),
            shares: dec!(100),
            asked_price: dec!(1000),
            proceeds: dec!(100000),
            purchase_price: dec!(900),
            realized_profit_and_loss,
            taxes: dec!(0),
            realized_profit_and_loss_after_tax: realized_profit_and_loss,
        }
    }

    #[tokio::test]
    #[ignore = "requires Docker"]
    async fn test_search_summary_matches_frontend_daily_tax_calculation() {
        let (pool, _node) = crate::test_db::start_test_pool().await;

        let user_id = UserId::from(Uuid::new_v4());
        crate::db::query(
            "INSERT INTO users (id, google_id, email) VALUES ($1, $2, $3)",
            vec![
                Bind::from(user_id),
                Bind::from(format!("test_google_{user_id}")),
                Bind::from(format!("test_{user_id}@example.com")),
            ],
        )
        .execute(&pool)
        .await
        .unwrap();

        let day1 = Date::from_calendar_date(2026, time::Month::try_from(2).unwrap(), 10).unwrap();
        let day2 = Date::from_calendar_date(2026, time::Month::try_from(2).unwrap(), 11).unwrap();
        let day3 = Date::from_calendar_date(2026, time::Month::try_from(2).unwrap(), 12).unwrap();

        let items = vec![
            make_summary_item(day1, "特定", "9902", dec!(10000)),
            make_summary_item(day1, "特定", "9902", dec!(5000)),
            make_summary_item(day1, "NISA", "9911", dec!(2000)),
            make_summary_item(day2, "特定", "9902", dec!(-3000)),
            make_summary_item(day3, "特定", "9903", dec!(1)),
        ];
        bulk_create(&pool, user_id, &items, RowLimit::new(i64::MAX))
            .await
            .unwrap();

        let mut all_params = DomesticStockSearchQueryParams::default();
        all_params.search.include_summary = Some(true);
        let all = search::search::<DomesticStockDomain>(&pool, user_id, all_params)
            .await
            .unwrap();
        let all_summary = all.summary.clone().expect("summary");
        let expected_all = shared::summary::domestic_total(&all.data);
        assert_eq!(all_summary, expected_all);
        assert_eq!(all_summary.total_realized_profit_and_loss, dec!(14001));
        assert_eq!(all_summary.total_taxes, dec!(2438));
        assert_eq!(
            all_summary.total_realized_profit_and_loss_after_tax,
            dec!(11563)
        );

        let mut filtered = DomesticStockSearchQueryParams::default();
        filtered.search.include_summary = Some(true);
        filtered.security_code = Some("9903".to_string());
        let filtered = search::search::<DomesticStockDomain>(&pool, user_id, filtered)
            .await
            .unwrap();
        let filtered_summary = filtered.summary.clone().expect("summary");
        assert_eq!(
            filtered_summary,
            shared::summary::domestic_total(&filtered.data)
        );
        assert_eq!(filtered_summary.total_realized_profit_and_loss, dec!(1));
        assert_eq!(filtered_summary.total_taxes, dec!(1));

        let mut empty = DomesticStockSearchQueryParams::default();
        empty.search.include_summary = Some(true);
        empty.search.q = Some("存在しない銘柄".to_string());
        let empty = search::search::<DomesticStockDomain>(&pool, user_id, empty)
            .await
            .unwrap();
        let empty_summary = empty.summary.clone().expect("summary");
        assert_eq!(empty_summary, shared::summary::domestic_total(&empty.data));
        assert_eq!(empty_summary, DomesticStockSummary::default());
    }
}
