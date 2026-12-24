use crate::db::{Bind, Db, Tx};
use crate::errors::ApiError;
use crate::models::common::BulkCreateResponse;
use crate::models::csv_import::CsvRowError;
use crate::models::fund_balance::{
    self, CreateFundBalanceRequest, FundBalance, FundBalanceSearchQueryParams, FundBalanceSummary,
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
use shared::normalize;
use shared::value::{Account, UserId};

/// 投資信託残高（保有ファンド）ドメイン
pub struct FundBalanceDomain;

impl Domain for FundBalanceDomain {
    const NAME: &'static str = "fund_balance";
    const TABLE: &'static str = "fund_balances";
    const WRITE_MODE: WriteMode = WriteMode::Replace;
}

fn bulk_entries(items: &[CreateFundBalanceRequest], user_id: UserId) -> Vec<bulk::BulkBind> {
    let user_ids = bulk::user_ids_for_bulk_insert(user_id, items.len());
    let fund_names: Vec<String> = items.iter().map(|i| i.fund_name.clone()).collect();
    let accounts: Vec<String> = items
        .iter()
        .map(|i| i.account.as_str().to_owned())
        .collect();
    let dividends_courses: Vec<Option<String>> =
        items.iter().map(|i| i.dividends_course.clone()).collect();
    let shares: Vec<Decimal> = items.iter().map(|i| i.shares).collect();
    let average_purchase_prices: Vec<Decimal> =
        items.iter().map(|i| i.average_purchase_price).collect();
    let total_purchase_amounts: Vec<Decimal> =
        items.iter().map(|i| i.total_purchase_amount).collect();
    let base_prices: Vec<Decimal> = items.iter().map(|i| i.base_price).collect();
    let base_price_day_changes: Vec<Option<Decimal>> =
        items.iter().map(|i| i.base_price_day_change).collect();
    let base_price_month_changes: Vec<Option<Decimal>> =
        items.iter().map(|i| i.base_price_month_change).collect();
    let market_values: Vec<Decimal> = items.iter().map(|i| i.market_value).collect();
    let profit_losses: Vec<Decimal> = items.iter().map(|i| i.profit_loss).collect();
    let profit_loss_rates: Vec<Option<Decimal>> =
        items.iter().map(|i| i.profit_loss_rate).collect();
    let total_returns: Vec<Option<Decimal>> = items.iter().map(|i| i.total_return).collect();
    vec![
        bulk::BulkBind {
            name: "user_id",
            sql_type: "uuid",
            bind: Bind::from(user_ids),
        },
        bulk::BulkBind {
            name: "fund_name",
            sql_type: "text",
            bind: Bind::from(fund_names),
        },
        bulk::BulkBind {
            name: "account",
            sql_type: "text",
            bind: Bind::from(accounts),
        },
        bulk::BulkBind {
            name: "dividends_course",
            sql_type: "text",
            bind: Bind::from(dividends_courses),
        },
        bulk::BulkBind {
            name: "shares",
            sql_type: "numeric",
            bind: Bind::decimal_vec(shares),
        },
        bulk::BulkBind {
            name: "average_purchase_price",
            sql_type: "numeric",
            bind: Bind::decimal_vec(average_purchase_prices),
        },
        bulk::BulkBind {
            name: "total_purchase_amount",
            sql_type: "numeric",
            bind: Bind::decimal_vec(total_purchase_amounts),
        },
        bulk::BulkBind {
            name: "base_price",
            sql_type: "numeric",
            bind: Bind::decimal_vec(base_prices),
        },
        bulk::BulkBind {
            name: "base_price_day_change",
            sql_type: "numeric",
            bind: Bind::optional_decimal_vec(base_price_day_changes),
        },
        bulk::BulkBind {
            name: "base_price_month_change",
            sql_type: "numeric",
            bind: Bind::optional_decimal_vec(base_price_month_changes),
        },
        bulk::BulkBind {
            name: "market_value",
            sql_type: "numeric",
            bind: Bind::decimal_vec(market_values),
        },
        bulk::BulkBind {
            name: "profit_loss",
            sql_type: "numeric",
            bind: Bind::decimal_vec(profit_losses),
        },
        bulk::BulkBind {
            name: "profit_loss_rate",
            sql_type: "numeric",
            bind: Bind::optional_decimal_vec(profit_loss_rates),
        },
        bulk::BulkBind {
            name: "total_return",
            sql_type: "numeric",
            bind: Bind::optional_decimal_vec(total_returns),
        },
    ]
}

impl CsvImport for FundBalanceDomain {
    type Row = CreateFundBalanceRequest;
    const CSV_CONFIG: CsvParserConfig = CsvParserConfig {
        // 見出し行「投資信託種別,...」を表紙行と認識して前後の説明行を読み飛ばす
        exclude_row_fn: Some(is_fund_summary_row),
        header_marker: Some("投資信託種別"),
        restore_pre_header_heading: false,
    };

    fn transform_rows(table: &CsvTable) -> (Vec<Self::Row>, Vec<CsvRowError>) {
        pipeline::validate_csv_rows(table, transform_fund_balance_row)
    }

    async fn bulk_create(
        pool: &Db,
        user_id: UserId,
        items: &[Self::Row],
        limit: RowLimit,
    ) -> Result<BulkCreateResponse, ApiError> {
        bulk_create(pool, user_id, items, limit).await
    }

    fn ensure_importable(items: &[Self::Row], errors: &[CsvRowError]) -> Result<(), ApiError> {
        pipeline::ensure_full_replace_importable(items, errors, "投資信託残高")
    }
}

impl Search for FundBalanceDomain {
    type Data = FundBalance;
    type Params = FundBalanceSearchQueryParams;
    type Summary = FundBalanceSummary;

    const FROM: &'static str = "fund_balances_view";
    const COLUMNS: &'static str = "id, user_id, fund_name, account, dividends_course, shares, \
        average_purchase_price, total_purchase_amount, base_price, base_price_day_change, \
        base_price_month_change, market_value, profit_loss, profit_loss_rate, total_return, \
        price_as_of, price_source, nav_is_latest, expected_nav_date, created_at";
    const ORDER_BY: &'static str = " ORDER BY fund_name ASC, account ASC, id ASC";
    const DATE_COLUMN: Option<&'static str> = None;
    const FILTER_FIELDS: &'static [FilterField] = &[FilterField::FundName, FilterField::Account];
    const FACETS: &'static [FacetSpec] = &[
        FacetSpec::group(FacetSlot::Accounts, GroupField::Account, FacetOrder::Asc),
        FacetSpec::group(FacetSlot::Funds, GroupField::FundName, FacetOrder::Asc),
    ];

    fn filter_value(params: &FundBalanceSearchQueryParams, field: FilterField) -> &Option<String> {
        match field {
            FilterField::FundName => &params.fund_name,
            FilterField::Account => &params.account,
            _ => &search_filters::NO_FIELD,
        }
    }

    /// 検索条件全体の summary を算出する（ページ内だけでなく検索条件全体の合計）
    async fn fetch_summary(
        tx: &mut Tx,
        user_id: UserId,
        filter: &SearchFilter,
    ) -> Result<FundBalanceSummary, ApiError> {
        super::fund_balance_summary::fetch_summary(tx, user_id, filter).await
    }
}

