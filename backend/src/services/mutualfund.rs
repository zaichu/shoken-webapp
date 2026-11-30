use crate::db::{Bind, Db, Tx};
use crate::errors::ApiError;
use crate::models::common::BulkCreateResponse;
use crate::models::csv_import::CsvRowError;
use crate::models::mutualfund::{
    CreateMutualfundRequest, Mutualfund, MutualfundSearchQueryParams, MutualfundSummary,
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
use shared::value::UserId;

/// 投資信託ドメイン
pub struct MutualfundDomain;

const MUTUALFUND_HASH_PARTS: &[&str] = &[
    "trade_date::text",
    "settlement_date::text",
    "fund_name",
    "COALESCE(dividends, '')",
    "account",
    "shares::text",
    "exchange_rate::text",
    "cancellation_unit_price_yen::text",
    "cancellation_amount_yen::text",
    "average_acquisition_price_yen::text",
    "realized_profit_and_loss::text",
    "taxes::text",
    "realized_profit_and_loss_after_tax::text",
];
const MUTUALFUND_COLUMNS: &[bulk::BulkColumn] = &[
    bulk::BulkColumn {
        name: "user_id",
        sql_type: "uuid",
    },
    bulk::BulkColumn {
        name: "trade_date",
        sql_type: "date",
    },
    bulk::BulkColumn {
        name: "settlement_date",
        sql_type: "date",
    },
    bulk::BulkColumn {
        name: "fund_name",
        sql_type: "text",
    },
    bulk::BulkColumn {
        name: "dividends",
        sql_type: "text",
    },
    bulk::BulkColumn {
        name: "account",
        sql_type: "text",
    },
    bulk::BulkColumn {
        name: "shares",
        sql_type: "numeric",
    },
    bulk::BulkColumn {
        name: "exchange_rate",
        sql_type: "numeric",
    },
    bulk::BulkColumn {
        name: "cancellation_unit_price_yen",
        sql_type: "numeric",
    },
    bulk::BulkColumn {
        name: "cancellation_amount_yen",
        sql_type: "numeric",
    },
    bulk::BulkColumn {
        name: "average_acquisition_price_yen",
        sql_type: "numeric",
    },
    bulk::BulkColumn {
        name: "realized_profit_and_loss",
        sql_type: "numeric",
    },
    bulk::BulkColumn {
        name: "taxes",
        sql_type: "numeric",
    },
    bulk::BulkColumn {
        name: "realized_profit_and_loss_after_tax",
        sql_type: "numeric",
    },
];

impl Domain for MutualfundDomain {
    const NAME: &'static str = "mutualfund";
    const TABLE: &'static str = "mutualfunds";
    const WRITE_MODE: WriteMode = WriteMode::Append;
}

impl CsvImport for MutualfundDomain {
    type Row = CreateMutualfundRequest;
    const CSV_CONFIG: CsvParserConfig = CsvParserConfig {
        skip_header_rows: 0,
        exclude_row_fn: None,
        header_marker: None,
        restore_pre_header_heading: false,
    };

    fn transform_rows(table: &CsvTable) -> (Vec<Self::Row>, Vec<CsvRowError>) {
        pipeline::validate_csv_rows(table, transform_mutualfund_row)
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

const SUMMARY_SQL: &str = "SELECT COALESCE(SUM(realized_profit_and_loss), 0) AS total_realized_profit_and_loss, \
     COALESCE(SUM(taxes), 0) AS total_taxes, \
     COALESCE(SUM(realized_profit_and_loss_after_tax), 0) AS total_realized_profit_and_loss_after_tax \
     FROM mutualfunds";

impl Search for MutualfundDomain {
    type Data = Mutualfund;
    type Params = MutualfundSearchQueryParams;
    type Summary = MutualfundSummary;

    const COLUMNS: &'static str = "id, user_id, trade_date, settlement_date, fund_name, dividends, \
        account, shares, exchange_rate, cancellation_unit_price_yen, cancellation_amount_yen, \
        average_acquisition_price_yen, realized_profit_and_loss, taxes, \
        realized_profit_and_loss_after_tax, created_at";
    const ORDER_BY: &'static str = " ORDER BY trade_date DESC, id DESC";
    const DATE_COLUMN: Option<&'static str> = Some("trade_date");
    const FILTER_FIELDS: &'static [FilterField] = &[
        FilterField::Account,
        FilterField::FundName,
        FilterField::Dividends,
    ];
    const FACETS: &'static [FacetSpec] = &[
        FacetSpec::group(FacetSlot::Accounts, GroupField::Account, FacetOrder::Asc),
        FacetSpec::group(FacetSlot::Funds, GroupField::FundName, FacetOrder::Asc),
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

    fn filter_value(params: &MutualfundSearchQueryParams, field: FilterField) -> &Option<String> {
        match field {
            FilterField::Account => &params.account,
            FilterField::FundName => &params.fund_name,
            FilterField::Dividends => &params.dividends,
            _ => &search_filters::NO_FIELD,
        }
    }

    /// 検索条件全体の summary を算出する（ページ内だけでなく検索条件全体の合計）
    async fn fetch_summary(
        tx: &mut Tx,
        user_id: UserId,
        filter: &SearchFilter,
    ) -> Result<MutualfundSummary, ApiError> {
        Ok(Self::filtered_query(SUMMARY_SQL, user_id, filter)
            .build_query_as::<MutualfundSummary>()
            .fetch_one(&mut *tx)
            .await?)
    }
}

/// 投資信託を一括追加（全件挿入）
/// 同一内容の行が複数ある場合も全件保存する。
///
/// 再アップロード防止:
///   content_hash + グローバル occurrence_index（user_id + content_hash 単位の通し番号）により
///   DB に既存の行と同一内容・同一順序の行はスキップされる。
pub async fn bulk_create(
    pool: &Db,
    user_id: UserId,
    items: &[CreateMutualfundRequest],
    limit: RowLimit,
) -> Result<BulkCreateResponse, ApiError> {
    let user_ids = bulk::user_ids_for_bulk_insert(user_id, items.len());
    let trade_dates: Vec<time::Date> = items.iter().map(|i| i.trade_date).collect();
    let settlement_dates: Vec<time::Date> = items.iter().map(|i| i.settlement_date).collect();
    let fund_names: Vec<String> = items.iter().map(|i| i.fund_name.clone()).collect();
    let dividends: Vec<Option<String>> = items.iter().map(|i| i.dividends.clone()).collect();
    let accounts: Vec<String> = items
        .iter()
        .map(|i| i.account.as_str().to_owned())
        .collect();
    let shares: Vec<Decimal> = items.iter().map(|i| i.shares).collect();
    let exchange_rates: Vec<Decimal> = items.iter().map(|i| i.exchange_rate).collect();
    let cancellation_unit_prices: Vec<Decimal> = items
        .iter()
        .map(|i| i.cancellation_unit_price_yen)
        .collect();
    let cancellation_amounts: Vec<Decimal> =
        items.iter().map(|i| i.cancellation_amount_yen).collect();
    let avg_acquisition_prices: Vec<Decimal> = items
        .iter()
        .map(|i| i.average_acquisition_price_yen)
        .collect();
    let realized_pls: Vec<Decimal> = items.iter().map(|i| i.realized_profit_and_loss).collect();
    let taxes: Vec<Decimal> = items.iter().map(|i| i.taxes).collect();
    let realized_pls_after_tax: Vec<Decimal> = items
        .iter()
        .map(|i| i.realized_profit_and_loss_after_tax)
        .collect();
    let columns_sql = bulk::bulk_columns_sql(MUTUALFUND_COLUMNS);
    let unnest_sql = bulk::unnest_params_sql(MUTUALFUND_COLUMNS);
    let user_param = bulk::scalar_user_param_sql(MUTUALFUND_COLUMNS);

    bulk::bulk_insert::<MutualfundDomain, _>(
        pool,
        user_id,
        items,
        limit,
        crate::db::query(
            bulk::dedup_insert_sql(
                "mutualfunds",
                &columns_sql,
                &bulk::content_hash_expr(MUTUALFUND_HASH_PARTS),
                &unnest_sql,
                &user_param,
            ),
            vec![
                Bind::from(user_ids),
                Bind::from(trade_dates),
                Bind::from(settlement_dates),
                Bind::from(fund_names),
                Bind::from(dividends),
                Bind::from(accounts),
                Bind::decimal_vec(shares),
                Bind::decimal_vec(exchange_rates),
                Bind::decimal_vec(cancellation_unit_prices),
                Bind::decimal_vec(cancellation_amounts),
                Bind::decimal_vec(avg_acquisition_prices),
                Bind::decimal_vec(realized_pls),
                Bind::decimal_vec(taxes),
                Bind::decimal_vec(realized_pls_after_tax),
                Bind::from(user_id),
            ],
        ),
    )
    .await
}

fn transform_mutualfund_row(
    row: &CsvRowView<'_>,
    row_num: RowNumber,
) -> Result<CreateMutualfundRequest, CsvRowError> {
    let trade_date = util::parse_required_date(row, "約定日", row_num)?;
    let settlement_date = util::parse_required_date(row, "受渡日", row_num)?;
    let (account, realized_pnl, tax) =
        util::parse_account_pnl_with_taxes(row, "口座", "実現損益［円］", row_num)?;
    let dividends_raw = row.cell("分配金");
    let dividends = if dividends_raw.trim().is_empty() {
        None
    } else {
        Some(dividends_raw.to_string())
    };
    Ok(CreateMutualfundRequest {
        trade_date,
        settlement_date,
        fund_name: util::check_max_chars(
            util::parse_required_string(row, "ファンド名", row_num)?,
            "ファンド名",
            300,
            row_num,
        )?,
        dividends,
        account,
        shares: util::parse_required_positive_number(row, "数量[口]", row_num)?,
        exchange_rate: util::parse_required_number(row, "為替レート［円］", row_num)?,
        cancellation_unit_price_yen: util::parse_required_number(row, "解約単価［円］", row_num)?,
        cancellation_amount_yen: util::parse_required_number(row, "解約額［円］", row_num)?,
        average_acquisition_price_yen: util::parse_required_number(
            row,
            "平均取得価額［円］",
            row_num,
        )?,
        realized_profit_and_loss: realized_pnl,
        taxes: tax.taxes,
        realized_profit_and_loss_after_tax: tax.realized_profit_and_loss_after_tax,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::services::csv::pipeline::CsvImport;

    #[test]
    fn test_bulk_columns_match_unnest_and_hash() {
        assert_eq!(MUTUALFUND_COLUMNS.len(), 14);
        assert_eq!(MUTUALFUND_COLUMNS[0].name, "user_id");
        assert_eq!(
            bulk::bulk_columns_sql(MUTUALFUND_COLUMNS)
                .split(", ")
                .count(),
            MUTUALFUND_COLUMNS.len()
        );
        assert_eq!(
            bulk::unnest_params_sql(MUTUALFUND_COLUMNS)
                .matches('$')
                .count(),
            MUTUALFUND_COLUMNS.len()
        );
        assert_eq!(
            bulk::scalar_user_param_sql(MUTUALFUND_COLUMNS),
            format!("${}::uuid", MUTUALFUND_COLUMNS.len() + 1)
        );
        assert_eq!(MUTUALFUND_HASH_PARTS.len(), MUTUALFUND_COLUMNS.len() - 1);
    }

    #[test]
    fn test_preview_csv_basic() {
        let csv = format!(
            "{}\n\"2022/10/28\",\"2022/11/2\",\"架空インデックス 米国株式\",\"再投資型\",\"特定\",\"解約\",\"3,000,000\",\"-\",\"12,000\",\"3,600,000\",\"10,000.00\",\"600,000\"",
            shared::csv_columns::MUTUALFUND_HEADER
        );
        let preview = MutualfundDomain::preview_csv(csv.as_bytes()).unwrap();
        assert_eq!(
            (
                preview.total_rows,
                preview.valid_rows,
                preview.rows.len(),
                preview.errors.is_empty(),
                matches!(MutualfundDomain::preview_csv(b""), Err(ApiError::Csv(_)))
            ),
            (1, 1, 1, true, true)
        );
        let csv = format!(
            "{}\n\"2022/10/28\",\"2022/11/2\",\"架空インデックス\",\"\",\"特定\",\"解約\",\"1000\",\"1\",\"12000\",\"12000000\",\"10000\",\"600000\"",
            shared::csv_columns::MUTUALFUND_HEADER
        );
        let preview = MutualfundDomain::preview_csv(csv.as_bytes()).unwrap();
        assert_eq!(
            (preview.valid_rows, preview.rows[0].dividends.is_none()),
            (1, true)
        );
    }

    #[test]
    fn test_preview_csv_rejects_nonpositive_shares() {
        // 数量が 0 以下は DB の CHECK 制約に当たるため行エラーにする
        // (一括登録全体の失敗にせず原因の行番号を返す)
        for shares in ["0", "-5"] {
            let csv = format!(
                "{}\n\"2022/10/28\",\"2022/11/2\",\"架空インデックス 米国株式\",\"再投資型\",\"特定\",\"解約\",\"{shares}\",\"1\",\"12000\",\"12000000\",\"10000\",\"600000\"",
                shared::csv_columns::MUTUALFUND_HEADER
            );
            let preview = MutualfundDomain::preview_csv(csv.as_bytes()).unwrap();
            assert_eq!(
                (
                    preview.total_rows,
                    preview.valid_rows,
                    preview.errors.len(),
                    preview
                        .errors
                        .first()
                        .is_some_and(|error| error.message.contains("0より大きい値")),
                ),
                (1, 0, 1, true),
                "shares={shares}"
            );
        }
    }
}
