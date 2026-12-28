SET LOCAL lock_timeout = '5s';

-- contract: 公開中の Worker は認証 v2 と配当 v3 を使用する。
DROP FUNCTION public.auth_session_last_used_at(bytea);
DROP FUNCTION public.auth_session_user_by_token_with_idle_timeout(bytea, timestamptz, boolean);
DROP FUNCTION public.auth_lookup_user_id_by_session_with_idle_timeout(bytea, timestamptz);

SET ROLE app_shared_write_executor;
DROP FUNCTION public.dividend_cache_apply_success_v2(text, numeric, varchar);
RESET ROLE;
