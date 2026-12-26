SET LOCAL lock_timeout = '5s';

-- 3株を1株に併合するときなど、比率を先に丸めると株数に誤差が出る。
ALTER TABLE public.security_prices
    ADD COLUMN split_date date,
    ADD COLUMN split_numerator numeric,
    ADD COLUMN split_denominator numeric;

COMMENT ON COLUMN public.security_prices.split_date IS '直近の分割・併合の権利落ち日(日本時間)';
COMMENT ON COLUMN public.security_prices.split_numerator IS '分割・併合比率の分子(変更後の株数)';
COMMENT ON COLUMN public.security_prices.split_denominator IS '分割・併合比率の分母(変更前の株数)';

CREATE OR REPLACE VIEW public.asset_balances_view WITH (security_invoker = true) AS
WITH decided AS (
    SELECT ab.*, sp.current_price, sp.price_as_of, sp.prev_close,
        sp.split_numerator, sp.split_denominator,
        (ab.created_at AT TIME ZONE 'Asia/Tokyo')::date < sp.split_date
        AND sp.price_as_of >= sp.split_date
        AND sp.split_numerator > 0 AND sp.split_denominator > 0 AS apply_split
    FROM public.asset_balances ab
    LEFT JOIN public.security_prices sp ON sp.security_code = ab.security_code
)
SELECT id, user_id, security_code, security_name,
    CASE WHEN apply_split THEN shares * split_numerator / split_denominator
         ELSE shares END AS shares,
    CASE WHEN apply_split THEN average_purchase_price * split_denominator / split_numerator
         ELSE average_purchase_price END AS average_purchase_price,
    total_purchase_amount,
    CASE WHEN price_as_of IS NOT NULL THEN current_price
         ELSE csv_current_price END AS current_price,
    CASE WHEN price_as_of IS NOT NULL THEN COALESCE(current_price - prev_close, 0)
         ELSE csv_daily_change END AS daily_change,
    price_as_of, created_at, prev_close, account
FROM decided;

GRANT SELECT (split_date) ON public.security_prices TO app_price_target_executor;
GRANT CREATE ON SCHEMA public TO app_price_target_executor;
CREATE FUNCTION public.scheduled_stock_price_apply_v3(
    p_code text, p_current_price numeric, p_prev_close numeric, p_price_as_of date,
    p_split_date date, p_split_numerator numeric, p_split_denominator numeric
)
RETURNS bigint
LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path = pg_catalog, public, pg_temp
SET row_security = off
AS $$
DECLARE
    affected bigint;
BEGIN
    affected := public.scheduled_stock_price_apply_v2(p_code, p_current_price, p_prev_close, p_price_as_of);
    IF affected > 0 AND p_split_date IS NOT NULL AND p_split_numerator > 0 AND p_split_denominator > 0 THEN
        UPDATE public.security_prices
        SET split_date = p_split_date,
            split_numerator = p_split_numerator,
            split_denominator = p_split_denominator
        WHERE security_code = p_code AND (split_date IS NULL OR split_date <= p_split_date);
    END IF;
    RETURN affected;
END
$$;
REVOKE ALL ON FUNCTION public.scheduled_stock_price_apply_v3(text, numeric, numeric, date, date, numeric, numeric)
    FROM PUBLIC, app_restricted;
ALTER FUNCTION public.scheduled_stock_price_apply_v3(text, numeric, numeric, date, date, numeric, numeric)
    OWNER TO app_price_target_executor;
REVOKE CREATE ON SCHEMA public FROM app_price_target_executor;

SET ROLE app_price_target_executor;
GRANT EXECUTE ON FUNCTION public.scheduled_stock_price_apply_v3(text, numeric, numeric, date, date, numeric, numeric)
    TO app_price_target_executor, app_worker;
DO $$
BEGIN
    EXECUTE format(
        'GRANT EXECUTE ON FUNCTION public.scheduled_stock_price_apply_v3(text, numeric, numeric, date, date, numeric, numeric) TO %I',
        SESSION_USER
    );
END
$$;
RESET ROLE;