/// 投資信託残高を一括登録（既存データを全削除してから挿入）
pub async fn bulk_create(
    pool: &Db,
    user_id: UserId,
    items: &[CreateFundBalanceRequest],
    limit: RowLimit,
) -> Result<BulkCreateResponse, ApiError> {
    let entries = bulk_entries(items, user_id);
    let columns_sql = bulk::bulk_columns_sql(&entries);
    let unnest_sql = bulk::unnest_params_sql(&entries);
    let binds = bulk::bulk_binds(entries);

    bulk::bulk_replace::<FundBalanceDomain>(
        pool,
        user_id,
        items.len(),
        limit,
        crate::db::query(
            format!(
                "INSERT INTO fund_balances ({columns_sql}, price_as_of) \
                SELECT *, public.fund_expected_nav_date(now()) FROM UNNEST({unnest_sql})"
            ),
            binds,
        ),
    )
    .await
}

fn is_fund_summary_row(row: &CsvRowView<'_>) -> bool {
    let has_value = |column| !matches!(row.cell(column), "" | "-");
    if [
        "ファンド",
        "分配金コース",
        "保有数量[口]",
        "(内訳 通常数量[口])",
        "(内訳 積立数量[口])",
        "平均取得価額[円]",
        "基準価額[円]",
        "基準価額(前日比)[円]",
        "基準価額(前月比)[円]",
        "通貨単位",
    ]
    .into_iter()
    .any(has_value)
    {
        return false;
    }
    if [
        "取得総額[円]",
        "時価評価額[円]",
        "評価損益[円]",
        "評価損益[％]",
        "トータルリターン[円]",
        "未収分配金",
        "参考為替レート",
        "時価評価額[外貨]",
        "合計額[円]",
    ]
    .into_iter()
    .any(|column| util::parse_number(row.cell(column)).is_err())
    {
        return false;
    }
    // 口座別合計には取得総額も入る。
    match (row.cell("投資信託種別"), row.cell("口座区分")) {
        ("" | "-", "" | "-") => !has_value("取得総額[円]"),
        ("" | "-", label) | (label, "" | "-") => label.contains("合計"),
        _ => false,
    }
}

