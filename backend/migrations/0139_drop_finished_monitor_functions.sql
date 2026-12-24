-- contract: 前のリリース(#2578)で Worker がこの2関数を呼ばなくなり、本番に反映済み
SET LOCAL lock_timeout = '5s';

DROP FUNCTION public.range_check_violation_counts_v2();
DROP FUNCTION public.db_stats_monitor_counts_v2();
