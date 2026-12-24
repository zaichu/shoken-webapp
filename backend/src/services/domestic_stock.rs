use crate::db::{Bind, Db, Tx};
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
use crate::services::domain::bulk::RowLimit;
use crate::services::domain::facets::{FacetOrder, FacetSlot, FacetSpec, GroupField};
use crate::services::domain::search::Search;
use crate::services::domain::search_filters;
use crate::services::domain::search_filters::{FilterField, SearchFilter};
use crate::services::domain::{Domain, WriteMode};
use rust_decimal::Decimal;
use shared::summary::domestic_totals_from_daily_buckets;
use shared::tax::SPECIFIC_ACCOUNT_KEYWORD;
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
fn bulk_entries(items: &[CreateDomesticStockRequest], user_id: UserId) -> Vec<bulk::BulkBind> {
    let user_ids = bulk::user_ids_for_bulk_insert(user_id, items.len());
    let trade_dates: Vec<time::Date> = items.iter().map(|i| i.trade_date).collect();
    let settlement_dates: Vec<time::Date> = items.iter().map(|i| i.settlement_date).collect();
    let security_codes: Vec<String> = items
        .iter()
        .map(|i| i.security_code.as_str().to_owned())
        .collect();
    let security_names: Vec<String> = items.iter().map(|i| i.security_name.clone()).collect();
    let accounts: Vec<String> = items
        .iter()
        .map(|i| i.account.as_str().to_owned())
        .collect();
    let shares: Vec<Decimal> = items.iter().map(|i| i.shares).collect();
    let asked_prices: Vec<Decimal> = items.iter().map(|i| i.asked_price).collect();
    let proceeds: Vec<Decimal> = items.iter().map(|i| i.proceeds).collect();
    let purchase_prices: Vec<Decimal> = items.iter().map(|i| i.purchase_price).collect();
    let realized_pls: Vec<Decimal> = items.iter().map(|i| i.realized_profit_and_loss).collect();
    let taxes: Vec<Decimal> = items.iter().map(|i| i.taxes).collect();
    let realized_pls_after_tax: Vec<Decimal> = items
        .iter()
        .map(|i| i.realized_profit_and_loss_after_tax)
        .collect();
    vec![
        bulk::BulkBind {
            name: "user_id",
            sql_type: "uuid",
            bind: Bind::from(user_ids),
        },
        bulk::BulkBind {
            name: "trade_date",
            sql_type: "date",
            bind: Bind::from(trade_dates),
        },
        bulk::BulkBind {
            name: "settlement_date",
            sql_type: "date",
            bind: Bind::from(settlement_dates),
        },
        bulk::BulkBind {
            name: "security_code",
            sql_type: "text",
            bind: Bind::from(security_codes),
        },
        bulk::BulkBind {
            name: "security_name",
            sql_type: "text",
            bind: Bind::from(security_names),
        },
        bulk::BulkBind {
            name: "account",
            sql_type: "text",
            bind: Bind::from(accounts),
        },
        bulk::BulkBind {
            name: "shares",
            sql_type: "numeric",
            bind: Bind::decimal_vec(shares),
        },
        bulk::BulkBind {
            name: "asked_price",
            sql_type: "numeric",
            bind: Bind::decimal_vec(asked_prices),
        },
        bulk::BulkBind {
            name: "proceeds",
            sql_type: "numeric",
            bind: Bind::decimal_vec(proceeds),
        },
        bulk::BulkBind {
            name: "purchase_price",
            sql_type: "numeric",
            bind: Bind::decimal_vec(purchase_prices),
        },
        bulk::BulkBind {
            name: "realized_profit_and_loss",
            sql_type: "numeric",
            bind: Bind::decimal_vec(realized_pls),
        },
        bulk::BulkBind {
            name: "taxes",
            sql_type: "numeric",
            bind: Bind::decimal_vec(taxes),
        },
        bulk::BulkBind {
            name: "realized_profit_and_loss_after_tax",
            sql_type: "numeric",
            bind: Bind::decimal_vec(realized_pls_after_tax),
        },
    ]
}

impl Domain for DomesticStockDomain {
    const NAME: &'static str = "domestic_stock";
    const TABLE: &'static str = "domestic_stocks";
    const WRITE_MODE: WriteMode = WriteMode::Append;
}

impl CsvImport for DomesticStockDomain {
    type Row = CreateDomesticStockRequest;
    const CSV_CONFIG: CsvParserConfig = CsvParserConfig {
        exclude_row_fn: None,
        header_marker: None,
        restore_pre_header_heading: false,
    };

    fn transform_rows(table: &CsvTable) -> (Vec<Self::Row>, Vec<CsvRowError>) {
        pipeline::validate_csv_rows(table, transform_domestic_stock_row)
    }

    async fn bulk_create(
        pool: &Db,
        user_id: UserId,
        items: &[Self::Row],
        limit: RowLimit,
    ) -> Result<BulkCreateResponse, ApiError> {
        bulk_create(pool, user_id, items, limit).await
    }
}

struct DailyBucket {
    specific_total: Decimal,
    nisa_total: Decimal,
}

impl crate::db::FromRow for DailyBucket {
    fn from_row(row: &crate::db::Row) -> Result<Self, crate::db::DbError> {
        Ok(Self {
            specific_total: row.try_get::<_, crate::db::Numeric>("specific_total")?.0,
            nisa_total: row.try_get::<_, crate::db::Numeric>("nisa_total")?.0,
        })
    }
}

