use crate::db::{Db, DbError, FromRow, Numeric, QueryBuilder, Row};
use crate::errors::ApiError;
use crate::services::domain::search;
use shared::security_performance::{
    AccountPerformance, SecurityPerformance, SecurityPerformanceResponse,
};
use shared::tax;
use shared::value::UserId;
use time::Date;
use tokio_postgres::types::Json;

impl FromRow for SecurityPerformanceResponse {
    fn from_row(row: &Row) -> Result<Self, DbError> {
        Ok(Self {
            securities: row
                .try_get::<_, Json<Vec<SecurityPerformance>>>("securities")?
                .0,
            account_rows: row
                .try_get::<_, Json<Vec<AccountPerformance>>>("account_rows")?
                .0,
            current_year_taxable_realized_pnl: row.try_get::<_, Numeric>("taxable_pnl")?.0,
            current_year_taxable_dividends: row.try_get::<_, Numeric>("taxable_dividends")?.0,
            next_year_taxable_realized_pnl: Some(row.try_get::<_, Numeric>("next_taxable_pnl")?.0),
            next_year_taxable_dividends: Some(
                row.try_get::<_, Numeric>("next_taxable_dividends")?.0,
            ),
            first_dividend_date: row
                .try_get::<_, Option<Date>>("first_dividend_date")?
                .map(|d| d.to_string()),
            first_trade_date: row
                .try_get::<_, Option<Date>>("first_trade_date")?
                .map(|d| d.to_string()),
        })
    }
}

