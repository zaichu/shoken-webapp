use crate::db::{Db, DbError, FromRow, Numeric, QueryBuilder, Row};
use crate::errors::ApiError;
use crate::services::{
    domain::search, domestic_stock::DomesticStockDomain, mutualfund::MutualfundDomain,
};
use shared::security_performance::{SecurityPerformance, SecurityPerformanceResponse};
use shared::value::UserId;
use time::Date;
use tokio_postgres::types::Json;

impl FromRow for SecurityPerformanceResponse {
    fn from_row(row: &Row) -> Result<Self, DbError> {
        Ok(Self {
            securities: row
                .try_get::<_, Json<Vec<SecurityPerformance>>>("securities")?
                .0,
            current_year_taxable_realized_pnl: row.try_get::<_, Numeric>("taxable_pnl")?.0,
            current_year_taxable_dividends: row.try_get::<_, Numeric>("taxable_dividends")?.0,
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
    let mut qb = QueryBuilder::new("WITH sales AS ((");
    search::push_taxed_trades::<DomesticStockDomain>(
        &mut qb, user_id,
        "'domestic_stock' AS kind, security_code AS key, security_name, trade_date, tax_date, taxable,
         realized_profit_and_loss - taxes AS net_pnl",
    );
    qb.push(") UNION ALL (");
    search::push_taxed_trades::<MutualfundDomain>(
        &mut qb,
        user_id,
        "'mutual_fund', fund_name_normalize(fund_name), fund_name, trade_date, tax_date, taxable,
         realized_profit_and_loss - taxes",
    );
    qb.push(")), receipts AS (
        SELECT CASE product WHEN '投資信託' THEN 'mutual_fund' WHEN '国内株式' THEN 'domestic_stock' END AS kind,
               CASE WHEN product = '投資信託' THEN fund_name_normalize(security_name)
                    ELSE security_code END AS key,
               security_name, settlement_date, dividends_before_tax, taxes, net_amount_received
        FROM dividends WHERE user_id = ")
        .push_bind(user_id)
        .push("), balances AS (
        SELECT 'domestic_stock' AS kind, security_code AS key, security_name, account, shares,
               CASE WHEN current_price > 0 THEN shares * current_price END AS market_value,
               CASE WHEN current_price > 0 THEN shares * current_price - total_purchase_amount END AS pnl
        FROM asset_balances_view WHERE user_id = ")
        .push_bind(user_id)
        .push("
        UNION ALL
        SELECT 'mutual_fund', fund_name_normalize(fund_name), fund_name, account, shares,
               CASE WHEN base_price > 0 THEN market_value END,
               CASE WHEN base_price > 0 THEN profit_loss END
        FROM fund_balances_view WHERE user_id = ")
        .push_bind(user_id)
        .push(AGGREGATES);
    Ok(qb
        .build_query_as::<SecurityPerformanceResponse>()
        .fetch_one_with_user(pool, user_id)
        .await?)
}

const AGGREGATES: &str = "
    ), per_account AS (
        SELECT kind, key, MAX(security_name) AS security_name, account, SUM(shares) AS shares,
               CASE WHEN COUNT(market_value) = COUNT(*) THEN SUM(market_value) END AS market_value,
               CASE WHEN COUNT(pnl) = COUNT(*) THEN SUM(pnl) END AS unrealized_pnl
        FROM balances GROUP BY kind, key, account
    ), positions AS (
        SELECT kind, key, MAX(security_name) AS security_name,
               json_agg(json_build_object('account', account, 'shares', shares,
                         'market_value', market_value, 'unrealized_pnl', unrealized_pnl) ORDER BY account) AS holdings
        FROM per_account GROUP BY kind, key
    ), history AS (
        SELECT kind, key, (array_agg(security_name ORDER BY recorded_on DESC, security_name))[1] AS security_name,
               SUM(net_dividends) AS net_dividends, SUM(net_pnl) AS realized_pnl_after_tax
        FROM (
            SELECT kind, key, security_name, trade_date AS recorded_on, 0 AS net_dividends, net_pnl FROM sales
            UNION ALL
            SELECT kind, key, security_name, settlement_date, net_amount_received, 0 FROM receipts
            WHERE kind IS NOT NULL
        ) records GROUP BY kind, key
    ), securities AS (
        SELECT kind, CASE WHEN kind = 'domestic_stock' THEN key END AS security_code,
               COALESCE(p.security_name, h.security_name) AS security_name,
               COALESCE(net_dividends, 0) AS net_dividends,
               COALESCE(realized_pnl_after_tax, 0) AS realized_pnl_after_tax,
               COALESCE(holdings, '[]') AS holdings
        FROM history h FULL JOIN positions p USING (kind, key)
    ), this_year AS (
        SELECT EXTRACT(YEAR FROM now() AT TIME ZONE 'Asia/Tokyo') AS year
    )
    SELECT COALESCE((SELECT json_agg(s ORDER BY kind, security_code, security_name) FROM securities s), '[]') AS securities,
           (SELECT COALESCE(SUM(taxable), 0) FROM sales WHERE EXTRACT(YEAR FROM tax_date) = year) AS taxable_pnl,
           (SELECT COALESCE(SUM(dividends_before_tax), 0) FROM receipts
            WHERE taxes > 0 AND EXTRACT(YEAR FROM settlement_date) = year) AS taxable_dividends,
           (SELECT MIN(settlement_date) FROM receipts) AS first_dividend_date,
           (SELECT MIN(trade_date) FROM sales) AS first_trade_date
    FROM this_year";