/// 投資信託残高 CSV の1行を CreateFundBalanceRequest に変換
///
/// "-" は値なしを表す。分配金コース・基準価額(前日比/前月比)・評価損益[％]・
/// トータルリターンは "-" が仕様上ありうるため Option で保持する
fn transform_fund_balance_row(
    row: &CsvRowView<'_>,
    row_num: RowNumber,
) -> Result<CreateFundBalanceRequest, CsvRowError> {
    let fund_name = util::check_max_chars(
        normalize::normalize_security_name(&util::parse_optional_dash_string(row, "ファンド")),
        "ファンド",
        200,
        row_num,
    )?;
    if fund_name.is_empty() {
        return Err(CsvRowError {
            row: row_num.get(),
            message: "必須列 'ファンド' が空または値なし".to_string(),
        });
    }
    let account_raw = util::parse_optional_dash_string(row, "口座区分");
    let account = Account::try_from(account_raw.as_str()).map_err(|e| CsvRowError {
        row: row_num.get(),
        message: format!("口座区分: {e}"),
    })?;
    Ok(CreateFundBalanceRequest {
        fund_name,
        account,
        dividends_course: {
            let course = util::check_max_chars(
                util::parse_optional_dash_string(row, "分配金コース"),
                "分配金コース",
                fund_balance::MAX_DIVIDENDS_COURSE_CHARS,
                row_num,
            )?;
            (!course.is_empty()).then_some(course)
        },
        shares: util::parse_required_strict_number(row, "保有数量[口]", row_num)?,
        average_purchase_price: util::parse_required_strict_number(
            row,
            "平均取得価額[円]",
            row_num,
        )?,
        total_purchase_amount: util::parse_required_strict_number(row, "取得総額[円]", row_num)?,
        base_price: util::parse_required_strict_number(row, "基準価額[円]", row_num)?,
        base_price_day_change: util::parse_optional_dash_number(
            row,
            "基準価額(前日比)[円]",
            row_num,
        )?,
        base_price_month_change: util::parse_optional_dash_number(
            row,
            "基準価額(前月比)[円]",
            row_num,
        )?,
        market_value: util::parse_required_strict_number(row, "時価評価額[円]", row_num)?,
        profit_loss: util::parse_required_strict_number(row, "評価損益[円]", row_num)?,
        profit_loss_rate: util::parse_optional_dash_number(row, "評価損益[％]", row_num)?,
        total_return: util::parse_optional_dash_number(row, "トータルリターン[円]", row_num)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::csv::pipeline::CsvImport;
    use rust_decimal_macros::dec;

    const FUND_CSV_HEADER: &str = "投資信託種別,口座区分,ファンド,分配金コース,保有数量[口],(内訳　通常数量[口]),(内訳　積立数量[口]),平均取得価額[円],取得総額[円],基準価額[円],基準価額(前日比)[円],基準価額(前月比)[円],時価評価額[円],評価損益[円],評価損益[％],トータルリターン[円],通貨単位,未収分配金,参考為替レート,時価評価額[外貨],合計額[円]";
    const ROW_A: &str = "\"投資信託\",\"特定\",\"架空米国高配当ファンド(四半期決算型)\",\"受取型\",\"820,000\",\"-\",\"-\",\"10,487.80\",\"860,000\",\"11,050\",\"35\",\"210\",\"906,100\",\"46,100\",\"5.36\",\"58,300\",\"-\",\"-\",\"-\",\"-\",\"-\"";
    const ROW_B: &str = "\"投資信託\",\"NISAつみたて投資枠\",\"架空グローバル株式インデックス\",\"再投資型\",\"412,345\",\"0\",\"412,345\",\"20,808.62\",\"858,000\",\"27,160\",\"120\",\"-450\",\"1,119,929\",\"261,929\",\"30.53\",\"261,929\",\"-\",\"-\",\"-\",\"-\",\"-\"";
    const ROW_DASH: &str = "\"投資信託\",\"旧NISA\",\"架空バランスファンド\",\"-\",\"100,000\",\"-\",\"-\",\"10,000\",\"1,000,000\",\"10,500\",\"-\",\"-\",\"1,050,000\",\"50,000\",\"-\",\"-\",\"-\",\"-\",\"-\",\"-\",\"-\"";
    const ROW_BAD_SHARES: &str = "\"投資信託\",\"特定\",\"架空テストファンド\",\"再投資型\",\"N/A\",\"-\",\"-\",\"10,000\",\"1,000,000\",\"10,500\",\"35\",\"210\",\"1,050,000\",\"50,000\",\"5.00\",\"50,000\",\"-\",\"-\",\"-\",\"-\",\"-\"";
    const TOTAL_ROW: &str = "\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"19,982,000\",\"1,234,567\",\"\",\"\",\"\",\"\",\"\",\"\",\"\"";
    const ACCOUNT_TOTAL_ROW: &str = "\"\",\"特定合計\",\"\",\"\",\"\",\"\",\"\",\"\",\"3,000,000\",\"\",\"\",\"\",\"3,150,000\",\"150,000\",\"\",\"\",\"\",\"\",\"\",\"\",\"\"";

    #[test]
    fn jst_minute_formats_utc_timestamp_as_japan_time() {
        let utc = time::OffsetDateTime::from_unix_timestamp(1_705_281_825).unwrap();

        assert_eq!(
            crate::services::fund_balance_summary::jst_minute(utc),
            "2024-01-15 10:23"
        );
    }

    #[test]
    fn test_bulk_entries_match_columns() {
        let item = CreateFundBalanceRequest {
            fund_name: "架空米国高配当ファンド".to_string(),
            account: "特定".parse().unwrap(),
            dividends_course: Some("受取型".to_string()),
            shares: rust_decimal_macros::dec!(820000),
            average_purchase_price: rust_decimal_macros::dec!(10487.80),
            total_purchase_amount: rust_decimal_macros::dec!(860000),
            base_price: rust_decimal_macros::dec!(11050),
            base_price_day_change: Some(rust_decimal_macros::dec!(35)),
            base_price_month_change: Some(rust_decimal_macros::dec!(210)),
            market_value: rust_decimal_macros::dec!(906100),
            profit_loss: rust_decimal_macros::dec!(46100),
            profit_loss_rate: Some(rust_decimal_macros::dec!(5.36)),
            total_return: Some(rust_decimal_macros::dec!(58300)),
        };
        let entries = bulk_entries(std::slice::from_ref(&item), UserId::default());
        bulk::assert_entries_match_names_and_types(
            &entries,
            &[
                "user_id",
                "fund_name",
                "account",
                "dividends_course",
                "shares",
                "average_purchase_price",
                "total_purchase_amount",
                "base_price",
                "base_price_day_change",
                "base_price_month_change",
                "market_value",
                "profit_loss",
                "profit_loss_rate",
                "total_return",
            ],
        );
    }

    fn make_fund_csv(rows: &[&str]) -> String {
        format!("{FUND_CSV_HEADER}\n{}", rows.join("\n"))
    }

    fn transform(rows: &[&str]) -> (Vec<CreateFundBalanceRequest>, Vec<CsvRowError>) {
        let table = pipeline::parse_csv_with_config(
            make_fund_csv(rows).as_bytes(),
            &FundBalanceDomain::CSV_CONFIG,
        )
        .unwrap();
        FundBalanceDomain::transform_rows(&table)
    }

    #[test]
    fn test_parse_fund_balance_row() {
        let (items, errors) = transform(&[ROW_A]);
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
        let item = &items[0];
        assert_eq!(item.fund_name, "架空米国高配当ファンド(四半期決算型)");
        assert_eq!(item.account.as_str(), "特定");
        assert_eq!(item.dividends_course.as_deref(), Some("受取型"));
        assert_eq!(
            (
                item.shares,
                item.average_purchase_price,
                item.total_purchase_amount,
                item.base_price,
                item.base_price_day_change,
                item.base_price_month_change,
                item.market_value,
                item.profit_loss,
                item.profit_loss_rate,
                item.total_return,
            ),
            (
                dec!(820000),
                dec!(10487.80),
                dec!(860000),
                dec!(11050),
                Some(dec!(35)),
                Some(dec!(210)),
                dec!(906100),
                dec!(46100),
                Some(dec!(5.36)),
                Some(dec!(58300)),
            )
        );
    }

    #[test]
    fn test_parse_dash_as_none() {
        let (items, errors) = transform(&[ROW_DASH]);
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
        let item = &items[0];
        assert_eq!(item.dividends_course, None);
        assert_eq!(item.base_price_day_change, None);
        assert_eq!(item.base_price_month_change, None);
        assert_eq!(item.profit_loss_rate, None);
        assert_eq!(item.total_return, None);
    }

    #[test]
    fn test_parse_error_row() {
        let (items, errors) = transform(&[ROW_BAD_SHARES]);
        assert!(items.is_empty());
        assert_eq!(errors.len(), 1);
        assert!(errors[0].message.contains("保有数量"), "{errors:?}");
    }

    #[test]
    fn shifted_detail_blocks_replacement_even_when_it_looks_like_a_total() {
        let shifted = format!("{}{ROW_B}", ",".repeat(12));
        let (items, errors) = transform(&[ROW_A, TOTAL_ROW, &shifted]);
        assert_eq!(items.len(), 1);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].row, 2);
        assert!(FundBalanceDomain::ensure_importable(&items, &errors).is_err());
    }

    #[test]
    fn shifted_details_within_header_width_block_replacement() {
        for offset in 12..=19 {
            let mut cells = [""; 21];
            cells[offset] = "投資信託";
            cells[offset + 1] = "特定";
            let (items, errors) = self::transform(&[ROW_A, &cells.join(",")]);
            assert_eq!(items.len(), 1);
            assert_eq!(errors.len(), 1, "offset={offset}");
            assert_eq!(errors[0].row, 2);
            assert!(FundBalanceDomain::ensure_importable(&items, &errors).is_err());
        }
    }

    #[test]
    fn invalid_totals_within_header_width_block_replacement() {
        for row in [
            ",,,,,,,,,,,,投資信託,特定,架空ファンド,受取型,100,-,-,200,300",
            ",,,,,,,,,,,,投資信託,100,,,,,,,",
            ",,,,,,,,,,,,100,特定,,,,,,,",
            ",特定合計,,,,,,,受取型,,,,100,10,,,,,,,",
            ",,,,,,,,,,,,100,10,,,100,,,,",
            ",特定,,,,,,,,,,,100,10,,,,,,,",
            "投資信託,特定合計,,,,,,,,,,,100,10,,,,,,,",
        ] {
            let (items, errors) = self::transform(&[ROW_A, row]);
            assert_eq!(items.len(), 1);
            assert_eq!(errors.len(), 1, "{row}");
            assert_eq!(errors[0].row, 2);
            assert!(FundBalanceDomain::ensure_importable(&items, &errors).is_err());
        }
    }

    #[test]
    fn trailing_empty_columns_allow_details_and_totals() {
        let (items, errors) = transform(&[
            &format!("{ROW_A},, "),
            &format!("{ACCOUNT_TOTAL_ROW},,"),
            &format!("{TOTAL_ROW},,"),
        ]);
        assert_eq!(items.len(), 1);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn incomplete_detail_without_kind_or_name_blocks_replacement() {
        for row in [
            ",特定,,,20000",
            ",,,,20000",
            ",特定,,,,,,,30000",
            ",,,,,,,,30000",
        ] {
            let (items, errors) = transform(&[ROW_A, row, TOTAL_ROW, ACCOUNT_TOTAL_ROW]);
            assert_eq!(items.len(), 1);
            assert_eq!(errors.len(), 1);
            assert_eq!(errors[0].row, 2);
            assert!(FundBalanceDomain::ensure_importable(&items, &errors).is_err());
        }
    }

    #[test]
    fn missing_fund_name_blocks_replacement() {
        for name in ["", "-"] {
            let missing_name = ROW_DASH.replace("架空バランスファンド", name);
            let (items, errors) = transform(&[ROW_A, &missing_name, ACCOUNT_TOTAL_ROW]);
            assert_eq!(items.len(), 1);
            assert_eq!(errors.len(), 1);
            assert_eq!(errors[0].row, 2);
            assert!(FundBalanceDomain::ensure_importable(&items, &errors).is_err());
        }
    }

    #[test]
    fn dividends_course_length_is_checked_before_replacement() {
        let course = "あ".repeat(50);
        let valid = ROW_A.replace("受取型", &course);
        let invalid = ROW_B.replace("再投資型", &"あ".repeat(51));
        let empty = ROW_A.replace("受取型", "");
        let (items, errors) = transform(&[&valid, &invalid, &empty]);

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].dividends_course.as_deref(), Some(course.as_str()));
        assert_eq!(items[1].dividends_course, None);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].row, 2);
        assert!(FundBalanceDomain::ensure_importable(&items, &errors).is_err());
    }

    #[test]
    fn test_summary_rows_excluded() {
        let (items, errors) = self::transform(&[
            ROW_A,
            ROW_B,
            TOTAL_ROW,
            ACCOUNT_TOTAL_ROW,
            ",特定合計,,,,,,,-,,,,-,-,-,-,-,-,-,-,-",
            ",,,,,,,,,,,,100,10,5,,,,,,",
            ",,,,,,,,,,,,100,10,,,,,,,300",
            ",,,,,,,,,,,,100,10,5.5,-20,-,30,1.5,200,300",
        ]);
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn test_preview_with_preamble_lines() {
        // 実際の出力ファイル同様に説明行が先頭にあっても見出しで検出する
        let csv = format!("■投資信託残高\n\n{FUND_CSV_HEADER}\n{ROW_A}");
        let preview = FundBalanceDomain::preview_csv(csv.as_bytes()).unwrap();
        assert_eq!(
            (
                preview.total_rows,
                preview.valid_rows,
                preview.errors.is_empty(),
            ),
            (1, 1, true),
            "unexpected errors: {:?}",
            preview.errors
        );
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
            ("1行不正", make_fund_csv(&[ROW_A, ROW_BAD_SHARES])),
            ("有効行0件", make_fund_csv(&[TOTAL_ROW])),
            ("データ行なし", make_fund_csv(&[])),
        ] {
            let err = FundBalanceDomain::upload_csv(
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
    }

    #[test]
    fn test_fund_balance_search_query_params_delegate_include_flags() {
        use crate::models::common::SearchParamsAccessor;
        let mut params = FundBalanceSearchQueryParams::default();
        assert!(!params.should_include_summary());
        assert!(!params.should_include_facets());

        params.search.include_summary = Some(true);
        params.search.include_facets = Some(true);
        assert!(params.should_include_summary());
        assert!(params.should_include_facets());
    }
}