pub async fn list(pool: &Db, user_id: UserId) -> Result<SecurityPerformanceResponse, ApiError> {
    let mut qb = QueryBuilder::new("");
    search::push_taxed_trades(&mut qb, user_id);
    qb.push(", sales AS (
        SELECT kind, COALESCE(security_code, fund_name_normalize(fund_name)) AS key,
               COALESCE(security_name, fund_name) AS security_name,
               regexp_replace(account, '口座$', '') AS account_key, trade_date, tax_date, tax_group,
               COALESCE(proceeds, cancellation_amount_yen) AS gross_sales, realized_profit_and_loss, taxes
        FROM taxed
    ), receipts AS (
        SELECT CASE product WHEN '投資信託' THEN 'mutual_fund' WHEN '国内株式' THEN 'domestic_stock' END AS kind,
               CASE WHEN product = '投資信託' THEN fund_name_normalize(security_name)
                    ELSE security_code END AS key,
               security_name, regexp_replace(account, '口座$', '') AS account_key,
               settlement_date, dividends_before_tax, taxes, net_amount_received,
               POSITION(")
        .push_bind(tax::SPECIFIC_ACCOUNT_KEYWORD)
        .push(" IN account) > 0 AS is_specific
        FROM dividends WHERE user_id = ")
        .push_bind(user_id)
        .push("), rate AS (SELECT ")
        .push_bind(tax::TAX_RATE)
        .push("::numeric AS value), estimated_receipts AS (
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
               CASE WHEN current_price > 0 THEN current_price END AS unit_price,
               CASE WHEN current_price > 0 THEN shares * current_price END AS market_value
        FROM asset_balances_view WHERE user_id = ")
        .push_bind(user_id)
        .push("
        UNION ALL
        SELECT 'mutual_fund', fund_name_normalize(fund_name), fund_name, account, shares,
               total_purchase_amount, confirmed_price_as_of, balance_as_of, created_at,
               CASE WHEN base_price > 0 THEN base_price END,
               CASE WHEN base_price > 0 THEN market_value END
        FROM fund_balances_view WHERE user_id = ")
        .push_bind(user_id)
        .push(AGGREGATES);
    Ok(qb
        .build_query_as::<SecurityPerformanceResponse>()
        .fetch_one_with_user(pool, user_id)
        .await?)
}

const AGGREGATES: &str = "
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
        SELECT kind, key, GROUPING(account_key) = 1 AS is_total, COALESCE(account_key, '') AS account_key,
               MAX(security_name) AS security_name,
               json_agg(json_build_object('account', account, 'shares', shares,
                         'purchase_amount', purchase_amount, 'is_stale', is_stale,
                         'unit_price', CASE WHEN NOT is_stale THEN unit_price END,
                         'market_value', CASE WHEN NOT is_stale THEN market_value END,
                         'price_as_of', price_as_of) ORDER BY account) AS holdings
        FROM per_account
        GROUP BY GROUPING SETS ((kind, key), (kind, key, account_key))
    ), taxable_accounts AS (
        SELECT kind, key, MIN(account_key) AS only_account
        FROM (SELECT kind, key, account_key FROM sales
              UNION SELECT kind, key, account_key FROM per_account) accounts
        WHERE account_key IN ('特定', '一般')
        GROUP BY kind, key HAVING COUNT(*) = 1
    ), history AS (
        SELECT kind, key, GROUPING(account_key) = 1 AS is_total, COALESCE(account_key, '') AS account_key,
               (array_agg(security_name ORDER BY recorded_on DESC, security_name))[1] AS security_name,
               SUM(net_dividends) AS net_dividends,
               CASE WHEN COUNT(returned) = COUNT(*) THEN SUM(returned) END AS return_of_capital,
               SUM(gross_sales) AS gross_sales,
               SUM(realized_profit_and_loss) AS realized_pnl, SUM(taxes) AS sale_taxes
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
        ) records
        GROUP BY kind, key, CASE WHEN kind = 'domestic_stock' AND key = '' THEN security_name END,
                 GROUPING SETS ((), (account_key))
    ), performance AS (
        SELECT is_total, NULLIF(account_key, '') AS account, kind, CASE WHEN kind = 'domestic_stock' THEN key END AS security_code,
               FIRST_VALUE(COALESCE(p.security_name, h.security_name)) OVER (
                   PARTITION BY kind, key, CASE WHEN key = '' THEN h.security_name END
                   ORDER BY is_total DESC
               ) AS security_name,
               COALESCE(net_dividends, 0) AS net_dividends,
               return_of_capital,
               gross_sales, COALESCE(realized_pnl, 0) AS realized_pnl,
               COALESCE(sale_taxes, 0) AS sale_taxes,
               COALESCE(holdings, '[]') AS holdings
        FROM history h FULL JOIN positions p USING (kind, key, is_total, account_key)
    ), this_year AS (
        SELECT EXTRACT(YEAR FROM now() AT TIME ZONE 'Asia/Tokyo') AS year
    ), yearly_sales AS (
        SELECT EXTRACT(YEAR FROM tax_date) AS tax_year, SUM(realized_profit_and_loss) AS pnl
        FROM sales WHERE tax_group = 'specific' GROUP BY tax_year
    ), yearly_dividends AS (
        SELECT EXTRACT(YEAR FROM settlement_date) AS tax_year, SUM(taxable_amount) AS amount
        FROM estimated_receipts
        GROUP BY tax_year
    )
    SELECT COALESCE((SELECT json_agg(p ORDER BY kind, security_code, security_name)
                     FROM performance p WHERE is_total), '[]') AS securities,
           COALESCE((SELECT json_agg(p ORDER BY kind, security_code, security_name, account)
                     FROM performance p WHERE NOT is_total), '[]') AS account_rows,
           COALESCE((SELECT pnl FROM yearly_sales WHERE tax_year = year), 0) AS taxable_pnl,
           COALESCE((SELECT amount FROM yearly_dividends WHERE tax_year = year), 0) AS taxable_dividends,
           COALESCE((SELECT pnl FROM yearly_sales WHERE tax_year = year + 1), 0) AS next_taxable_pnl,
           COALESCE((SELECT amount FROM yearly_dividends WHERE tax_year = year + 1), 0) AS next_taxable_dividends,
           (SELECT MIN(settlement_date) FROM receipts) AS first_dividend_date,
           (SELECT MIN(trade_date) FROM sales) AS first_trade_date
    FROM this_year";
