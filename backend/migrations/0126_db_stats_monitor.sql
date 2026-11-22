SET LOCAL lock_timeout = '5s';

CREATE FUNCTION public.db_stats_monitor_counts_v2()
RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER
SET search_path = pg_catalog, public, pg_temp
SET row_security = off
AS $$
    SELECT format('dividends_updated_diff=%s domestic_stocks_updated_diff=%s mutualfunds_updated_diff=%s asset_balances_updated_diff=%s fund_balances_updated_diff=%s asset_balances_account_null=%s dividends_rows=%s domestic_stocks_rows=%s mutualfunds_rows=%s idx_dividends_user_account_scan=%s idx_dividends_user_product_scan=%s idx_dividends_user_security_code_scan=%s idx_dividends_user_security_name_scan=%s idx_domestic_stocks_user_account_scan=%s idx_domestic_stocks_user_security_code_scan=%s idx_domestic_stocks_user_security_name_scan=%s idx_mutualfunds_user_account_scan=%s idx_mutualfunds_user_dividends_scan=%s idx_mutualfunds_user_fund_name_scan=%s',
        (SELECT count(*) FROM public.dividends WHERE updated_at <> created_at),
        (SELECT count(*) FROM public.domestic_stocks WHERE updated_at <> created_at),
        (SELECT count(*) FROM public.mutualfunds WHERE updated_at <> created_at),
        (SELECT count(*) FROM public.asset_balances WHERE updated_at <> created_at),
        (SELECT count(*) FROM public.fund_balances WHERE updated_at <> created_at),
        (SELECT count(*) FROM public.asset_balances WHERE account IS NULL),
        (SELECT count(*) FROM public.dividends),
        (SELECT count(*) FROM public.domestic_stocks),
        (SELECT count(*) FROM public.mutualfunds),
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