impl Search for DomesticStockDomain {
    type Data = DomesticStock;
    type Params = DomesticStockSearchQueryParams;
    type Summary = DomesticStockSummary;

    const COLUMNS: &'static str = "id, user_id, trade_date, settlement_date, security_code, \
        security_name, account, shares, asked_price, proceeds, purchase_price, \
        realized_profit_and_loss, taxes, realized_profit_and_loss_after_tax, created_at";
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

    /// 検索条件全体の summary を算出する。
    ///
    /// trade_date ごとに特定口座（account に「特定」を含む）と NISA 等口座の実現損益を分離し、
    /// 特定口座合計がプラスの時だけ `floor(合計 * 税率)` を日次税額として計算したうえで、
    /// 日次結果を合計する。口座区分の判定は shared::tax の正準定数を使う。
    async fn fetch_summary(
        tx: &mut Tx,
        user_id: UserId,
        filter: &SearchFilter,
    ) -> Result<DomesticStockSummary, ApiError> {
        let mut qb = Self::filtered_query(
            "WITH filtered AS (SELECT trade_date, account, realized_profit_and_loss FROM domestic_stocks",
            user_id,
            filter,
        );
        qb.push("), daily AS (SELECT trade_date, COALESCE(SUM(realized_profit_and_loss) FILTER (WHERE POSITION(")
            .push_bind(SPECIFIC_ACCOUNT_KEYWORD)
            .push(" IN account) > 0), 0) AS specific_total, COALESCE(SUM(realized_profit_and_loss) FILTER (WHERE POSITION(")
            .push_bind(SPECIFIC_ACCOUNT_KEYWORD)
            .push(
                " IN account) = 0), 0) AS nisa_total FROM filtered GROUP BY trade_date) \
                 SELECT specific_total, nisa_total FROM daily",
            );
        let rows = qb
            .build_query_as::<DailyBucket>()
            .fetch_all(&mut *tx)
            .await?;
        Ok(domestic_totals_from_daily_buckets(
            rows.into_iter()
                .map(|row| (row.specific_total, row.nisa_total)),
        ))
    }
}

/// 国内株式取引を一括追加（全件挿入）
/// 同一内容の行が複数ある場合も全件保存する。
///
/// 再アップロード防止:
///   content_hash + グローバル occurrence_index（user_id + content_hash 単位の通し番号）により
///   DB に既存の行と同一内容・同一順序の行はスキップされる。
///   対象: 累積CSV（既存分を含む再アップロード）および増分CSV（新規分を追加したアップロード）。
///
/// 注意:
///   純増分CSV（新規分のみ）で既存行と同一ハッシュの行が含まれる場合は
///   batch_index <= existing_count でスキップされる。
///   この挙動を避けるには外部キー（取引ID等）による識別が別途必要。
pub async fn bulk_create(
    pool: &Db,
    user_id: UserId,
    items: &[CreateDomesticStockRequest],
    limit: RowLimit,
) -> Result<BulkCreateResponse, ApiError> {
    let entries = bulk_entries(items, user_id);
    let columns_sql = bulk::bulk_columns_sql(&entries);
    let unnest_sql = bulk::unnest_params_sql(&entries);
    let user_param = bulk::scalar_user_param_sql(entries.len());
    let mut binds = bulk::bulk_binds(entries);
    binds.push(Bind::from(user_id));

    // content_hash は PostgreSQL md5 関数で算出（migration backfill と同一実装）
    // batch_occurrence_index はバッチ内での content_hash 別の連番（WITH ORDINALITY で入力順保持）
    // db_counts は既存 DB の (user_id, content_hash) 単位の件数（他ユーザーに引っ張られない）
    // batch_occurrence_index > existing_count の行のみ挿入し、ON CONFLICT で冪等性を保証
    bulk::bulk_insert::<DomesticStockDomain, _>(
        pool,
        user_id,
        items,
        limit,
        crate::db::query(
            bulk::dedup_insert_sql(
                "domestic_stocks",
                &columns_sql,
                &bulk::content_hash_expr(DOMESTIC_STOCK_HASH_PARTS),
                &unnest_sql,
                &user_param,
            ),
            binds,
        ),
    )
    .await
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
    use crate::models::csv_import::CsvPreviewResponse;
    use crate::services::csv::pipeline::CsvImport;
    use crate::services::domain::search;
    use rust_decimal_macros::dec;
    use shared::csv_columns;
    use time::Date;
    use uuid::Uuid;

    const HEADER: &str = csv_columns::DOMESTIC_STOCK_HEADER;
    const BASIC_ROW: &str = "\"2026/02/09\",\"2026/02/12\",\"9902\",\"架空エネルギーホールディングス\",\"特定\",\"-\",\"売付\",\"100\",\"1,500.0\",\"150,000\",\"1,400.00\",\"10,000\"";

    #[test]
    fn test_bulk_entries_match_columns() {
        let entries = bulk_entries(&[make_test_item()], UserId::default());
        bulk::assert_entries_match_names_and_types(
            &entries,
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
        assert_eq!(DOMESTIC_STOCK_HASH_PARTS.len(), entries.len() - 1);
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

        // day1: 特定 +10000/+5000、NISA +2000。特定合計は日次で課税される
        // day2: 特定 -3000（日をまたぐ損失。全体合算ではなく日次で非課税）
        // day3: 特定 +1（端数で税額0になる境界）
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
        assert_eq!(all_summary.total_taxes, dec!(3047));
        assert_eq!(
            all_summary.total_realized_profit_and_loss_after_tax,
            dec!(10954)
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
        assert_eq!(filtered_summary.total_taxes, dec!(0));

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
