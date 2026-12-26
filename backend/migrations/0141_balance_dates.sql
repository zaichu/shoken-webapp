SET LOCAL lock_timeout = '5s';

ALTER TABLE public.asset_balances ADD COLUMN balance_as_of date;
ALTER TABLE public.fund_balances ADD COLUMN balance_as_of date, ADD COLUMN csv_price_as_of date;

COMMENT ON COLUMN public.asset_balances.balance_as_of IS 'CSV に明記された保有基準日';
COMMENT ON COLUMN public.fund_balances.balance_as_of IS 'CSV に明記された保有基準日';
COMMENT ON COLUMN public.fund_balances.csv_price_as_of IS 'CSV に明記された基準価額の日付';
COMMENT ON COLUMN public.fund_balances.price_as_of IS '旧版互換の基準日。CSV に日付がない場合は推定日';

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
    price_as_of, created_at, prev_close, account, balance_as_of
FROM decided;

CREATE OR REPLACE VIEW public.fund_balances_view WITH (security_invoker = true) AS
WITH decided AS (
 SELECT fb.*,
    fp.nav AS shared_nav,
    fp.prev_day_change AS shared_day_change,
    fp.price_as_of AS shared_as_of,
    public.fund_expected_nav_date(now()) AS expected_nav_date,
    CASE WHEN fp.price_as_of >= public.fund_expected_nav_date(now()) THEN true
         WHEN fb.csv_price_as_of >= public.fund_expected_nav_date(now()) THEN false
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
         ELSE COALESCE(d.csv_price_as_of >= d.expected_nav_date, false)
    END AS nav_is_latest,
    d.expected_nav_date, d.balance_as_of,
    CASE WHEN d.use_shared THEN d.shared_as_of ELSE d.csv_price_as_of END AS confirmed_price_as_of
   FROM decided d;
