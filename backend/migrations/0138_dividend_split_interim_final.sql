-- fins/summary の中間・期末別1株配当を保持する。年間合計の優先順は変えない。
-- 共有表のため RLS ポリシーは既存の app_worker_shared_read(USING true)をそのまま使う。
-- 追加列は表単位 GRANT で読書きできる。書き込みは限定関数に閉じ込める。
-- 旧 Worker との互換のため v2(年間合計のみ)は残し、新規は v3(内訳付き)で書く。
SET LOCAL lock_timeout = '5s';

ALTER TABLE public.dividend_per_share_cache
    ADD COLUMN result_dividend_2q numeric,
    ADD COLUMN result_dividend_fy numeric,
    ADD COLUMN forecast_dividend_2q numeric,
    ADD COLUMN forecast_dividend_fy numeric,
    ADD COLUMN next_forecast_dividend_2q numeric,
    ADD COLUMN next_forecast_dividend_fy numeric;

COMMENT ON COLUMN public.dividend_per_share_cache.result_dividend_2q IS '中間配当実績(Div2Q)';
COMMENT ON COLUMN public.dividend_per_share_cache.result_dividend_fy IS '期末配当実績(DivFY)';
COMMENT ON COLUMN public.dividend_per_share_cache.forecast_dividend_2q IS '中間配当予想(FDiv2Q)';
COMMENT ON COLUMN public.dividend_per_share_cache.forecast_dividend_fy IS '期末配当予想(FDivFY)';
COMMENT ON COLUMN public.dividend_per_share_cache.next_forecast_dividend_2q IS '中間配当来期予想(NxFDiv2Q)';
COMMENT ON COLUMN public.dividend_per_share_cache.next_forecast_dividend_fy IS '期末配当来期予想(NxFDivFY)';

ALTER TABLE public.dividend_per_share_cache
    ADD CONSTRAINT dividend_per_share_cache_result_2q_check CHECK (result_dividend_2q IS NULL OR result_dividend_2q >= 0) NOT VALID;
ALTER TABLE public.dividend_per_share_cache
    ADD CONSTRAINT dividend_per_share_cache_result_fy_check CHECK (result_dividend_fy IS NULL OR result_dividend_fy >= 0) NOT VALID;
ALTER TABLE public.dividend_per_share_cache
    ADD CONSTRAINT dividend_per_share_cache_forecast_2q_check CHECK (forecast_dividend_2q IS NULL OR forecast_dividend_2q >= 0) NOT VALID;
ALTER TABLE public.dividend_per_share_cache
    ADD CONSTRAINT dividend_per_share_cache_forecast_fy_check CHECK (forecast_dividend_fy IS NULL OR forecast_dividend_fy >= 0) NOT VALID;
ALTER TABLE public.dividend_per_share_cache
    ADD CONSTRAINT dividend_per_share_cache_next_2q_check CHECK (next_forecast_dividend_2q IS NULL OR next_forecast_dividend_2q >= 0) NOT VALID;
ALTER TABLE public.dividend_per_share_cache
    ADD CONSTRAINT dividend_per_share_cache_next_fy_check CHECK (next_forecast_dividend_fy IS NULL OR next_forecast_dividend_fy >= 0) NOT VALID;

ALTER TABLE public.dividend_per_share_cache
    VALIDATE CONSTRAINT dividend_per_share_cache_result_2q_check;
ALTER TABLE public.dividend_per_share_cache
    VALIDATE CONSTRAINT dividend_per_share_cache_result_fy_check;
ALTER TABLE public.dividend_per_share_cache
    VALIDATE CONSTRAINT dividend_per_share_cache_forecast_2q_check;
ALTER TABLE public.dividend_per_share_cache
    VALIDATE CONSTRAINT dividend_per_share_cache_forecast_fy_check;
ALTER TABLE public.dividend_per_share_cache
    VALIDATE CONSTRAINT dividend_per_share_cache_next_2q_check;
ALTER TABLE public.dividend_per_share_cache
    VALIDATE CONSTRAINT dividend_per_share_cache_next_fy_check;

GRANT CREATE ON SCHEMA public TO app_shared_write_executor;
CREATE FUNCTION public.dividend_cache_apply_success_v3(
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
    INSERT INTO public.dividend_per_share_cache
        (security_code, dividend_per_share, status, fetched_at, stale_at, provider,
         result_dividend_2q, result_dividend_fy,
         forecast_dividend_2q, forecast_dividend_fy,
         next_forecast_dividend_2q, next_forecast_dividend_fy, updated_at)
    VALUES (p_code, p_dividend_per_share, p_status, pg_catalog.now(), pg_catalog.now() + INTERVAL '7 days', 'jquants',
         p_result_2q, p_result_fy, p_forecast_2q, p_forecast_fy, p_next_2q, p_next_fy, pg_catalog.now())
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
            error_message      = NULL,
            updated_at         = pg_catalog.now()
$$;
REVOKE ALL ON FUNCTION public.dividend_cache_apply_success_v3(text, numeric, varchar, numeric, numeric, numeric, numeric, numeric, numeric)
    FROM PUBLIC, app_restricted;
ALTER FUNCTION public.dividend_cache_apply_success_v3(text, numeric, varchar, numeric, numeric, numeric, numeric, numeric, numeric)
    OWNER TO app_shared_write_executor;
REVOKE CREATE ON SCHEMA public FROM app_shared_write_executor;

SET ROLE app_shared_write_executor;
GRANT EXECUTE ON FUNCTION public.dividend_cache_apply_success_v3(text, numeric, varchar, numeric, numeric, numeric, numeric, numeric, numeric)
    TO app_shared_write_executor, app_worker;
DO $$
BEGIN
    EXECUTE format(
        'GRANT EXECUTE ON FUNCTION public.dividend_cache_apply_success_v3(text, numeric, varchar, numeric, numeric, numeric, numeric, numeric, numeric) TO %I',
        SESSION_USER
    );
END
$$;
RESET ROLE;
