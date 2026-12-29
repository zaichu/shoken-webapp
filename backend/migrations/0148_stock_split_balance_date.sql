SET LOCAL lock_timeout = '5s';

CREATE OR REPLACE VIEW public.asset_balances_view WITH (security_invoker = true) AS
WITH decided AS (
    SELECT ab.*, sp.current_price, sp.price_as_of, sp.prev_close,
        sp.split_numerator, sp.split_denominator,
        COALESCE(ab.balance_as_of, (ab.created_at AT TIME ZONE 'Asia/Tokyo')::date) < sp.split_date
        AND sp.price_as_of >= sp.split_date
        AND sp.split_numerator > 0 AND sp.split_denominator > 0 AS apply_split
    FROM public.asset_balances ab
    LEFT JOIN public.security_prices sp ON sp.security_code = ab.security_code
        AND sp.price_as_of IS NOT NULL
        AND (
            sp.price_as_of >= (ab.created_at AT TIME ZONE 'Asia/Tokyo')::date
            OR (ab.balance_as_of < sp.split_date AND sp.price_as_of >= sp.split_date)
            OR ab.csv_current_price <= 0
            -- 休場日や寄り付き前に同じ値を取り込んでも、直近の終値の日付を残す。
            OR (sp.current_price = ab.csv_current_price
                AND sp.current_price - sp.prev_close = ab.csv_daily_change)
        )
)
SELECT id, user_id, security_code, security_name,
    CASE WHEN apply_split THEN shares * split_numerator / split_denominator
         ELSE shares END AS shares,
    CASE WHEN apply_split THEN average_purchase_price * split_denominator / split_numerator
         ELSE average_purchase_price END AS average_purchase_price,
    total_purchase_amount,
    COALESCE(current_price, csv_current_price) AS current_price,
    CASE WHEN price_as_of IS NOT NULL THEN COALESCE(current_price - prev_close, 0)
         ELSE csv_daily_change END AS daily_change,
    price_as_of, created_at, prev_close, account, balance_as_of
FROM decided;

COMMENT ON VIEW public.asset_balances_view IS '保有残高と共有株価の合成。取込日より古い共有終値は、残高基準日から分割をまたぐ場合、CSVの現在値がない場合、現在値と前日比が一致する場合に使う';
