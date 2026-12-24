use crate::db::{Bind, Db, Executor, FromRow, Tx};
use crate::errors::ApiError;
use crate::models::common::{BulkCreateResponse, FacetOption, SearchFacets};
use crate::models::csv_import::CsvRowError;
use crate::models::dividend::{
    CreateDividendRequest, Dividend, DividendSearchQueryParams, DividendSummary,
};
use crate::services::csv::pipeline;
use crate::services::csv::pipeline::{CsvImport, CsvParserConfig, CsvTable};
use crate::services::csv::util;
use crate::services::csv::util::{CsvRowView, RowNumber};
use crate::services::domain::bulk;
use crate::services::domain::bulk::RowLimit;
use crate::services::domain::facets::{FacetKind, FacetOrder, FacetSlot, FacetSpec, GroupField};
use crate::services::domain::search::{AggregateResult, Search};
use crate::services::domain::search_filters;
use crate::services::domain::search_filters::{FilterField, SearchFilter};
use crate::services::domain::{Domain, WriteMode};
use rust_decimal::Decimal;
use shared::csv_columns;
use shared::value::UserId;
use std::fmt::Write;

/// 配当金ドメイン
pub struct DividendDomain;

const DIVIDEND_HASH_PARTS: &[&str] = &[
    "settlement_date::text",
    "product",
    "account",
    "security_code",
    "security_name",
    "unit_price::text",
    "shares::text",
    "dividends_before_tax::text",
    "taxes::text",
    "net_amount_received::text",
];
fn bulk_entries(items: &[CreateDividendRequest], user_id: UserId) -> Vec<bulk::BulkBind> {
    let user_ids = bulk::user_ids_for_bulk_insert(user_id, items.len());
    let settlement_dates: Vec<time::Date> = items.iter().map(|i| i.settlement_date).collect();
    let products: Vec<String> = items.iter().map(|i| i.product.clone()).collect();
    let accounts: Vec<String> = items
        .iter()
        .map(|i| i.account.as_str().to_owned())
        .collect();
    let security_codes: Vec<String> = items.iter().map(|i| i.security_code.clone()).collect();
    let security_names: Vec<String> = items.iter().map(|i| i.security_name.clone()).collect();
    let unit_prices: Vec<Decimal> = items.iter().map(|i| i.unit_price).collect();
    let shares: Vec<Decimal> = items.iter().map(|i| i.shares).collect();
    let dividends_before_taxes: Vec<Decimal> =
        items.iter().map(|i| i.dividends_before_tax).collect();
    let taxes: Vec<Decimal> = items.iter().map(|i| i.taxes).collect();
    let net_amounts: Vec<Decimal> = items.iter().map(|i| i.net_amount_received).collect();
    vec![
        bulk::BulkBind {
            name: "user_id",
            sql_type: "uuid",
            bind: Bind::from(user_ids),
        },
        bulk::BulkBind {
            name: "settlement_date",
            sql_type: "date",
            bind: Bind::from(settlement_dates),
        },
        bulk::BulkBind {
            name: "product",
            sql_type: "text",
            bind: Bind::from(products),
        },
        bulk::BulkBind {
            name: "account",
            sql_type: "text",
            bind: Bind::from(accounts),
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
            name: "unit_price",
            sql_type: "numeric",
            bind: Bind::decimal_vec(unit_prices),
        },
        bulk::BulkBind {
            name: "shares",
            sql_type: "numeric",
            bind: Bind::decimal_vec(shares),
        },
        bulk::BulkBind {
            name: "dividends_before_tax",
            sql_type: "numeric",
            bind: Bind::decimal_vec(dividends_before_taxes),
        },
        bulk::BulkBind {
            name: "taxes",
            sql_type: "numeric",
            bind: Bind::decimal_vec(taxes),
        },
        bulk::BulkBind {
            name: "net_amount_received",
            sql_type: "numeric",
            bind: Bind::decimal_vec(net_amounts),
        },
    ]
}

impl Domain for DividendDomain {
    const NAME: &'static str = "dividend";
    const TABLE: &'static str = "dividends";
    const WRITE_MODE: WriteMode = WriteMode::Append;
}

impl CsvImport for DividendDomain {
    type Row = CreateDividendRequest;
    const CSV_CONFIG: CsvParserConfig = CsvParserConfig {
        exclude_row_fn: None,
        // 証券会社の新形式は表題行が先頭に付くため、見出しは列名で検出する
        header_marker: Some(csv_columns::PAYMENT_DATE),
        restore_pre_header_heading: false,
    };

