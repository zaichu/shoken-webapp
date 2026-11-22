-- no-transaction
-- contract: idx_scan が 0 の索引を外す(#2126-12)。投信の分配金検索は一覧の ORDER BY と合わず、facet 集計は GROUP BY のため不要。
DROP INDEX CONCURRENTLY IF EXISTS public.idx_mutualfunds_user_dividends;
