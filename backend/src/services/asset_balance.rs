use crate::db::{Db, QueryBuilder, Tx};
use crate::errors::ApiError;
use crate::models::asset_balance::{
    AssetBalance, AssetBalanceSearchQueryParams, AssetBalanceSummary, CreateAssetBalanceRequest,
};
use crate::models::common::BulkCreateResponse;
use crate::models::csv_import::CsvRowError;
use crate::services::csv::account_blocks::{self, RowKind};
use crate::services::csv::pipeline::{self, CsvImport, CsvParserConfig, CsvTable};
use crate::services::csv::util;
use crate::services::csv::util::{CsvRowView, RowNumber};
use crate::services::domain::bulk;
use crate::services::domain::bulk::{BulkColumn, RowLimit};
use crate::services::domain::facets::{FacetSlot, FacetSpec};
use crate::services::domain::search::Search;
use crate::services::domain::search_filters::{self, FilterField, SearchFilter};
use crate::services::domain::{Domain, WriteMode};
use shared::csv_columns;
use shared::csv_kind_stats::CsvKind;
use shared::value::{Account, SecurityCode, UserId};

/// 資産残高（保有銘柄）ドメイン
pub struct AssetBalanceDomain;

fn split_security_code_filter(raw: Option<&str>) -> Option<Vec<String>> {
    let raw = raw?;
    let mut codes: Vec<String> = raw
        .split(',')
        .map(str::trim)
        .filter(|code| !code.is_empty())
        .map(str::to_owned)
        .collect();
    if codes.is_empty() {
        return None;
    }
    codes.sort();
    codes.dedup();
    Some(codes)
}

impl Domain for AssetBalanceDomain {
    const NAME: &'static str = "asset_balance";
    const TABLE: &'static str = "asset_balances";
    const WRITE_MODE: WriteMode = WriteMode::Replace;
}

fn bulk_columns(items: &[CreateAssetBalanceRequest], user_id: UserId) -> Vec<BulkColumn> {
    vec![
        BulkColumn::user_id(user_id, items.len()),
        BulkColumn::text("security_code", items, |i| i.security_code.as_str()),
        BulkColumn::text("security_name", items, |i| i.security_name.as_str()),
        BulkColumn::numeric("shares", items, |i| i.shares),
        BulkColumn::numeric("average_purchase_price", items, |i| {
            i.average_purchase_price
        }),
        BulkColumn::numeric("total_purchase_amount", items, |i| i.total_purchase_amount),
        BulkColumn::numeric("csv_current_price", items, |i| i.current_price),
        BulkColumn::numeric("csv_daily_change", items, |i| i.daily_change),
        BulkColumn::text("account", items, |i| i.account.as_str()),
        BulkColumn::optional_date("balance_as_of", items, |i| i.balance_as_of),
    ]
}

impl CsvImport for AssetBalanceDomain {
    type Row = CreateAssetBalanceRequest;
    const KIND: CsvKind = CsvKind::AssetBalance;
    const CSV_CONFIG: CsvParserConfig = CsvParserConfig {
        exclude_row_fn: None,
        // 前置き行数は口座数で変わるため、「銘柄コード」で始まる見出し行を探す。
        // 「■口座名」見出し・「口座合計」区切り・口座ごとの見出し繰り返しも
        // 口座判定の材料になるため、パースでは除かず transform_rows で処理する
        header_marker: Some(csv_columns::SECURITY_CODE),
        restore_pre_header_heading: true,
    };

    fn transform_rows(table: &CsvTable) -> (Vec<Self::Row>, Vec<CsvRowError>) {
        if let Some(error) = table.duplicate_header_error(
            [
                csv_columns::SECURITY_CODE,
                csv_columns::SECURITY_NAME,
                "保有数量［株］",
                "平均取得価額［円］",
                "取得総額［円］",
                "現在値［円］",
                "現在値（前日比）［円］",
                "時価評価額［円］",
                "評価損益［％］",
            ]
            .into_iter()
            .chain(util::BALANCE_DATES.iter().copied()),
        ) {
            return (Vec::new(), vec![error]);
        }
        let rows: Vec<CsvRowView<'_>> = table.rows().collect();
        let accounts = account_blocks::assign_row_accounts(&rows);
        convert_holding_rows(&rows, &accounts)
    }

    async fn write_rows(
        tx: &mut Tx,
        user_id: UserId,
        items: &[Self::Row],
        limit: RowLimit,
    ) -> Result<BulkCreateResponse, ApiError> {
        let columns = self::bulk_columns(items, user_id);
        let columns_sql = bulk::columns_sql(&columns);
        let unnest_sql = bulk::unnest_params_sql(&columns);
        let binds = bulk::binds(columns);

        bulk::bulk_replace::<Self>(
            tx,
            user_id,
            items.len(),
            limit,
            crate::db::query(
                format!(
                    "INSERT INTO asset_balances ({columns_sql}) SELECT * FROM UNNEST({unnest_sql})"
                ),
                binds,
            ),
        )
        .await
    }

    fn ensure_importable(items: &[Self::Row], errors: &[CsvRowError]) -> Result<(), ApiError> {
        pipeline::ensure_full_replace_importable(items, errors, "保有銘柄")
    }
}