    fn transform_rows(table: &CsvTable) -> (Vec<Self::Row>, Vec<CsvRowError>) {
        pipeline::validate_csv_rows(table, transform_dividend_row)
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

const SUMMARY_SQL: &str = "SELECT COUNT(*) AS count, COALESCE(SUM(dividends_before_tax), 0) AS total_dividends_before_tax, \
     COALESCE(SUM(taxes), 0) AS total_taxes, \
     COALESCE(SUM(net_amount_received), 0) AS total_net_amount_received \
     FROM dividends";

const SLOT_PRODUCTS: i32 = 0;
const SLOT_ACCOUNTS: i32 = 1;
const SLOT_SECURITIES: i32 = 2;
const SLOT_YEARS: i32 = 3;
const SLOT_YEAR_MONTHS: i32 = 4;
const SLOT_TOTAL: i32 = 5;

impl DividendDomain {
    const fn aggregate_group_expr(spec: &FacetSpec) -> &'static str {
        match spec.kind {
            FacetKind::Group { field, .. } => field.as_sql_expr(),
            FacetKind::Security { .. } => "security_code",
        }
    }

    const fn aggregate_slot(slot: FacetSlot) -> i32 {
        match slot {
            FacetSlot::Products => SLOT_PRODUCTS,
            FacetSlot::Accounts => SLOT_ACCOUNTS,
            FacetSlot::Securities => SLOT_SECURITIES,
            FacetSlot::Years => SLOT_YEARS,
            FacetSlot::YearMonths => SLOT_YEAR_MONTHS,
            FacetSlot::Funds => unreachable!(),
        }
    }

    fn aggregate_select_sql() -> String {
        let mut cases = String::new();
        for spec in <Self as Search>::FACETS {
            let slot = Self::aggregate_slot(spec.slot);
            let expr = Self::aggregate_group_expr(spec);
            let _ = write!(cases, "WHEN GROUPING({expr}) = 0 THEN {slot} ");
        }
        let values: Vec<&str> = <Self as Search>::FACETS
            .iter()
            .map(Self::aggregate_group_expr)
            .collect();
        format!(
            "SELECT slot, value, value AS label, count, total_dividends_before_tax, total_taxes, total_net_amount_received FROM (SELECT CASE {cases}ELSE {SLOT_TOTAL} END AS slot, COALESCE({}) AS value, COUNT(*) AS count, COALESCE(SUM(dividends_before_tax), 0) AS total_dividends_before_tax, COALESCE(SUM(taxes), 0) AS total_taxes, COALESCE(SUM(net_amount_received), 0) AS total_net_amount_received FROM dividends",
            values.join(", ")
        )
    }

    fn aggregate_group_sql() -> String {
        let mut sets: Vec<String> = <Self as Search>::FACETS
            .iter()
            .map(|spec| format!("({})", Self::aggregate_group_expr(spec)))
            .collect();
        sets.push("()".to_string());
        format!(" GROUP BY GROUPING SETS ({})", sets.join(", "))
    }

    fn aggregate_order_sql() -> String {
        let mut desc = Vec::new();
        for spec in <Self as Search>::FACETS {
            if matches!(
                spec.kind,
                FacetKind::Group {
                    order: FacetOrder::Desc,
                    ..
                }
            ) {
                desc.push(Self::aggregate_slot(spec.slot).to_string());
            }
        }
        format!(
            " ) AS aggregates ORDER BY slot, CASE WHEN slot IN ({}) THEN value END DESC, value ASC",
            desc.join(", ")
        )
    }

    fn apply_latest_security_names(rows: &mut [DividendAggregateRow], names: &[(String, String)]) {
        let latest: std::collections::HashMap<&str, &str> = names
            .iter()
            .map(|(code, name)| (code.as_str(), name.as_str()))
            .collect();
        for row in rows.iter_mut() {
            if row.slot == SLOT_SECURITIES
                && let Some(value) = row.value.as_deref()
                && let Some(name) = latest.get(value)
            {
                row.label = Some((*name).to_string());
            }
        }
    }

    fn split_aggregate_rows(
        rows: Vec<DividendAggregateRow>,
        include_summary: bool,
        include_facets: bool,
    ) -> Result<(i64, Option<DividendSummary>, Option<SearchFacets>), ApiError> {
        let mut total = 0;
        let mut summary = None;
        let mut products = Vec::new();
        let mut accounts = Vec::new();
        let mut securities = Vec::new();
        let mut years = Vec::new();
        let mut year_months = Vec::new();
        for row in rows {
            if row.slot == SLOT_TOTAL {
                total = row.count;
                if include_summary {
                    summary = Some(DividendSummary {
                        total_dividends_before_tax: row.total_dividends_before_tax.0,
                        total_taxes: row.total_taxes.0,
                        total_net_amount_received: row.total_net_amount_received.0,
                    });
                }
            } else if include_facets {
                let option = FacetOption {
                    value: row.value.ok_or(crate::db::DbError::RowNotFound)?,
                    label: row.label.ok_or(crate::db::DbError::RowNotFound)?,
                    count: Some(row.count),
                };
                match row.slot {
                    SLOT_PRODUCTS => products.push(option),
                    SLOT_ACCOUNTS => accounts.push(option),
                    SLOT_SECURITIES => securities.push(option),
                    SLOT_YEARS => years.push(option),
                    SLOT_YEAR_MONTHS => year_months.push(option),
                    _ => {}
                }
            }
        }
        let facets = if include_facets {
            Some(SearchFacets {
                products: Some(products),
                accounts: Some(accounts),
                securities: Some(securities),
                funds: None,
                years: Some(years),
                year_months: Some(year_months),
            })
        } else {
            None
        };
        Ok((total, summary, facets))
    }
}

/// 銘柄 facet の最新名だけを取る問い合わせ。集計とは別に DISTINCT ON で最新行を選ぶ
const LATEST_SECURITY_NAME_SQL: &str =
    "SELECT DISTINCT ON (security_code) security_code, security_name FROM dividends";

struct DividendAggregateRow {
    slot: i32,
    value: Option<String>,
    label: Option<String>,
    count: i64,
    total_dividends_before_tax: crate::db::Numeric,
    total_taxes: crate::db::Numeric,
    total_net_amount_received: crate::db::Numeric,
}

impl FromRow for DividendAggregateRow {
    fn from_row(row: &crate::db::Row) -> Result<Self, crate::db::DbError> {
        Ok(Self {
            slot: row.try_get("slot")?,
            value: row.try_get("value")?,
            label: row.try_get("label")?,
            count: row.try_get("count")?,
            total_dividends_before_tax: row.try_get("total_dividends_before_tax")?,
            total_taxes: row.try_get("total_taxes")?,
            total_net_amount_received: row.try_get("total_net_amount_received")?,
        })
    }
}

impl Search for DividendDomain {
    type Data = Dividend;
    type Params = DividendSearchQueryParams;
    type Summary = DividendSummary;

