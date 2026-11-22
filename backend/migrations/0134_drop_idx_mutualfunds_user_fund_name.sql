-- no-transaction
-- contract: idx_scan が 0 の索引を外す(#2126-12)。投信のファンド名検索は OR 条件で別索引を使わず、facet 集計は GROUP BY のため不要。
DROP INDEX CONCURRENTLY IF EXISTS public.idx_mutualfunds_user_fund_name;