fn summary_sql() -> String {
    let priced = shared::price::available_sql("current_price");
    let daily = format!("{priced} AND (price_as_of IS NULL OR prev_close IS NOT NULL)");
    let market = shared::price::STOCK_MARKET_YEN_SQL;
    format!("SELECT COALESCE(SUM({market}) FILTER (WHERE {priced}), 0) AS total_market_value,
     SUM(ROUND({market} - total_purchase_amount)) FILTER (WHERE {priced}) AS total_profit_loss,
     COALESCE(SUM(total_purchase_amount), 0) AS total_purchase_amount,
     COALESCE(SUM(daily_change * shares) FILTER (WHERE {daily}), 0) AS total_daily_change,
     COUNT(*) FILTER (WHERE {daily}) AS daily_change_count,
     COALESCE(SUM(total_purchase_amount) FILTER (WHERE {priced}), 0) AS priced_purchase_amount,
     COALESCE(BOOL_OR(price_as_of IS NOT NULL AND prev_close IS NULL), false) AS has_missing_daily_change
     FROM asset_balances_view")
}

impl Search for AssetBalanceDomain {
    type Data = AssetBalance;
    type Params = AssetBalanceSearchQueryParams;
    type Summary = AssetBalanceSummary;

    const COLUMNS: &'static str = "id, user_id, security_code, security_name, account, shares, \
        average_purchase_price, total_purchase_amount, current_price, \
        daily_change, price_as_of, prev_close, created_at";
    const FROM: &'static str = "asset_balances_view";
    const ORDER_BY: &'static str = " ORDER BY security_code ASC, id ASC";
    /// asset_balances には snapshot 日付がないため、date 系パラメータは解釈しない
    const DATE_COLUMN: Option<&'static str> = None;
    const FILTER_FIELDS: &'static [FilterField] = &[
        FilterField::SecurityCode,
        FilterField::SecurityName,
        FilterField::Account,
    ];
    // 口座の group facet は追加しない。旧行は account が NULL で FacetOption
    // (String 非NULL)に乗せられず、現状 facet を参照する画面もないため
    const FACETS: &'static [FacetSpec] = &[FacetSpec::security(FacetSlot::Securities, "id")];

    fn filter_value(params: &AssetBalanceSearchQueryParams, field: FilterField) -> &Option<String> {
        match field {
            FilterField::SecurityCode => &params.security_code,
            FilterField::SecurityName => &params.security_name,
            FilterField::Account => &params.account,
            _ => &search_filters::NO_FIELD,
        }
    }

    fn push_filters(qb: &mut QueryBuilder, user_id: UserId, filter: &SearchFilter) {
        qb.push(" WHERE user_id = ").push_bind(user_id);
        if let Some(codes) =
            split_security_code_filter(filter.value(FilterField::SecurityCode).as_deref())
        {
            if codes.len() == 1 {
                qb.push(" AND security_code = ")
                    .push_bind(codes.into_iter().next().unwrap_or_default());
            } else {
                qb.push(" AND security_code = ANY(")
                    .push_bind(codes)
                    .push(")");
            }
        }
        for field in [FilterField::SecurityName, FilterField::Account] {
            if let Some(value) = filter.value(field) {
                qb.push(format!(" AND {} = ", field.column()))
                    .push_bind(value.clone());
            }
        }
        let token_columns: Vec<&'static str> = Self::FILTER_FIELDS
            .iter()
            .map(|field| field.column())
            .collect();
        search_filters::push_token_ilike_filters(qb, &filter.tokens, &token_columns);
    }

    /// 検索条件全体の summary を算出する（ページ内だけでなく検索条件全体の合計）
    async fn fetch_summary(
        tx: &mut Tx,
        user_id: UserId,
        filter: &SearchFilter,
    ) -> Result<AssetBalanceSummary, ApiError> {
        Ok(Self::filtered_query(summary_sql(), user_id, filter)
            .build_query_as::<AssetBalanceSummary>()
            .fetch_one(&mut *tx)
            .await?)
    }
}

/// 保有銘柄を一括登録（既存データを全削除してから挿入）
pub async fn bulk_create(
    pool: &Db,
    user_id: UserId,
    items: &[CreateAssetBalanceRequest],
    limit: RowLimit,
) -> Result<BulkCreateResponse, ApiError> {
    bulk::create::<AssetBalanceDomain>(pool, user_id, items, limit).await
}