    const COLUMNS: &'static str = "id, user_id, settlement_date, product, account, security_code, \
        security_name, unit_price, shares, dividends_before_tax, taxes, net_amount_received, \
        created_at";
    const ORDER_BY: &'static str = " ORDER BY settlement_date DESC, id DESC";
    const DATE_COLUMN: Option<&'static str> = Some("settlement_date");
    const FILTER_FIELDS: &'static [FilterField] = &[
        FilterField::Product,
        FilterField::Account,
        FilterField::SecurityCode,
        FilterField::SecurityName,
    ];
    const FACETS: &'static [FacetSpec] = &[
        FacetSpec::group(FacetSlot::Products, GroupField::Product, FacetOrder::Asc),
        FacetSpec::group(FacetSlot::Accounts, GroupField::Account, FacetOrder::Asc),
        FacetSpec::security(FacetSlot::Securities, "settlement_date DESC, id DESC"),
        FacetSpec::group(
            FacetSlot::Years,
            GroupField::SettlementDateYear,
            FacetOrder::Desc,
        ),
        FacetSpec::group(
            FacetSlot::YearMonths,
            GroupField::SettlementDateYearMonth,
            FacetOrder::Desc,
        ),
    ];

    fn filter_value(params: &DividendSearchQueryParams, field: FilterField) -> &Option<String> {
        match field {
            FilterField::Product => &params.product,
            FilterField::Account => &params.account,
            FilterField::SecurityCode => &params.security_code,
            FilterField::SecurityName => &params.security_name,
            _ => &search_filters::NO_FIELD,
        }
    }

    async fn fetch_summary(
        tx: &mut Tx,
        user_id: UserId,
        filter: &SearchFilter,
    ) -> Result<DividendSummary, ApiError> {
        Ok(Self::filtered_query(SUMMARY_SQL, user_id, filter)
            .build_query_as::<DividendSummary>()
            .fetch_one(&mut *tx)
            .await?)
    }

    async fn fetch_aggregates(
        tx: &mut Tx,
        user_id: UserId,
        filter: &SearchFilter,
        include_summary: bool,
        include_facets: bool,
    ) -> Result<AggregateResult<DividendSummary>, ApiError> {
        if !include_facets {
            if include_summary {
                let query = Self::filtered_query(SUMMARY_SQL, user_id, filter).build();
                let rows = (&*tx).query_rows(&query.sql, &query.params).await?;
                let row = rows.first().ok_or(crate::db::DbError::RowNotFound)?;
                let total = row.try_get("count").map_err(crate::db::DbError::from)?;
                return Ok((total, Some(DividendSummary::from_row(row)?), None));
            }
            let mut count_qb = Self::count_query(user_id, filter);
            let total: i64 = count_qb.build_query_scalar().fetch_one(&mut *tx).await?;
            return Ok((total, None, None));
        }
        let mut aggregate_qb = Self::filtered_query(Self::aggregate_select_sql(), user_id, filter);
        aggregate_qb.push(Self::aggregate_group_sql());
        aggregate_qb.push(Self::aggregate_order_sql());
        let mut rows = aggregate_qb
            .build_query_as::<DividendAggregateRow>()
            .fetch_all(&mut *tx)
            .await?;
        // 銘柄の最新名は集計とは別の DISTINCT ON で取り、Rust 側で上書きする
        // (ARRAY_AGG を GROUPING SETS 内で回すと全行ソートが重いため)
        let mut name_qb = Self::filtered_query(LATEST_SECURITY_NAME_SQL, user_id, filter);
        name_qb.push(" ORDER BY security_code, settlement_date DESC, id DESC");
        let names = name_qb
            .build_query_as::<(String, String)>()
            .fetch_all(&mut *tx)
            .await?;
        Self::apply_latest_security_names(&mut rows, &names);
        Self::split_aggregate_rows(rows, include_summary, include_facets)
    }
}

