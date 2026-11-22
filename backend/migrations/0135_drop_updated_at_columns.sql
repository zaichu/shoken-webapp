-- contract: 更新経路が無く updated_at <> created_at が 0 の5表から updated_at を外す(#2126-10)。
-- expand(API の応答・型・openapi・frontend からの除去)のデプロイ後に当てる。旧 Worker も updated_at を読まないため削除しても動く。
-- 監視関数の diff は列が無いため常に 0 になる。created_at IS NULL を残すのは seqscan の計画を保ち監視自体で idx_scan を進めないため。
SET LOCAL lock_timeout = '5s';

DROP VIEW public.asset_balances_view;
DROP VIEW public.fund_balances_view;

CREATE VIEW public.asset_balances_view WITH (security_invoker = true) AS
 SELECT ab.id,
    ab.user_id,
    ab.security_code,
    ab.security_name,
    ab.shares,
    ab.average_purchase_price,
    ab.total_purchase_amount,
        CASE
            WHEN (sp.price_as_of IS NOT NULL) THEN sp.current_price
            ELSE ab.csv_current_price
        END AS current_price,
        CASE
            WHEN (sp.price_as_of IS NOT NULL) THEN COALESCE((sp.current_price - sp.prev_close), (0)::numeric)
            ELSE ab.csv_daily_change
        END AS daily_change,
    sp.price_as_of,
    ab.created_at,
    sp.prev_close,
    ab.account
   FROM (public.asset_balances ab
     LEFT JOIN public.security_prices sp ON (((sp.security_code)::text = (ab.security_code)::text)));

CREATE VIEW public.fund_balances_view WITH (security_invoker = true) AS
WITH decided AS (
 SELECT fb.id,
    fb.user_id,
    fb.fund_name,
    fb.account,
    fb.dividends_course,
    fb.shares,
    fb.average_purchase_price,
    fb.total_purchase_amount,
    fb.base_price,
    fb.base_price_day_change,
    fb.base_price_month_change,
    fb.market_value,
    fb.profit_loss,
    fb.profit_loss_rate,
    fb.total_return,
    fb.price_as_of,
    fb.created_at,
    fp.nav AS shared_nav,
    fp.prev_day_change AS shared_day_change,
    fp.price_as_of AS shared_as_of,
    public.fund_expected_nav_date(now()) AS expected_nav_date,
    CASE WHEN fp.price_as_of >= public.fund_expected_nav_date(now()) THEN true
         WHEN fb.created_at >= (public.fund_expected_nav_date(now()) + time '23:00')
              AT TIME ZONE 'Asia/Tokyo' THEN false
         ELSE fp.price_as_of IS NOT NULL AND fp.price_as_of >= fb.price_as_of - 3
    END AS use_shared
   FROM (public.fund_balances fb
     LEFT JOIN public.fund_codes fc ON fc.normalized_name = fb.normalized_fund_name
     LEFT JOIN public.fund_prices fp
        ON (fp.association_fund_cd)::text = (fc.association_fund_cd)::text)
)
 SELECT d.id,
    d.user_id,
    d.fund_name,
    d.account,
    d.dividends_course,
    d.shares,
    d.average_purchase_price,
    d.total_purchase_amount,
    CASE WHEN d.use_shared THEN d.shared_nav ELSE d.base_price END AS base_price,
    CASE WHEN d.use_shared THEN d.shared_day_change ELSE d.base_price_day_change
         END AS base_price_day_change,
    d.base_price_month_change,
    CASE WHEN d.use_shared THEN floor(d.shares * d.shared_nav / 10000)
         ELSE d.market_value END AS market_value,
    CASE WHEN d.use_shared
         THEN floor(d.shares * d.shared_nav / 10000) - d.total_purchase_amount
         ELSE d.profit_loss END AS profit_loss,
    CASE WHEN d.use_shared
         THEN CASE WHEN d.total_purchase_amount > 0
                   THEN round((floor(d.shares * d.shared_nav / 10000)
                        - d.total_purchase_amount) / d.total_purchase_amount * 100, 4)
                   ELSE NULL::numeric END
         ELSE d.profit_loss_rate END AS profit_loss_rate,
    d.total_return,
    CASE WHEN d.use_shared THEN d.shared_as_of ELSE d.price_as_of END AS price_as_of,
    d.created_at,
    CASE WHEN d.use_shared THEN 'api'::text ELSE 'csv'::text END AS price_source,
    CASE WHEN d.use_shared THEN d.shared_as_of >= d.expected_nav_date
         ELSE d.created_at >= (d.expected_nav_date + time '23:00') AT TIME ZONE 'Asia/Tokyo'
    END AS nav_is_latest,
    d.expected_nav_date
   FROM decided d;

ALTER TABLE public.dividends DROP COLUMN updated_at;
ALTER TABLE public.domestic_stocks DROP COLUMN updated_at;
ALTER TABLE public.mutualfunds DROP COLUMN updated_at;
ALTER TABLE public.asset_balances DROP COLUMN updated_at;
ALTER TABLE public.fund_balances DROP COLUMN updated_at;

GRANT SELECT ON public.asset_balances_view, public.fund_balances_view TO app_restricted;

COMMENT ON VIEW public.asset_balances_view IS '保有残高と共有株価の合成(読み取りビュー)。current_price / daily_change は共有の確定値を優先';
COMMENT ON VIEW public.fund_balances_view IS '投信の保有残高と共有基準価額の合成(読み取りビュー)。price_source / nav_is_latest は出どころの判定';

CREATE OR REPLACE FUNCTION public.db_stats_monitor_counts_v2()
RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER
SET search_path = pg_catalog, public, pg_temp
SET row_security = off
AS $$
    WITH d AS (
        SELECT count(*) AS rows, count(*) FILTER (WHERE created_at IS NULL) AS diff
        FROM public.dividends
    ), s AS (
        SELECT count(*) AS rows, count(*) FILTER (WHERE created_at IS NULL) AS diff
        FROM public.domestic_stocks
    ), m AS (
        SELECT count(*) AS rows, count(*) FILTER (WHERE created_at IS NULL) AS diff
        FROM public.mutualfunds
    ), a AS (
        SELECT count(*) FILTER (WHERE created_at IS NULL) AS diff,
            count(*) FILTER (WHERE account IS NULL) AS nulls
        FROM public.asset_balances
    ), f AS (
        SELECT count(*) FILTER (WHERE created_at IS NULL) AS diff
        FROM public.fund_balances
    )
    SELECT format('dividends_updated_diff=%s domestic_stocks_updated_diff=%s mutualfunds_updated_diff=%s asset_balances_updated_diff=%s fund_balances_updated_diff=%s asset_balances_account_null=%s dividends_rows=%s domestic_stocks_rows=%s mutualfunds_rows=%s idx_dividends_user_account_scan=%s idx_dividends_user_product_scan=%s idx_dividends_user_security_code_scan=%s idx_dividends_user_security_name_scan=%s idx_domestic_stocks_user_account_scan=%s idx_domestic_stocks_user_security_code_scan=%s idx_domestic_stocks_user_security_name_scan=%s idx_mutualfunds_user_account_scan=%s idx_mutualfunds_user_dividends_scan=%s idx_mutualfunds_user_fund_name_scan=%s',
        (SELECT diff FROM d),
        (SELECT diff FROM s),
        (SELECT diff FROM m),
        (SELECT diff FROM a),
        (SELECT diff FROM f),
        (SELECT nulls FROM a),
        (SELECT rows FROM d),
        (SELECT rows FROM s),
        (SELECT rows FROM m),
        COALESCE((SELECT s.idx_scan FROM pg_catalog.pg_stat_user_indexes s WHERE s.schemaname = 'public' AND s.indexrelname = 'idx_dividends_user_account'), -1),
        COALESCE((SELECT s.idx_scan FROM pg_catalog.pg_stat_user_indexes s WHERE s.schemaname = 'public' AND s.indexrelname = 'idx_dividends_user_product'), -1),
        COALESCE((SELECT s.idx_scan FROM pg_catalog.pg_stat_user_indexes s WHERE s.schemaname = 'public' AND s.indexrelname = 'idx_dividends_user_security_code'), -1),
        COALESCE((SELECT s.idx_scan FROM pg_catalog.pg_stat_user_indexes s WHERE s.schemaname = 'public' AND s.indexrelname = 'idx_dividends_user_security_name'), -1),
        COALESCE((SELECT s.idx_scan FROM pg_catalog.pg_stat_user_indexes s WHERE s.schemaname = 'public' AND s.indexrelname = 'idx_domestic_stocks_user_account'), -1),
        COALESCE((SELECT s.idx_scan FROM pg_catalog.pg_stat_user_indexes s WHERE s.schemaname = 'public' AND s.indexrelname = 'idx_domestic_stocks_user_security_code'), -1),
        COALESCE((SELECT s.idx_scan FROM pg_catalog.pg_stat_user_indexes s WHERE s.schemaname = 'public' AND s.indexrelname = 'idx_domestic_stocks_user_security_name'), -1),
        COALESCE((SELECT s.idx_scan FROM pg_catalog.pg_stat_user_indexes s WHERE s.schemaname = 'public' AND s.indexrelname = 'idx_mutualfunds_user_account'), -1),
        COALESCE((SELECT s.idx_scan FROM pg_catalog.pg_stat_user_indexes s WHERE s.schemaname = 'public' AND s.indexrelname = 'idx_mutualfunds_user_dividends'), -1),
        COALESCE((SELECT s.idx_scan FROM pg_catalog.pg_stat_user_indexes s WHERE s.schemaname = 'public' AND s.indexrelname = 'idx_mutualfunds_user_fund_name'), -1))
$$;

REVOKE ALL ON FUNCTION public.db_stats_monitor_counts_v2() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION public.db_stats_monitor_counts_v2() TO app_worker;
