use crate::db::{Bind, Db, DbError, FromRow, Numeric, QueryBuilder, Row};
use crate::errors::ApiError;
use crate::models::common::SearchQueryParams;
use crate::services::domain::{search, search_filters};
use shared::security_performance::{
    AccountPerformance, SecurityPerformanceResponse, SettlementTax,
};
use shared::value::UserId;
use shared::{fund_name, tax};
use tokio_postgres::types::Json;

impl FromRow for SecurityPerformanceResponse {
    fn from_row(row: &Row) -> Result<Self, DbError> {
        Ok(Self {
            account_rows: row
                .try_get::<_, Json<Vec<AccountPerformance>>>("account_rows")?
                .0,
            available_years: row.try_get("available_years")?,
            selected_year_tax: row
                .try_get::<_, Option<Json<SettlementTax>>>("selected_year_tax")?
                .map(|tax| tax.0),
            current_year_taxable_realized_pnl: row.try_get::<_, Numeric>("taxable_pnl")?.0,
            current_year_taxable_dividends: row.try_get::<_, Numeric>("taxable_dividends")?.0,
            next_year_taxable_realized_pnl: Some(row.try_get::<_, Numeric>("next_taxable_pnl")?.0),
            next_year_taxable_dividends: Some(
                row.try_get::<_, Numeric>("next_taxable_dividends")?.0,
            ),
        })
    }
}

pub async fn list(pool: &Db, user_id: UserId) -> Result<SecurityPerformanceResponse, ApiError> {
    list_for_period(pool, user_id, &SearchQueryParams::default()).await
}

fn calendar_year(period: &search_filters::DateAxisFilter) -> Option<i32> {
    if period.date_eq.is_some() || period.year_month_range.is_some() {
        return None;
    }
    if let Some((start, end)) = period.year_range {
        let last_day = end.previous_day()?;
        return (period.date_from.is_none_or(|from| from <= start)
            && period.date_to.is_none_or(|to| to >= last_day))
        .then_some(start.year());
    }
    let (start, end) = (period.date_from?, period.date_to?);
    (start.ordinal() == 1
        && start.year() == end.year()
        && end.month() == time::Month::December
        && end.day() == 31)
        .then_some(start.year())
}