/// 配当金を一括追加（全件挿入）
/// 同一内容の行が複数ある場合も全件保存する。
///
/// 再アップロード防止:
///   content_hash + グローバル occurrence_index（user_id + content_hash 単位の通し番号）により
///   DB に既存の行と同一内容・同一順序の行はスキップされる。
pub async fn bulk_create(
    pool: &Db,
    user_id: UserId,
    items: &[CreateDividendRequest],
    limit: RowLimit,
) -> Result<BulkCreateResponse, ApiError> {
    let entries = bulk_entries(items, user_id);
    let columns_sql = bulk::bulk_columns_sql(&entries);
    let unnest_sql = bulk::unnest_params_sql(&entries);
    let user_param = bulk::scalar_user_param_sql(entries.len());
    let mut binds = bulk::bulk_binds(entries);
    binds.push(Bind::from(user_id));

    bulk::bulk_insert::<DividendDomain, _>(
        pool,
        user_id,
        items,
        limit,
        crate::db::query(
            bulk::dedup_insert_sql(
                "dividends",
                &columns_sql,
                &bulk::content_hash_expr(DIVIDEND_HASH_PARTS),
                &unnest_sql,
                &user_param,
            ),
            binds,
        ),
    )
    .await
}

// 証券会社CSVの新旧形式で表記が違う列の別名候補。先頭は欠落時エラーの正名
const COL_DATE: &[&str] = &[csv_columns::PAYMENT_DATE, csv_columns::PAYMENT_DATE_ALT];
const COL_SHARES: &[&str] = &[
    csv_columns::SHARES_DIVIDEND,
    csv_columns::SHARES_DIVIDEND_ALT,
];
const COL_BEFORE_TAX: &[&str] = &[csv_columns::BEFORE_TAX, csv_columns::BEFORE_TAX_ALT];
const COL_NET: &[&str] = &[csv_columns::NET, csv_columns::NET_ALT];
const COL_TAX_TOTAL: &str = csv_columns::TAX_TOTAL;
const COL_TAX_FOREIGN: &str = csv_columns::TAX_FOREIGN;
const COL_TAX_DOMESTIC: &str = csv_columns::TAX_DOMESTIC;

