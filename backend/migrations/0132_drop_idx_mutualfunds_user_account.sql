-- no-transaction
-- contract: idx_scan が 0 の索引を外す(#2126-12)。投信の口座検索は trade_date 順の一覧と facet 集計で使わず、件数も数十件のため不要。
DROP INDEX CONCURRENTLY IF EXISTS public.idx_mutualfunds_user_account;