pub async fn list_for_period(
    pool: &Db,
    user_id: UserId,
    params: &SearchQueryParams,
) -> Result<SecurityPerformanceResponse, ApiError> {
    let period = search_filters::DateAxisFilter::try_from(params)?;
    let mut qb = QueryBuilder::new("");
    search::push_taxed_trades(&mut qb, user_id);
    qb.push(", fund_aliases AS (
        SELECT DISTINCT fund_name_normalize(alias) AS alias_key, ")
        .push_bind(fund_name::CURRENT)
        .push(" AS current_name FROM unnest(")
        .push_bind(fund_name::aliases().map(str::to_owned).to_vec())
        .push(") AS names(alias)
    ), this_year AS (
        SELECT EXTRACT(YEAR FROM now() AT TIME ZONE 'Asia/Tokyo') AS year, ")
        .push_bind(Bind::opt(calendar_year(&period)))
        .push("::int AS selected_year
    ), sales AS (
        SELECT kind, COALESCE(security_code, fund_name_normalize(COALESCE(current_name, fund_name))) AS key,
               COALESCE(security_name, current_name, fund_name) AS security_name,
               regexp_replace(account, '口座$', '') AS account_key, trade_date, tax_date, tax_group,
               COALESCE(proceeds, cancellation_amount_yen) AS gross_sales, realized_profit_and_loss, taxes
        FROM taxed
        LEFT JOIN fund_aliases ON alias_key = fund_name_normalize(fund_name)
    ), receipts AS (
        SELECT CASE product WHEN '投資信託' THEN 'mutual_fund' WHEN '国内株式' THEN 'domestic_stock' END AS kind,
               CASE WHEN product = '投資信託' THEN fund_name_normalize(COALESCE(current_name, security_name))
                    ELSE security_code END AS key,
               COALESCE(current_name, security_name) AS security_name, regexp_replace(account, '口座$', '') AS account_key,
               settlement_date, dividends_before_tax, taxes, net_amount_received,
               POSITION(")
        .push_bind(tax::SPECIFIC_ACCOUNT_KEYWORD)
        .push(" IN account) > 0 AS is_specific
        FROM dividends
        LEFT JOIN fund_aliases ON product = '投資信託' AND alias_key = fund_name_normalize(security_name)
        WHERE user_id = ")
        .push_bind(user_id)
        .push("), rate AS (SELECT ")
        .push_bind(tax::TAX_RATE)
        .push(format!("::numeric AS value), estimated_receipts AS (
        SELECT *,
               CASE WHEN NOT is_specific OR taxes NOT BETWEEN 0 AND full_tax THEN NULL
                    WHEN kind = 'mutual_fund' AND net_amount_received <> dividends_before_tax - taxes THEN NULL
                    WHEN taxes = 0 THEN 0
                    WHEN kind = 'mutual_fund' AND taxes >= full_tax - 1 THEN dividends_before_tax
                    WHEN kind = 'mutual_fund' THEN LEAST(dividends_before_tax, inferred_amount)
                    WHEN kind = 'domestic_stock' AND taxes >= full_tax - 1 THEN inferred_amount
               END AS taxable_amount
        FROM (
            SELECT receipts.*, FLOOR(dividends_before_tax * rate.value) AS full_tax,
                   FLOOR(taxes / rate.value) AS inferred_amount
            FROM receipts CROSS JOIN rate
        ) amounts
    ), balances AS (
        SELECT 'domestic_stock' AS kind, security_code AS key, security_name, account, shares,
               total_purchase_amount, price_as_of, balance_as_of, created_at,
               CASE WHEN {priced} THEN current_price END AS unit_price,
               CASE WHEN {priced} THEN {market} END AS market_value
        FROM asset_balances_view WHERE user_id = ", priced = shared::price::available_sql("current_price"),
        market = shared::price::STOCK_MARKET_YEN_SQL))
        .push_bind(user_id)
        .push(format!("
        UNION ALL
        SELECT 'mutual_fund', fund_name_normalize(COALESCE(current_name, fund_name)),
               COALESCE(current_name, fund_name), account, shares,
               total_purchase_amount, confirmed_price_as_of, balance_as_of, created_at,
               CASE WHEN {priced} THEN base_price END,
               CASE WHEN {priced} THEN market_value END
        FROM fund_balances_view
        LEFT JOIN fund_aliases ON alias_key = fund_name_normalize(fund_name)
        WHERE user_id = ", priced = shared::price::available_sql("base_price")))
        .push_bind(user_id)
        .push(POSITIONS)
        .push_bind(period != search_filters::DateAxisFilter::default());
    search_filters::push_date_axis_filters(&mut qb, "recorded_on", &period);
    qb.push(AGGREGATES);
    Ok(qb
        .build_query_as::<SecurityPerformanceResponse>()
        .fetch_one_with_user(pool, user_id)
        .await?)
}

const POSITIONS: &str = "
    ), latest_sales AS (
        SELECT kind, key, account_key, MAX(trade_date) AS sold_on
        FROM sales GROUP BY kind, key, account_key
    ), per_account AS (
        SELECT kind, key, MAX(security_name) AS security_name, account, account_key, SUM(shares) AS shares,
               SUM(total_purchase_amount) AS purchase_amount,
               CASE WHEN COUNT(price_as_of) = COUNT(*) THEN MIN(price_as_of) END AS price_as_of,
               CASE WHEN COUNT(market_value) = COUNT(*) THEN MIN(unit_price) END AS unit_price,
               CASE WHEN COUNT(market_value) = COUNT(*) THEN SUM(market_value) END AS market_value,
               BOOL_OR(sold_on IS NOT NULL AND sold_on >
                       COALESCE(balance_as_of, (created_at AT TIME ZONE 'Asia/Tokyo')::date)) AS is_stale
        FROM (SELECT *, regexp_replace(account, '口座$', '') AS account_key FROM balances) b
        LEFT JOIN latest_sales USING (kind, key, account_key)
        GROUP BY kind, key, account, account_key
    ), positions AS (
        SELECT kind, key, account_key,
               MAX(security_name) AS security_name,
               json_agg(json_build_object('account', account, 'shares', shares,
                         'purchase_amount', purchase_amount, 'is_stale', is_stale,
                         'unit_price', CASE WHEN NOT is_stale THEN unit_price END,
                         'market_value', CASE WHEN NOT is_stale THEN market_value END,
                         'price_as_of', price_as_of) ORDER BY account) AS holdings
        FROM per_account
        GROUP BY kind, key, account_key
    ), taxable_accounts AS (
        SELECT kind, key, MIN(account_key) AS only_account
        FROM (SELECT kind, key, account_key FROM sales
              UNION SELECT kind, key, account_key FROM per_account) accounts
        WHERE account_key IN ('特定', '一般')
        GROUP BY kind, key HAVING COUNT(*) = 1
    ), records AS (
        SELECT *, ";

const AGGREGATES: &str = " AS in_period
        FROM (
            SELECT kind, key, account_key, security_name, trade_date AS recorded_on, 0 AS net_dividends,
                   gross_sales, realized_profit_and_loss, taxes, 0 AS returned FROM sales
            UNION ALL
            SELECT kind, key,
                   CASE WHEN account_key = '特定・一般' THEN COALESCE(only_account, '') ELSE account_key END,
                   security_name, settlement_date, net_amount_received, NULL, 0, 0,
                   CASE WHEN kind = 'mutual_fund' THEN dividends_before_tax - taxable_amount ELSE 0 END
            FROM estimated_receipts LEFT JOIN taxable_accounts USING (kind, key)
            WHERE kind IS NOT NULL
        ) transactions
    ), history AS (
        SELECT kind, key, account_key,
               MAX(recorded_on) AS recorded_on,
               (array_agg(security_name ORDER BY recorded_on DESC, security_name))[1] AS security_name,
               SUM(net_dividends) AS net_dividends,
               CASE WHEN COUNT(returned) = COUNT(*) THEN SUM(returned) END AS return_of_capital,
               SUM(gross_sales) AS gross_sales,
               SUM(realized_profit_and_loss) AS realized_pnl, SUM(taxes) AS sale_taxes,
               CASE WHEN BOOL_OR(in_period) THEN json_build_object(
                   'realized_pnl_after_tax', SUM(realized_profit_and_loss - taxes)
                       FILTER (WHERE in_period AND gross_sales IS NOT NULL),
                   'net_dividends', SUM(net_dividends) FILTER (WHERE in_period),
                   'return_of_capital', CASE WHEN NOT BOOL_OR(returned IS NULL) FILTER (WHERE in_period)
                       THEN SUM(returned) FILTER (WHERE in_period) END
               ) END AS period
        FROM records
        GROUP BY kind, key, account_key, CASE WHEN kind = 'domestic_stock' AND key = '' THEN security_name END
    ), performance AS (
        SELECT NULLIF(account_key, '') AS account, kind, CASE WHEN kind = 'domestic_stock' THEN key END AS security_code,
               FIRST_VALUE(COALESCE(p.security_name, h.security_name)) OVER (
                   PARTITION BY kind, key, CASE WHEN key = '' THEN h.security_name END
                   ORDER BY p.security_name DESC NULLS LAST, h.recorded_on DESC, h.security_name
               ) AS security_name,
               COALESCE(net_dividends, 0) AS net_dividends,
               return_of_capital, period,
               gross_sales, COALESCE(realized_pnl, 0) AS realized_pnl,
               COALESCE(sale_taxes, 0) AS sale_taxes,
               COALESCE(holdings, '[]') AS holdings
        FROM history h FULL JOIN positions p USING (kind, key, account_key)
    ), yearly_sales AS (
        SELECT EXTRACT(YEAR FROM tax_date) AS tax_year, SUM(realized_profit_and_loss) AS pnl
        FROM sales WHERE tax_group = 'specific' GROUP BY tax_year
    ), yearly_dividends AS (
        SELECT EXTRACT(YEAR FROM settlement_date) AS tax_year, SUM(taxable_amount) AS amount
        FROM estimated_receipts
        GROUP BY tax_year
    )
    SELECT COALESCE((SELECT json_agg(p ORDER BY kind, security_code, security_name, account)
                     FROM performance p), '[]') AS account_rows,
           ARRAY(SELECT EXTRACT(YEAR FROM trade_date)::int FROM sales
                 UNION SELECT EXTRACT(YEAR FROM settlement_date)::int FROM estimated_receipts WHERE kind IS NOT NULL
                 ORDER BY 1 DESC) AS available_years,
           CASE WHEN selected_year IS NOT NULL THEN json_build_object(
               'year', selected_year,
               'realized_pnl', COALESCE((SELECT pnl FROM yearly_sales WHERE tax_year = selected_year), 0),
               'dividends', COALESCE((SELECT amount FROM yearly_dividends WHERE tax_year = selected_year), 0)
           ) END AS selected_year_tax,
           COALESCE((SELECT pnl FROM yearly_sales WHERE tax_year = year), 0) AS taxable_pnl,
           COALESCE((SELECT amount FROM yearly_dividends WHERE tax_year = year), 0) AS taxable_dividends,
           COALESCE((SELECT pnl FROM yearly_sales WHERE tax_year = year + 1), 0) AS next_taxable_pnl,
           COALESCE((SELECT amount FROM yearly_dividends WHERE tax_year = year + 1), 0) AS next_taxable_dividends
    FROM this_year";

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::Query;

    #[test]
    fn tax_year_requires_a_complete_calendar_year() {
        for (query, expected) in [
            ("year=2024", Some(2024)),
            ("date_from=2024-01-01&date_to=2024-12-31", Some(2024)),
            (
                "year=2024&date_from=2024-01-01&date_to=2024-12-31",
                Some(2024),
            ),
            ("year=2024&date_from=2024-01-02", None),
            ("year=2024&date_to=2024-12-30", None),
            ("year=2024&date=2024-02-29", None),
            ("year=2024&year_month=2024-02", None),
            ("date_from=2024-01-02&date_to=2024-12-31", None),
            ("date_from=2024-01-01&date_to=2025-12-31", None),
            ("date_from=2024-01-01&date_to=2024-11-30", None),
            ("date_from=2024-01-01&date_to=2024-12-30", None),
        ] {
            let uri = format!("/?{query}").parse().unwrap();
            let Query(params) = Query::<SearchQueryParams>::try_from_uri(&uri).unwrap();
            let period = search_filters::DateAxisFilter::try_from(&params).unwrap();
            assert_eq!(calendar_year(&period), expected, "{query}");
        }
    }
}