fn transform_dividend_row(
    row: &CsvRowView<'_>,
    row_num: RowNumber,
) -> Result<CreateDividendRequest, CsvRowError> {
    // 円限定の現仕様: 受取通貨が円以外の行は明示的な行エラーとして拒否する
    // 「円」「日本円」など表記ゆれを許容するため contains で判定する
    let received_currency = row.cell(csv_columns::CURRENCY).trim();
    if received_currency.is_empty() {
        return Err(CsvRowError {
            row: row_num.get(),
            message: "受取通貨が空です".to_string(),
        });
    }
    if !received_currency.contains('円') {
        return Err(CsvRowError {
            row: row_num.get(),
            message: format!("受取通貨: 円のみ取り込めます（{received_currency}）"),
        });
    }

    Ok(CreateDividendRequest {
        settlement_date: util::parse_required_date(row, row.resolve_col(COL_DATE), row_num)?,
        product: util::check_max_chars(
            util::parse_required_string(row, csv_columns::PRODUCT, row_num)?,
            csv_columns::PRODUCT,
            100,
            row_num,
        )?,
        account: util::parse_required_account(row, csv_columns::ACCOUNT, row_num)?,
        security_code: util::check_max_chars(
            util::parse_optional_string(row, csv_columns::SECURITY_CODE),
            csv_columns::SECURITY_CODE,
            10,
            row_num,
        )?,
        security_name: util::parse_required_normalized_string(
            row,
            csv_columns::SECURITY,
            200,
            row_num,
        )?,
        unit_price: util::parse_required_number(row, csv_columns::UNIT_PRICE, row_num)?,
        shares: util::parse_required_positive_number(row, row.resolve_col(COL_SHARES), row_num)?,
        dividends_before_tax: util::parse_required_number(
            row,
            row.resolve_col(COL_BEFORE_TAX),
            row_num,
        )?,
        taxes: parse_taxes(row, row_num)?,
        net_amount_received: util::parse_required_number(row, row.resolve_col(COL_NET), row_num)?,
    })
}