/// 保有行だけを変換する。行番号は表全体での位置を通す
fn convert_holding_rows(
    rows: &[CsvRowView<'_>],
    accounts: &[Option<Account>],
) -> (Vec<CreateAssetBalanceRequest>, Vec<CsvRowError>) {
    let mut items = Vec::new();
    let mut errors = Vec::new();
    for (index, (row, account)) in rows.iter().zip(accounts).enumerate() {
        let row_num = RowNumber::new(index + 1);
        match account_blocks::classify_row(row) {
            RowKind::Structural if !row.matches_header() => {
                errors.push(util::header_mismatch_error(row_num));
                break;
            }
            RowKind::Holding => {}
            _ => continue,
        }
        let Some(account) = account.clone() else {
            errors.push(CsvRowError {
                row: row_num.get(),
                message: "口座が特定できません（口座合計・■口座名が必要です）".to_string(),
            });
            continue;
        };
        match transform_asset_balance_row(row, row_num, account) {
            Ok(item) => items.push(item),
            Err(error) => errors.push(error),
        }
    }
    (items, errors)
}

fn holding_security_code(
    row: &CsvRowView<'_>,
    row_num: RowNumber,
) -> Result<SecurityCode, CsvRowError> {
    let code_raw = row.cell(csv_columns::SECURITY_CODE).replace('"', "");
    SecurityCode::try_from(code_raw).map_err(|e| CsvRowError {
        row: row_num.get(),
        message: format!("{}: {e}", csv_columns::SECURITY_CODE),
    })
}

fn transform_asset_balance_row(
    row: &CsvRowView<'_>,
    row_num: RowNumber,
    account: Account,
) -> Result<CreateAssetBalanceRequest, CsvRowError> {
    row.validate_width(row_num)?;
    // 必須の数値を先に検証し、銘柄コードが空でも不正な行はエラーとして報告する
    let shares = util::parse_required_strict_number(row, "保有数量［株］", row_num)?;
    let average_purchase_price =
        util::parse_required_strict_number(row, "平均取得価額［円］", row_num)?;
    let total_purchase_amount = util::parse_required_strict_number(row, "取得総額［円］", row_num)?;
    let current_price = util::parse_required_strict_number(row, "現在値［円］", row_num)?;
    let market_value = util::parse_required_strict_number(row, "時価評価額［円］", row_num)?;

    Ok(CreateAssetBalanceRequest {
        security_code: holding_security_code(row, row_num)?,
        account,
        security_name: util::parse_optional_normalized_string(
            row,
            csv_columns::SECURITY_NAME,
            200,
            row_num,
        )?,
        shares,
        average_purchase_price,
        total_purchase_amount,
        current_price,
        daily_change: util::parse_optional_number(row, "現在値（前日比）［円］", row_num)?,
        market_value,
        profit_loss_rate: util::parse_optional_number(row, "評価損益［％］", row_num)?,
        balance_as_of: util::optional_date(row, util::BALANCE_DATES, row_num)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::csv::account_blocks::{self, RowKind};
    use crate::services::csv::pipeline::CsvImport;
    use rust_decimal::Decimal;
    use rust_decimal_macros::dec;

    type ExpectedRow<'a> = (&'a str, Decimal, Decimal, Decimal, Decimal, Decimal);

    const HEADER: &str = csv_columns::ASSET_BALANCE_HEADER;

    #[test]
    fn only_duplicate_columns_used_for_holdings_block_preview() {
        for (extra, valid) in [("執行中[株]", 1), ("現在値[円]", 0), ("銘柄名", 0)] {
            let csv = format!("■特定口座\n{HEADER},{extra}\n{TEST_ROW_1},1");
            let preview = AssetBalanceDomain::preview_csv(csv.as_bytes()).unwrap();
            assert_eq!(preview.valid_rows, valid, "{extra}");
            assert_eq!(preview.errors.len(), 1 - valid, "{extra}");
        }
    }

    #[test]
    fn renamed_repeated_header_stops_preview_before_the_next_holding() {
        let renamed = HEADER.replace("執行中", "注文中");
        let csv = self::make_asset_balance_csv(&[TEST_ROW_1, "■一般口座", &renamed, TEST_ROW_2]);
        let preview = AssetBalanceDomain::preview_csv(csv.as_bytes()).unwrap();
        assert_eq!(preview.errors.len(), 1);
        assert_eq!(preview.errors[0].row, 4);
        assert_eq!(preview.valid_rows, 1);
        assert_eq!(preview.rows[0].security_code.as_str(), "9931");
    }

    #[test]
    fn extra_values_block_replacement_only_on_holdings() {
        let csv = make_asset_balance_csv(&[
            TEST_ROW_1,
            &format!("{TEST_ROW_2},,1"),
            &format!("{ACCOUNT_SUMMARY_ROW},1"),
        ]);
        let preview = AssetBalanceDomain::preview_csv(csv.as_bytes()).unwrap();
        assert_eq!(preview.valid_rows, 1);
        assert_eq!(preview.errors.len(), 1);
        assert_eq!(preview.errors[0].row, 3);
        assert!(AssetBalanceDomain::ensure_importable(&preview.rows, &preview.errors).is_err());
    }

    #[test]
    fn test_bulk_columns_match_table() {
        let item = CreateAssetBalanceRequest {
            security_code: "9931".parse().unwrap(),
            security_name: "テスト株式会社".to_string(),
            account: "特定".parse().unwrap(),
            shares: rust_decimal_macros::dec!(100),
            average_purchase_price: rust_decimal_macros::dec!(100),
            total_purchase_amount: rust_decimal_macros::dec!(1000),
            current_price: rust_decimal_macros::dec!(110),
            daily_change: rust_decimal_macros::dec!(1),
            market_value: rust_decimal_macros::dec!(1100),
            profit_loss_rate: rust_decimal_macros::dec!(10),
            balance_as_of: None,
        };
        let columns = bulk_columns(std::slice::from_ref(&item), UserId::default());
        bulk::assert_column_names(
            &columns,
            &[
                "user_id",
                "security_code",
                "security_name",
                "shares",
                "average_purchase_price",
                "total_purchase_amount",
                "csv_current_price",
                "csv_daily_change",
                "account",
                "balance_as_of",
            ],
        );
    }

    const TEST_ROW_1: &str = "9931,テスト株式会社,100,0,100,0,1500,150000,1600,10,160000,6.67";
    const TEST_ROW_2: &str = "9932,サンプル株式会社,200,0,200,0,1800,360000,1900,15,380000,5.56";
    const SYN_RESOURCE_ROW: &str = "\"9901\",\"架空資源開発\",\"200\",\"0\",\"200\",\"0\",\"2,000.00\",\"400,000\",\"3,000.0\",\"50.0\",\"600,000\",\"50.00\"";
    const SYN_GAME_ROW: &str = "\"9905\",\"架空ゲーム\",\"1,000\",\"0\",\"1,000\",\"0\",\"5,000.00\",\"5,000,000\",\"7,000.0\",\"100.0\",\"7,000,000\",\"40.00\"";
    const ACCOUNT_SUMMARY_ROW: &str = ",,,,,,特定口座合計,\"5,400,000\",,,\"7,600,000\",\"40.74\"";
    const SYN_GAME_BAD_SHARES_ROW: &str = "\"9905\",\"架空ゲーム\",\"N/A\",\"0\",\"1,000\",\"0\",\"5,000.00\",\"5,000,000\",\"7,000.0\",\"100.0\",\"7,000,000\",\"40.00\"";
    const SYN_RESOURCE_BAD_PRICE_ROW: &str = "\"9901\",\"架空資源開発\",\"200\",\"0\",\"200\",\"0\",\"2,000.00\",\"400,000\",\"不明\",\"50.0\",\"600,000\",\"50.00\"";

    fn parse_row_csv(row: &str) -> (Vec<CreateAssetBalanceRequest>, Vec<CsvRowError>) {
        const SHORT_HEADER: &str = "銘柄コード,銘柄名,保有数量［株］,執行中［株］,平均取得価額［円］,取得総額［円］,現在値［円］,現在値（前日比）［円］,時価評価額［円］,評価損益［％］";
        let table = pipeline::parse_csv_with_config(
            format!("{SHORT_HEADER}\n{row}\n{ACCOUNT_SUMMARY_ROW}\n").as_bytes(),
            &CsvParserConfig {
                exclude_row_fn: None,
                header_marker: None,
                restore_pre_header_heading: false,
            },
        )
        .unwrap();

        AssetBalanceDomain::transform_rows(&table)
    }

    fn make_asset_balance_csv(rows: &[&str]) -> String {
        format!(
            "■現在の評価額合計［円］,,\"7,600,000\"\n\
             ■評価損益合計,前日比［円］,\"150,000\"\n\
             ,前月比［円］,\"-120,000\"\n\
             ,評価損益［円］,\"2,200,000\"\n\
             ■特定口座\n\n\
             {HEADER}\n{}",
            rows.join("\n")
        )
    }

    fn assert_row_ok(row: &str, expected: ExpectedRow<'_>) {
        let (items, errors) = parse_row_csv(row);

        assert!(errors.is_empty(), "unexpected errors for {row}: {errors:?}");
        assert_eq!(items.len(), 1, "row should produce one item: {row}");

        let item = &items[0];
        assert_eq!(
            (
                item.security_code.as_str(),
                item.shares,
                item.average_purchase_price,
                item.current_price,
                item.daily_change,
                item.profit_loss_rate,
            ),
            expected
        );
    }

    fn assert_row_error(row: &str, expected_message: &str) {
        let (items, errors) = parse_row_csv(row);

        assert!(items.is_empty(), "invalid row must not be parsed: {row}");
        assert_eq!(errors.len(), 1, "row should produce one error: {row}");
        assert!(errors[0].message.contains(expected_message), "{errors:?}");
    }

    #[test]
    fn test_parse_asset_balance_row() {
        for (row, expected) in [
            (
                "9931,テスト株式会社,100,-,1500,150000,1600,10,160000,6.67",
                (
                    "9931",
                    dec!(100),
                    dec!(1500),
                    dec!(1600),
                    dec!(10),
                    dec!(6.67),
                ),
            ),
            (
                "9932,ファンド,50,-,2000,100000,2100,-,105000,-",
                (
                    "9932",
                    dec!(50),
                    dec!(2000),
                    dec!(2100),
                    Decimal::ZERO,
                    Decimal::ZERO,
                ),
            ),
            // 前後の空白は trim してから検証する
            (
                " 9931 ,テスト株式会社,100,-,1500,150000,1600,10,160000,6.67",
                (
                    "9931",
                    dec!(100),
                    dec!(1500),
                    dec!(1600),
                    dec!(10),
                    dec!(6.67),
                ),
            ),
        ] {
            assert_row_ok(row, expected);
        }

        for (row, expected_message) in [
            ("9931,テスト,N/A,-,1500,150000,1600,0,160000,0", "保有数量"),
            ("9931,テスト,-,-,1500,150000,1600,0,160000,0", "保有数量"),
            ("9931,テスト,100,-,1500,150000,N/A,0,160000,0", "現在値"),
            // 記号入りの銘柄コードは行エラー(newtype 化後の仕様)
            (
                "9904-1,テスト,100,-,1500,150000,1600,10,160000,6.67",
                csv_columns::SECURITY_CODE,
            ),
        ] {
            assert_row_error(row, expected_message);
        }

        let preview = AssetBalanceDomain::preview_csv(
            make_asset_balance_csv(&[SYN_RESOURCE_ROW, SYN_GAME_ROW, ACCOUNT_SUMMARY_ROW])
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(
            (
                preview.total_rows,
                preview.valid_rows,
                preview.rows.len(),
                preview.errors.is_empty(),
            ),
            (2, 2, 2, true),
            "unexpected errors: {:?}",
            preview.errors
        );

        assert!(matches!(
            AssetBalanceDomain::preview_csv(b""),
            Err(ApiError::Csv(_))
        ));

        for (rows, expected_codes) in [
            (
                &[TEST_ROW_1, ",,,,,,,,,,,", TEST_ROW_2, ACCOUNT_SUMMARY_ROW][..],
                &["9931", "9932"][..],
            ),
            (
                &[SYN_RESOURCE_ROW, SYN_GAME_ROW, ACCOUNT_SUMMARY_ROW][..],
                &["9901", "9905"][..],
            ),
        ] {
            let table = pipeline::parse_csv_with_config(
                make_asset_balance_csv(rows).as_bytes(),
                &AssetBalanceDomain::CSV_CONFIG,
            )
            .unwrap();
            let (items, errors) = AssetBalanceDomain::transform_rows(&table);

            assert!(errors.is_empty(), "unexpected errors: {errors:?}");
            assert_eq!(
                items
                    .iter()
                    .map(|item| item.security_code.as_str())
                    .collect::<Vec<_>>(),
                expected_codes
            );
        }
    }

    #[test]
    fn missing_holding_code_blocks_replacement() {
        let missing_code = TEST_ROW_2.replace("9932", "");
        let csv = make_asset_balance_csv(&[TEST_ROW_1, &missing_code, ACCOUNT_SUMMARY_ROW]);
        let preview = AssetBalanceDomain::preview_csv(csv.as_bytes()).unwrap();

        assert_eq!(preview.valid_rows, 1);
        assert_eq!(preview.errors.len(), 1);
        assert!(
            preview.errors[0]
                .message
                .contains(csv_columns::SECURITY_CODE)
        );
        assert!(AssetBalanceDomain::ensure_importable(&preview.rows, &preview.errors).is_err());
    }

    #[test]
    fn missing_code_with_quantity_is_not_a_heading_or_summary() {
        for (name, note) in [("■架空製作所", ""), ("架空製作所", "対象口座合計")]
        {
            let csv = format!(
                "■特定口座\n{HEADER},備考\n{TEST_ROW_1},\n\
                 ,{name},1000,0,1000,0,220,220000,207.5,-1,207500,-5.68,{note}\n{ACCOUNT_SUMMARY_ROW}"
            );
            let preview = AssetBalanceDomain::preview_csv(csv.as_bytes()).unwrap();
            assert_eq!(preview.valid_rows, 1);
            assert_eq!(preview.errors.len(), 1);
            assert_eq!(preview.errors[0].row, 3);
            assert!(
                preview.errors[0]
                    .message
                    .contains(csv_columns::SECURITY_CODE)
            );
            assert!(AssetBalanceDomain::ensure_importable(&preview.rows, &preview.errors).is_err());
        }
    }

    #[test]
    fn optional_amounts_reject_invalid_numbers() {
        assert_row_error("9931,テスト,1,-,10,10,11,N/A,11,10", "前日比");
        assert_row_error("9931,テスト,1,-,10,10,11,1,11,不明", "評価損益");
        let (items, errors) = parse_row_csv("9931,テスト,1,-,10,10,11,,11,");
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
        assert_eq!(items[0].daily_change, Decimal::ZERO);
        assert_eq!(items[0].profit_loss_rate, Decimal::ZERO);

        let csv = make_asset_balance_csv(&["9931,架空水産,100,0,100,0,500,50000,600,5,60000"]);
        let preview = AssetBalanceDomain::preview_csv(csv.as_bytes()).unwrap();
        assert_eq!(preview.errors, []);
        assert_eq!(preview.rows[0].market_value, dec!(60000));
        assert_eq!(preview.rows[0].profit_loss_rate, Decimal::ZERO);
    }

    /// 置換型のため、エラー行・有効行0件のCSVは DB に触れる前に拒否する。
    /// lazy pool のまま Validation が返れば、bulk_create(全削除+挿入)に
    /// 到達していないことになる
    #[tokio::test]
    async fn test_upload_csv_rejects_invalid_or_empty_before_db() {
        let pool =
            crate::db::connect_pool_lazy("postgresql://user:password@127.0.0.1:1/test_db", 1)
                .expect("lazy pool の構築に失敗");
        let user_id = UserId::default();

        for (label, csv) in [
            (
                "1行不正",
                make_asset_balance_csv(&[SYN_RESOURCE_ROW, SYN_GAME_BAD_SHARES_ROW]),
            ),
            (
                "全行不正",
                make_asset_balance_csv(&[SYN_GAME_BAD_SHARES_ROW, SYN_RESOURCE_BAD_PRICE_ROW]),
            ),
            ("有効行0件", make_asset_balance_csv(&[ACCOUNT_SUMMARY_ROW])),
            ("データ行なし", make_asset_balance_csv(&[])),
        ] {
            let err = AssetBalanceDomain::upload_csv(
                &pool,
                user_id,
                csv.as_bytes(),
                RowLimit::new(i64::MAX),
            )
            .await
            .expect_err(label);
            assert!(
                matches!(err, ApiError::Validation(_)),
                "{label}: expected Validation, got {err:?}"
            );
        }

        // 空バイト列は従来通りパース段階の CSV エラー
        let err = AssetBalanceDomain::upload_csv(&pool, user_id, b"", RowLimit::new(i64::MAX))
            .await
            .expect_err("空バイト列");
        assert!(matches!(err, ApiError::Csv(_)), "got {err:?}");
    }

    /// 口座区切りの有無・位置ごとに、行へ付く口座を確かめる(架空データのみ)
    #[test]
    fn test_assign_row_accounts() {
        const SEP_TOKUTEI: &str = ",,,,,,特定口座合計,,,,,";
        const SEP_NISA: &str = ",,,,,,NISA口座合計,,,,,";
        const SEP_NISA_GROWTH: &str = ",,,,,,NISA成長投資枠口座合計,,,,,";

        let accounts_of = |lines: &[&str]| {
            let table = pipeline::parse_csv_with_config(
                format!("{HEADER}\n{}", lines.join("\n")).as_bytes(),
                &AssetBalanceDomain::CSV_CONFIG,
            )
            .unwrap();
            let (items, errors) = AssetBalanceDomain::transform_rows(&table);
            assert!(errors.is_empty(), "unexpected errors: {errors:?}");
            items
                .iter()
                .map(|item| item.account.as_str().to_string())
                .collect::<Vec<_>>()
        };
        let transform = |lines: &[&str]| {
            let table = pipeline::parse_csv_with_config(
                format!("{HEADER}\n{}", lines.join("\n")).as_bytes(),
                &AssetBalanceDomain::CSV_CONFIG,
            )
            .unwrap();
            AssetBalanceDomain::transform_rows(&table)
        };

        // 区切りが1つ: 区切りに続く保有に口座を付ける
        assert_eq!(
            accounts_of(&[SEP_TOKUTEI, TEST_ROW_1, TEST_ROW_2]),
            ["特定", "特定"]
        );
        // 区切りが複数: 各区切りに続く保有にそれぞれ付ける
        assert_eq!(
            accounts_of(&[SEP_TOKUTEI, TEST_ROW_1, SEP_NISA, TEST_ROW_2]),
            ["特定", "NISA"]
        );
        // 区切りが無い: 口座不明として行エラーになる
        let (items, errors) = transform(&[TEST_ROW_1, TEST_ROW_2]);
        assert!(items.is_empty());
        assert_eq!(errors.len(), 2);
        assert_eq!([errors[0].row, errors[1].row], [1, 2]);
        // 区切りより前の行は口座不明として行エラーになり、区切り後は取り込める
        let (items, errors) = transform(&[TEST_ROW_1, SEP_TOKUTEI, TEST_ROW_2]);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].row, 1);
        assert_eq!(
            items
                .iter()
                .map(|item| item.account.as_str().to_string())
                .collect::<Vec<_>>(),
            ["特定"]
        );
        // 実際のCSV形式: 「口座合計」がブロック末尾の集計行のときは直前の保有に付く
        assert_eq!(
            accounts_of(&[TEST_ROW_1, TEST_ROW_2, SEP_TOKUTEI]),
            ["特定", "特定"]
        );
        // 「■口座名」見出し: 見出しに続く保有に口座を付ける
        assert_eq!(
            accounts_of(&["■特定口座", HEADER, TEST_ROW_1, TEST_ROW_2]),
            ["特定", "特定"]
        );
        // 実際のCSV形式・複数口座: 「■口座名」見出しごとに口座が切り替わる
        assert_eq!(
            accounts_of(&[
                "■特定口座",
                HEADER,
                TEST_ROW_1,
                SEP_TOKUTEI,
                "■NISA口座",
                HEADER,
                TEST_ROW_2,
                SEP_NISA
            ]),
            ["特定", "NISA"]
        );
        // 区切りの直後に別の口座ブロック(■見出し)が続くときは、前後どちらの区切りか
        // 分からないため直前の行は口座不明として行エラーになる
        let (items, errors) =
            transform(&[TEST_ROW_1, SEP_TOKUTEI, "■NISA口座", HEADER, TEST_ROW_2]);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].row, 1);
        assert_eq!(
            items
                .iter()
                .map(|item| item.account.as_str().to_string())
                .collect::<Vec<_>>(),
            ["NISA"]
        );
        // 「○○口座合計」以外の区切り名も取り出せる
        assert_eq!(
            accounts_of(&[SEP_NISA_GROWTH, TEST_ROW_1]),
            ["NISA成長投資枠"]
        );
        // 区切り行自体は取り込み行にならない
        let table = pipeline::parse_csv_with_config(
            format!("{HEADER}\n{SEP_TOKUTEI}\n{TEST_ROW_1}\n").as_bytes(),
            &AssetBalanceDomain::CSV_CONFIG,
        )
        .unwrap();
        assert_eq!(AssetBalanceDomain::transform_rows(&table).0.len(), 1);
    }

    /// 先頭の口座見出しが列見出しより前にある複数口座 CSV でも、
    /// パーサーの見出し検出で見出しを落とさず両口座を取り込める
    #[test]
    fn test_multi_account_csv_keeps_first_heading() {
        let csv = format!(
            "■特定口座\n{HEADER}\n{SYN_RESOURCE_ROW}\n\
             ,,,,,,特定口座合計,\"5,400,000\",,,\"7,600,000\",\"40.74\"\n\
             ■NISA口座\n{HEADER}\n{SYN_GAME_ROW}\n\
             ,,,,,,NISA口座合計,\"5,000,000\",,,\"7,000,000\",\"40.00\"\n"
        );
        let table =
            pipeline::parse_csv_with_config(csv.as_bytes(), &AssetBalanceDomain::CSV_CONFIG)
                .unwrap();
        let (items, errors) = AssetBalanceDomain::transform_rows(&table);
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].security_code.as_str(), "9901");
        assert_eq!(items[0].account.as_str(), "特定");
        assert_eq!(items[1].security_code.as_str(), "9905");
        assert_eq!(items[1].account.as_str(), "NISA");
    }

    /// 銘柄名が「■」始まりの保有行は見出しにせず、口座を付けて取り込む
    #[test]
    fn test_holding_with_heading_like_name_is_imported() {
        const SEP_TOKUTEI: &str = ",,,,,,特定口座合計,,,,,";
        const MARKED_NAME_ROW: &str =
            "9905,■架空ゲーム,1000,0,1000,0,5000,5000000,7000,100,7000000,40.00";
        let table = pipeline::parse_csv_with_config(
            format!("{HEADER}\n{TEST_ROW_1}\n{MARKED_NAME_ROW}\n{SEP_TOKUTEI}\n").as_bytes(),
            &AssetBalanceDomain::CSV_CONFIG,
        )
        .unwrap();
        let (items, errors) = AssetBalanceDomain::transform_rows(&table);
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].security_code.as_str(), "9931");
        assert_eq!(items[1].security_code.as_str(), "9905");
        assert_eq!(items[1].security_name, "■架空ゲーム");
        assert_eq!(items[1].account.as_str(), "特定");
    }

    /// 列順を変えた複数口座 CSV でも、復元した口座見出しは銘柄コード列に置くため
    /// 口座見出しとして判定され、両口座を取り込める
    #[test]
    fn test_multi_account_csv_with_reordered_columns() {
        const HEADER_SWAPPED: &str = "銘柄名,銘柄コード,保有数量［株］,執行中［株］,(内訳　通常数量[株]),(内訳　積立数量[株]),平均取得価額［円］,取得総額［円］,現在値［円］,現在値（前日比）［円］,時価評価額［円］,評価損益［％］";
        let csv = format!(
            "■特定口座\n{HEADER_SWAPPED}\n\"架空資源開発\",\"9901\",\"200\",\"0\",\"200\",\"0\",\"2000\",\"400000\",\"3000\",\"50\",\"600000\",\"50.00\"\n\
             ,,,,,,特定口座合計,\"400000\",,,\"600000\",\"50.00\"\n\
             ■NISA口座\n{HEADER_SWAPPED}\n\"架空ゲーム\",\"9905\",\"1000\",\"0\",\"1000\",\"0\",\"5000\",\"5000000\",\"7000\",\"100\",\"7000000\",\"40.00\"\n\
             ,,,,,,NISA口座合計,\"5000000\",,,\"7000000\",\"40.00\"\n"
        );
        let table =
            pipeline::parse_csv_with_config(csv.as_bytes(), &AssetBalanceDomain::CSV_CONFIG)
                .unwrap();
        let (items, errors) = AssetBalanceDomain::transform_rows(&table);
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].security_code.as_str(), "9901");
        assert_eq!(items[0].account.as_str(), "特定");
        assert_eq!(items[1].security_code.as_str(), "9905");
        assert_eq!(items[1].account.as_str(), "NISA");
    }

    #[test]
    fn test_is_account_summary_row() {
        use crate::services::csv::util::HeaderIndex;

        let index = HeaderIndex::new([csv_columns::SECURITY_CODE, csv_columns::SECURITY_NAME]);
        let is_summary = |code: &str, name: &str| {
            let record = csv::StringRecord::from(vec![code, name]);
            account_blocks::is_account_summary_row(&CsvRowView::new(&record, &index))
        };

        assert!(is_summary("", "特定口座合計"));
        // 「口座合計」を含む値があっても銘柄コードが入っていれば集計行ではない
        assert!(!is_summary("9999", "口座合計を含む名称"));
        assert!(!is_summary("", "普通株式"));
        assert!(!is_summary("9904", "架空自動車"));
    }

    #[test]
    fn test_classify_row() {
        use crate::services::csv::util::HeaderIndex;

        let index = HeaderIndex::new([csv_columns::SECURITY_CODE, csv_columns::SECURITY_NAME]);
        let kind_of = |code: &str, name: &str| {
            let record = csv::StringRecord::from(vec![code, name]);
            account_blocks::classify_row(&CsvRowView::new(&record, &index))
        };

        assert_eq!(kind_of("■特定口座", ""), RowKind::Heading);
        assert_eq!(kind_of(csv_columns::SECURITY_CODE, ""), RowKind::Structural);
        assert_eq!(kind_of("", "特定口座合計"), RowKind::Separator);
        assert_eq!(kind_of("9901", "架空資源開発"), RowKind::Holding);
        // コード入りで銘柄名に「口座合計」を含めても保有行のまま
        assert_eq!(kind_of("9999", "口座合計を含む名称"), RowKind::Holding);
        // コードも集計文言も無い行は保有行として変換側へ回す
        assert_eq!(kind_of("", "普通株式"), RowKind::Holding);
        assert_eq!(kind_of("", ""), RowKind::Holding);
    }

    #[test]
    fn test_row_accounts_with_headings_blank_and_invalid_rows() {
        const SEP_TOKUTEI: &str = ",,,,,,特定口座合計,,,,,";
        const BAD_SHARES_ROW: &str =
            "9905,架空ゲーム,N/A,0,1000,5000,5000000,7000,100,7000000,40.00";

        let accounts_and_errors = |lines: &[&str]| {
            let table = pipeline::parse_csv_with_config(
                format!("{HEADER}\n{}", lines.join("\n")).as_bytes(),
                &AssetBalanceDomain::CSV_CONFIG,
            )
            .unwrap();
            let (items, errors) = AssetBalanceDomain::transform_rows(&table);
            (
                items
                    .iter()
                    .map(|item| {
                        (
                            item.security_code.as_str().to_string(),
                            item.account.as_str().to_string(),
                        )
                    })
                    .collect::<Vec<_>>(),
                errors.len(),
            )
        };

        // 空行はパース段階で除かれるため口座割当に影響しない
        let (items, errors) = accounts_and_errors(&[
            "■特定口座",
            HEADER,
            TEST_ROW_1,
            "",
            ",,,,,,,,,,,",
            TEST_ROW_2,
        ]);
        assert_eq!(errors, 0);
        assert_eq!(
            items,
            [
                ("9931".to_string(), "特定".to_string()),
                ("9932".to_string(), "特定".to_string()),
            ]
        );

        // 不正行はエラーになり、有効な前後の行の口座は変わらない
        let (items, errors) =
            accounts_and_errors(&[SEP_TOKUTEI, BAD_SHARES_ROW, TEST_ROW_1, TEST_ROW_2]);
        assert_eq!(errors, 1);
        assert_eq!(
            items,
            [
                ("9931".to_string(), "特定".to_string()),
                ("9932".to_string(), "特定".to_string()),
            ]
        );

        // 口座名の取れない見出しは現在口座をリセットするため、後続行は口座不明の行エラーになる
        let (items, errors) =
            accounts_and_errors(&["■特定口座", HEADER, TEST_ROW_1, "■メモ", HEADER, TEST_ROW_2]);
        assert_eq!(errors, 1);
        assert_eq!(items, [("9931".to_string(), "特定".to_string()),]);

        // 見出し直後の列見出し繰り返しは取り込み行にならない
        let (items, errors) = accounts_and_errors(&["■特定口座", HEADER, HEADER, TEST_ROW_1]);
        assert_eq!(errors, 0);
        assert_eq!(items, [("9931".to_string(), "特定".to_string()),]);
    }

    #[test]
    fn test_split_security_code_filter_handles_single_and_batch() {
        assert_eq!(super::split_security_code_filter(None), None);
        assert_eq!(super::split_security_code_filter(Some("")), None);
        assert_eq!(
            super::split_security_code_filter(Some("9931")),
            Some(vec!["9931".to_string()])
        );
        assert_eq!(
            super::split_security_code_filter(Some(" 9914 , 9904,9914 ,,")),
            Some(vec!["9904".to_string(), "9914".to_string()])
        );
    }

    #[test]
    fn test_push_filters_single_code_uses_exact_match() {
        use crate::models::asset_balance::AssetBalanceSearchQueryParams;
        use crate::services::domain::search::Search;

        let params = AssetBalanceSearchQueryParams {
            security_code: Some("9931".to_string()),
            ..Default::default()
        };
        let filter = AssetBalanceDomain::make_filter(&params).expect("正常な params は変換できる");
        let mut qb = crate::db::QueryBuilder::new("SELECT 1 FROM asset_balances");
        AssetBalanceDomain::push_filters(&mut qb, shared::value::UserId::default(), &filter);
        let sql = qb.sql().to_string();
        assert!(sql.contains("AND security_code = "), "sql={sql}");
        assert!(!sql.contains("ANY("), "sql={sql}");
    }

    #[test]
    fn test_push_filters_multiple_codes_uses_any() {
        use crate::models::asset_balance::AssetBalanceSearchQueryParams;
        use crate::services::domain::search::Search;

        let params = AssetBalanceSearchQueryParams {
            security_code: Some("9914, 9904".to_string()),
            ..Default::default()
        };
        let filter = AssetBalanceDomain::make_filter(&params).expect("正常な params は変換できる");
        let mut qb = crate::db::QueryBuilder::new("SELECT 1 FROM asset_balances");
        AssetBalanceDomain::push_filters(&mut qb, shared::value::UserId::default(), &filter);
        let sql = qb.sql().to_string();
        assert!(sql.contains("AND security_code = ANY("), "sql={sql}");
    }
}
