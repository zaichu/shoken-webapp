SET LOCAL lock_timeout = '5s';

CREATE OR REPLACE VIEW public.fund_balances_view WITH (security_invoker = true) AS
WITH decided AS (
 SELECT fb.*,
    fp.nav AS shared_nav,
    fp.prev_day_change AS shared_day_change,
    fp.price_as_of AS shared_as_of,
    CASE WHEN fp.price_as_of >= fb.expected_nav_date THEN true
         WHEN fb.csv_is_latest THEN false
         ELSE fp.price_as_of IS NOT NULL AND fp.price_as_of >= fb.price_as_of - 3
    END AS use_shared
   FROM (
     WITH expected AS MATERIALIZED (
       SELECT public.fund_expected_nav_date(now()) AS expected_nav_date
     )
     SELECT b.*, e.expected_nav_date,
        COALESCE(b.csv_price_as_of >= e.expected_nav_date,
                 b.created_at >= (e.expected_nav_date + time '23:00') AT TIME ZONE 'Asia/Tokyo')
            AS csv_is_latest
       FROM public.fund_balances b
       CROSS JOIN expected e
   ) fb
   LEFT JOIN public.fund_codes fc ON fc.normalized_name = fb.normalized_fund_name
   LEFT JOIN public.fund_prices fp
      ON (fp.association_fund_cd)::text = (fc.association_fund_cd)::text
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
         ELSE d.csv_is_latest
    END AS nav_is_latest,
    d.expected_nav_date, d.balance_as_of,
    CASE WHEN d.use_shared THEN d.shared_as_of ELSE d.csv_price_as_of END AS confirmed_price_as_of
   FROM decided d;