/// 税額。新形式では外国・国内の2列に分かれるため、税額合計が無いときは2列の和を取る
/// (いずれの列も無いファイルは税額合計の必須列エラーとする)
fn parse_taxes(row: &CsvRowView<'_>, row_num: RowNumber) -> Result<Decimal, CsvRowError> {
    util::parse_tax_total_or_parts(
        row,
        COL_TAX_TOTAL,
        COL_TAX_FOREIGN,
        COL_TAX_DOMESTIC,
        row_num,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::csv_import::CsvPreviewResponse;
    use crate::services::csv::pipeline::CsvImport;

    const HEADER: &str = csv_columns::DIVIDEND_HEADER;

    #[test]
    fn test_bulk_entries_match_columns() {
        let item = CreateDividendRequest {
            settlement_date: time::Date::from_calendar_date(2025, time::Month::December, 9)
                .unwrap(),
            product: "国内株式".to_string(),
            account: "特定".parse().unwrap(),
            security_code: "9908".to_string(),
            security_name: "架空リース".to_string(),
            unit_price: rust_decimal_macros::dec!(90),
            shares: rust_decimal_macros::dec!(200),
            dividends_before_tax: rust_decimal_macros::dec!(18000),
            taxes: rust_decimal_macros::dec!(3656),
            net_amount_received: rust_decimal_macros::dec!(14344),
        };
        let entries = bulk_entries(std::slice::from_ref(&item), UserId::default());
        bulk::assert_entries_match_names_and_types(
            &entries,
            &[
                "user_id",
                "settlement_date",
                "product",
                "account",
                "security_code",
                "security_name",
                "unit_price",
                "shares",
                "dividends_before_tax",
                "taxes",
                "net_amount_received",
            ],
        );
        assert_eq!(DIVIDEND_HASH_PARTS.len(), entries.len() - 1);
    }

    #[test]
    fn test_aggregate_sql_matches_legacy_grouping_sets() {
        assert_eq!(
            DividendDomain::aggregate_select_sql(),
            "SELECT slot, value, value AS label, count, total_dividends_before_tax, total_taxes, total_net_amount_received FROM (SELECT CASE WHEN GROUPING(product) = 0 THEN 0 WHEN GROUPING(account) = 0 THEN 1 WHEN GROUPING(security_code) = 0 THEN 2 WHEN GROUPING(EXTRACT(YEAR FROM settlement_date)::integer::text) = 0 THEN 3 WHEN GROUPING(TO_CHAR(settlement_date, 'YYYY-MM')) = 0 THEN 4 ELSE 5 END AS slot, COALESCE(product, account, security_code, EXTRACT(YEAR FROM settlement_date)::integer::text, TO_CHAR(settlement_date, 'YYYY-MM')) AS value, COUNT(*) AS count, COALESCE(SUM(dividends_before_tax), 0) AS total_dividends_before_tax, COALESCE(SUM(taxes), 0) AS total_taxes, COALESCE(SUM(net_amount_received), 0) AS total_net_amount_received FROM dividends"
        );
        assert_eq!(
            DividendDomain::aggregate_group_sql(),
            " GROUP BY GROUPING SETS ((product), (account), (security_code), (EXTRACT(YEAR FROM settlement_date)::integer::text), (TO_CHAR(settlement_date, 'YYYY-MM')), ())"
        );
        assert_eq!(
            DividendDomain::aggregate_order_sql(),
            " ) AS aggregates ORDER BY slot, CASE WHEN slot IN (3, 4) THEN value END DESC, value ASC"
        );
    }

    #[test]
    fn test_aggregate_slots_follow_facet_declaration() {
        let slots: Vec<i32> = <DividendDomain as Search>::FACETS
            .iter()
            .map(|spec| DividendDomain::aggregate_slot(spec.slot))
            .collect();
        assert_eq!(
            slots,
            [
                SLOT_PRODUCTS,
                SLOT_ACCOUNTS,
                SLOT_SECURITIES,
                SLOT_YEARS,
                SLOT_YEAR_MONTHS
            ]
        );
    }

    #[test]
    #[should_panic(expected = "internal error: entered unreachable code")]
    fn aggregate_slot_funds_is_unreachable() {
        let _ = DividendDomain::aggregate_slot(crate::services::domain::facets::FacetSlot::Funds);
    }

    fn aggregate_row(
        slot: i32,
        value: Option<&str>,
        label: Option<&str>,
        count: i64,
    ) -> DividendAggregateRow {
        DividendAggregateRow {
            slot,
            value: value.map(str::to_string),
            label: label.map(str::to_string),
            count,
            total_dividends_before_tax: crate::db::Numeric(rust_decimal_macros::dec!(1000)),
            total_taxes: crate::db::Numeric(rust_decimal_macros::dec!(200)),
            total_net_amount_received: crate::db::Numeric(rust_decimal_macros::dec!(800)),
        }
    }

    #[test]
    fn apply_latest_security_names_overwrites_securities_label_only() {
        let mut rows = vec![
            aggregate_row(SLOT_SECURITIES, Some("9908"), Some("old"), 2),
            aggregate_row(SLOT_PRODUCTS, Some("国内株式"), Some("国内株式"), 2),
            aggregate_row(SLOT_SECURITIES, Some("9999"), Some("old9999"), 1),
        ];
        let names = vec![("9908".to_string(), "new".to_string())];
        DividendDomain::apply_latest_security_names(&mut rows, &names);
        assert_eq!(rows[0].label.as_deref(), Some("new"));
        assert_eq!(rows[1].label.as_deref(), Some("国内株式"));
        assert_eq!(rows[2].label.as_deref(), Some("old9999"));
    }

    #[test]
    fn split_aggregate_rows_builds_total_summary_and_facets() {
        let rows = vec![
            aggregate_row(SLOT_TOTAL, None, None, 5),
            aggregate_row(SLOT_PRODUCTS, Some("国内株式"), Some("国内株式"), 3),
            aggregate_row(SLOT_ACCOUNTS, Some("特定"), Some("特定"), 2),
            aggregate_row(SLOT_SECURITIES, Some("9908"), Some("new"), 2),
            aggregate_row(SLOT_YEARS, Some("2025"), Some("2025"), 2),
            aggregate_row(SLOT_YEAR_MONTHS, Some("2025-12"), Some("2025-12"), 1),
            aggregate_row(99, Some("unknown"), Some("unknown"), 1),
        ];
        let (total, summary, facets) =
            DividendDomain::split_aggregate_rows(rows, true, true).unwrap();
        assert_eq!(total, 5);
        let summary = summary.unwrap();
        assert_eq!(
            (
                summary.total_dividends_before_tax,
                summary.total_taxes,
                summary.total_net_amount_received
            ),
            (
                rust_decimal_macros::dec!(1000),
                rust_decimal_macros::dec!(200),
                rust_decimal_macros::dec!(800)
            )
        );
        let facets = facets.unwrap();
        assert_eq!(
            facets.products.unwrap(),
            vec![FacetOption {
                value: "国内株式".to_string(),
                label: "国内株式".to_string(),
                count: Some(3),
            }]
        );
        assert_eq!(
            facets.accounts.unwrap(),
            vec![FacetOption {
                value: "特定".to_string(),
                label: "特定".to_string(),
                count: Some(2),
            }]
        );
        assert_eq!(
            facets.securities.unwrap(),
            vec![FacetOption {
                value: "9908".to_string(),
                label: "new".to_string(),
                count: Some(2),
            }]
        );
        assert_eq!(
            facets.years.unwrap(),
            vec![FacetOption {
                value: "2025".to_string(),
                label: "2025".to_string(),
                count: Some(2),
            }]
        );
        assert_eq!(
            facets.year_months.unwrap(),
            vec![FacetOption {
                value: "2025-12".to_string(),
                label: "2025-12".to_string(),
                count: Some(1),
            }]
        );
    }

    #[test]
    fn split_aggregate_rows_respects_include_flags() {
        let rows = vec![
            aggregate_row(SLOT_TOTAL, None, None, 5),
            aggregate_row(SLOT_PRODUCTS, Some("国内株式"), Some("国内株式"), 3),
        ];
        let (total, summary, facets) =
            DividendDomain::split_aggregate_rows(rows, true, false).unwrap();
        assert_eq!(total, 5);
        assert!(summary.is_some());
        assert!(facets.is_none());
        let rows = vec![
            aggregate_row(SLOT_TOTAL, None, None, 5),
            aggregate_row(SLOT_PRODUCTS, Some("国内株式"), Some("国内株式"), 3),
        ];
        let (total, summary, facets) =
            DividendDomain::split_aggregate_rows(rows, false, true).unwrap();
        assert_eq!(total, 5);
        assert!(summary.is_none());
        assert_eq!(facets.unwrap().products.unwrap().len(), 1);
    }

    fn preview_from_lines(lines: &[&str]) -> CsvPreviewResponse<CreateDividendRequest> {
        DividendDomain::preview_csv(lines.join("\n").as_bytes()).unwrap()
    }

    #[test]
    fn test_preview_csv_basic() {
        let preview = preview_from_lines(&[
            HEADER,
            "\"2025/12/09\",\"国内株式\",\"特定・一般\",\"9908\",\"架空リース\",\"円\",\"90.00\",\"200\",\"18,000\",\"3,656\",\"14,344\"",
            "\"2025/12/10\",\"国内株式\",\"特定・一般\",\"9907\",\"架空フィナンシャル・グループ\",\"円\",\"50.00\",\"300\",\"15,000\",\"3,047\",\"11,953\"",
        ]);
        assert_eq!(
            (
                preview.total_rows,
                preview.valid_rows,
                preview.errors.is_empty(),
                preview.rows.len(),
            ),
            (2, 2, true, 2)
        );

        assert!(matches!(
            DividendDomain::preview_csv(b""),
            Err(ApiError::Csv(_))
        ));

        let preview = preview_from_lines(&[
            HEADER,
            "\"2025/12/09\",\"国内株式\",\"特定・一般\",\"\",\"A B C D\",\"円\",\"90.00\",\"200\",\"18000\",\"3656\",\"14344\"",
        ]);
        assert_eq!(
            (
                preview.valid_rows,
                preview.rows[0].security_code.as_str(),
                preview.rows[0].security_name.as_str(),
            ),
            (1, "", "ABCD")
        );

        for (header, row, expected_message) in [
            (
                "入金日,商品,口座,銘柄コード,受取通貨,単価[円/現地通貨],数量[株/口],配当・分配金合計（税引前）[円/現地通貨],税額合計[円/現地通貨],受取金額[円/現地通貨]",
                "\"2025/12/09\",\"国内株式\",\"特定・一般\",\"9908\",\"円\",\"90.00\",\"200\",\"18,000\",\"3,656\",\"14,344\"",
                csv_columns::SECURITY,
            ),
            (
                HEADER,
                "\"2025/13/09\",\"国内株式\",\"特定・一般\",\"9908\",\"架空リース\",\"円\",\"90.00\",\"200\",\"18000\",\"3656\",\"14344\"",
                csv_columns::PAYMENT_DATE,
            ),
        ] {
            let preview = preview_from_lines(&[header, row]);
            assert_eq!(
                (
                    preview.total_rows,
                    preview.valid_rows,
                    matches!(preview.errors.as_slice(), [error] if error.message.contains(expected_message)),
                ),
                (1, 0, true)
            );
        }
    }

    #[test]
    fn test_preview_csv_rejects_nonpositive_shares() {
        // 数量が 0 以下は DB の CHECK 制約に当たるため行エラーにする
        // (一括登録全体の失敗にせず原因の行番号を返す)
        for shares in ["0", "-5"] {
            let preview = preview_from_lines(&[
                HEADER,
                &format!(
                    "\"2025/12/09\",\"国内株式\",\"特定・一般\",\"9908\",\"架空リース\",\"円\",\"90.00\",\"{shares}\",\"18,000\",\"3,656\",\"14,344\""
                ),
            ]);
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

    #[test]
    fn test_preview_csv_rejects_non_jpy_currency() {
        for currency in ["円", "日本円"] {
            let preview = preview_from_lines(&[
                HEADER,
                &format!(
                    "\"2025/12/09\",\"国内株式\",\"特定・一般\",\"9908\",\"架空リース\",\"{currency}\",\"90.00\",\"200\",\"18,000\",\"3,656\",\"14,344\""
                ),
            ]);
            assert_eq!((preview.valid_rows, preview.errors.len()), (1, 0));
        }

        let preview = preview_from_lines(&[
            HEADER,
            "\"2025/12/09\",\"外国株式\",\"特定・一般\",\"AAPL\",\"アップル\",\"米ドル\",\"200.00\",\"10\",\"1,000\",\"100\",\"900\"",
        ]);
        assert_eq!(
            (
                preview.total_rows,
                preview.valid_rows,
                preview.errors.len(),
                preview.errors[0].row,
                preview.errors[0].message.contains("米ドル"),
            ),
            (1, 0, 1, 1, true)
        );

        // 通貨混合では円の行だけが残り、外貨行は合計の対象に混ざらない
        let preview = preview_from_lines(&[
            HEADER,
            "\"2025/12/09\",\"国内株式\",\"特定・一般\",\"9908\",\"架空リース\",\"円\",\"90.00\",\"200\",\"18,000\",\"3,656\",\"14,344\"",
            "\"2025/12/09\",\"外国株式\",\"特定・一般\",\"AAPL\",\"アップル\",\"米ドル\",\"200.00\",\"10\",\"1,000\",\"100\",\"900\"",
        ]);
        assert_eq!(
            (
                preview.total_rows,
                preview.valid_rows,
                preview.errors.len(),
                preview.errors[0].row,
            ),
            (2, 1, 1, 2)
        );
        assert_eq!(preview.rows[0].security_code.as_str(), "9908");
    }

    #[test]
    fn test_preview_csv_new_format_fixture() {
        // 表題行つき・列名変更・税額2列の新形式(Shift-JIS)。架空データの fixture
        let preview = DividendDomain::preview_csv(include_bytes!(
            "../../tests/fixtures/dividend-new-format.csv"
        ))
        .unwrap();
        assert_eq!(
            (
                preview.total_rows,
                preview.valid_rows,
                preview.errors.is_empty()
            ),
            (5, 5, true)
        );
        let last = &preview.rows[4];
        assert_eq!(last.security_code.as_str(), "9931");
        // 税額は 外国税額500 + 国内税額2,031
        assert_eq!(last.taxes, rust_decimal_macros::dec!(2531));
        assert_eq!(last.net_amount_received, rust_decimal_macros::dec!(7469));
    }

    #[test]
    fn test_preview_csv_title_line_before_old_header() {
        // 表題行があっても旧列名のファイルは取り込める
        let preview = preview_from_lines(&[
            "配当金・分配金・利金一覧",
            HEADER,
            "\"2025/12/09\",\"国内株式\",\"特定・一般\",\"9908\",\"架空リース\",\"円\",\"90.00\",\"200\",\"18,000\",\"3,656\",\"14,344\"",
        ]);
        assert_eq!(
            (
                preview.total_rows,
                preview.valid_rows,
                preview.errors.is_empty()
            ),
            (1, 1, true)
        );
    }

    #[test]
    fn test_preview_csv_without_header_fails_with_single_error() {
        // 見出し行が見つからないときは行エラーではなくファイル全体で1件のエラー
        let result = DividendDomain::preview_csv("商品,口座\n\"国内株式\",\"特定\"".as_bytes());
        assert!(matches!(
            result,
            Err(ApiError::Csv(crate::errors::CsvError::HeaderNotFound(_)))
        ));
    }

    #[test]
    fn test_preview_csv_empty_currency_message() {
        // 受取通貨が空のときは値を括弧に入れない専用メッセージにする
        let preview = preview_from_lines(&[
            HEADER,
            "\"2025/12/09\",\"国内株式\",\"特定・一般\",\"9908\",\"架空リース\",\"\",\"90.00\",\"200\",\"18,000\",\"3,656\",\"14,344\"",
        ]);
        assert_eq!(
            (
                preview.valid_rows,
                preview.errors.len(),
                preview.errors[0].message.as_str(),
            ),
            (0, 1, "受取通貨が空です")
        );
    }
}
