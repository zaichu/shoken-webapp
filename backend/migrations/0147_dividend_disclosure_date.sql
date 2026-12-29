SET LOCAL lock_timeout = '5s';

ALTER TABLE public.dividend_per_share_cache ADD COLUMN disclosed_date date;
COMMENT ON COLUMN public.dividend_per_share_cache.disclosed_date IS '年間配当と内訳を採用した開示の日付';

GRANT CREATE ON SCHEMA public TO app_shared_write_executor;
SET ROLE app_shared_write_executor;
CREATE FUNCTION public.dividend_cache_apply_success_v4(
    p_code text, p_dividend_per_share numeric, p_status varchar,
    p_result_2q numeric, p_result_fy numeric,
    p_forecast_2q numeric, p_forecast_fy numeric,
    p_next_2q numeric, p_next_fy numeric, p_disclosed_date date
)
RETURNS void
LANGUAGE sql VOLATILE SECURITY DEFINER
SET search_path = pg_catalog, public, pg_temp
SET row_security = off
AS $$
    INSERT INTO public.dividend_per_share_cache
        (security_code, dividend_per_share, status, fetched_at, stale_at, provider,
         result_dividend_2q, result_dividend_fy,
         forecast_dividend_2q, forecast_dividend_fy,
         next_forecast_dividend_2q, next_forecast_dividend_fy, disclosed_date, updated_at)
    VALUES (p_code, p_dividend_per_share, p_status, pg_catalog.now(), pg_catalog.now() + INTERVAL '7 days', 'jquants',
         p_result_2q, p_result_fy, p_forecast_2q, p_forecast_fy, p_next_2q, p_next_fy, p_disclosed_date, pg_catalog.now())
    ON CONFLICT (security_code) DO UPDATE
        SET dividend_per_share = EXCLUDED.dividend_per_share,
            status             = EXCLUDED.status,
            fetched_at         = EXCLUDED.fetched_at,
            stale_at           = pg_catalog.now() + INTERVAL '7 days',
            provider           = EXCLUDED.provider,
            result_dividend_2q = EXCLUDED.result_dividend_2q,
            result_dividend_fy = EXCLUDED.result_dividend_fy,
            forecast_dividend_2q = EXCLUDED.forecast_dividend_2q,
            forecast_dividend_fy = EXCLUDED.forecast_dividend_fy,
            next_forecast_dividend_2q = EXCLUDED.next_forecast_dividend_2q,
            next_forecast_dividend_fy = EXCLUDED.next_forecast_dividend_fy,
            disclosed_date = EXCLUDED.disclosed_date,
            error_message      = NULL,
            updated_at         = pg_catalog.now()
$$;
REVOKE ALL ON FUNCTION public.dividend_cache_apply_success_v4(text, numeric, varchar, numeric, numeric, numeric, numeric, numeric, numeric, date)
    FROM PUBLIC, app_restricted;
GRANT EXECUTE ON FUNCTION public.dividend_cache_apply_success_v4(text, numeric, varchar, numeric, numeric, numeric, numeric, numeric, numeric, date) TO app_worker;
DO $$
BEGIN
    EXECUTE format(
        'GRANT EXECUTE ON FUNCTION public.dividend_cache_apply_success_v4(text, numeric, varchar, numeric, numeric, numeric, numeric, numeric, numeric, date) TO %I',
        SESSION_USER
    );
END
$$;

-- 旧 Worker の上書き時に、別の開示日が残らないようにする。
CREATE OR REPLACE FUNCTION public.dividend_cache_apply_success_v3(
    p_code text, p_dividend_per_share numeric, p_status varchar,
    p_result_2q numeric, p_result_fy numeric,
    p_forecast_2q numeric, p_forecast_fy numeric,
    p_next_2q numeric, p_next_fy numeric
)
RETURNS void
LANGUAGE sql VOLATILE SECURITY DEFINER
SET search_path = pg_catalog, public, pg_temp
SET row_security = off
AS $$
    SELECT public.dividend_cache_apply_success_v4(
        p_code, p_dividend_per_share, p_status, p_result_2q, p_result_fy,
        p_forecast_2q, p_forecast_fy, p_next_2q, p_next_fy, NULL
    )
$$;
RESET ROLE;
REVOKE CREATE ON SCHEMA public FROM app_shared_write_executor;
