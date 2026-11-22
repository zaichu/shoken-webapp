-- no-transaction
-- contract: idx_scan が 0 の索引を外す(#2126-12)。国内株式の銘柄コード検索は OR 条件で別索引を使わず、facet 集計は GROUP BY のため不要。使う account は残す。
DROP INDEX CONCURRENTLY IF EXISTS public.idx_domestic_stocks_user_security_code;
