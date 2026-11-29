DO $$
BEGIN
    CREATE ROLE app_dormant_user_executor NOLOGIN BYPASSRLS;
EXCEPTION WHEN duplicate_object THEN
    ALTER ROLE app_dormant_user_executor NOLOGIN BYPASSRLS;
END
$$;

GRANT app_dormant_user_executor TO CURRENT_USER WITH SET TRUE, INHERIT FALSE;
GRANT USAGE, CREATE ON SCHEMA public TO app_dormant_user_executor;
GRANT SELECT (id, email, last_login_at, dormant_warned_at),
    UPDATE (dormant_warned_at), DELETE ON public.users TO app_dormant_user_executor;

CREATE FUNCTION public.dormant_warning_candidate_v2(p_admins text[], p_after uuid)
RETURNS TABLE(user_id uuid, email text, deletion_date date)
LANGUAGE sql VOLATILE SECURITY DEFINER
SET search_path = pg_catalog, public, pg_temp
SET row_security = off
SET timezone = 'UTC'
AS $$
    SELECT u.id, u.email::text, (now() + interval '30 days')::date
    FROM public.users AS u
    WHERE (p_after IS NULL OR u.id > p_after)
      AND u.last_login_at < now() - interval '180 days'
      AND u.dormant_warned_at IS NULL
      AND lower(u.email COLLATE "C") <> ALL(p_admins)
    ORDER BY u.id
    LIMIT 1
    FOR NO KEY UPDATE SKIP LOCKED
$$;

CREATE FUNCTION public.record_dormant_warning_v2(p_admins text[], p_user_id uuid)
RETURNS boolean
LANGUAGE sql VOLATILE SECURITY DEFINER
SET search_path = pg_catalog, public, pg_temp
SET row_security = off
SET timezone = 'UTC'
AS $$
    WITH warned AS (
        UPDATE public.users AS u
        SET dormant_warned_at = clock_timestamp()
        WHERE u.id = p_user_id
          AND u.last_login_at < now() - interval '180 days'
          AND u.dormant_warned_at IS NULL
          AND lower(u.email COLLATE "C") <> ALL(p_admins)
        RETURNING 1
    )
    SELECT EXISTS (SELECT FROM warned)
$$;

CREATE FUNCTION public.prune_dormant_users_v2(p_admins text[])
RETURNS bigint
LANGUAGE sql VOLATILE SECURITY DEFINER
SET search_path = pg_catalog, public, pg_temp
SET row_security = off
SET timezone = 'UTC'
AS $$
    WITH deleted AS (
        DELETE FROM public.users AS u
        WHERE u.dormant_warned_at < now() - interval '30 days'
          AND u.last_login_at < u.dormant_warned_at
          AND lower(u.email COLLATE "C") <> ALL(p_admins)
        RETURNING 1
    )
    SELECT count(*) FROM deleted
$$;

REVOKE ALL ON FUNCTION public.dormant_warning_candidate_v2(text[], uuid),
    public.record_dormant_warning_v2(text[], uuid), public.prune_dormant_users_v2(text[])
    FROM PUBLIC, app_restricted;
ALTER FUNCTION public.dormant_warning_candidate_v2(text[], uuid) OWNER TO app_dormant_user_executor;
ALTER FUNCTION public.record_dormant_warning_v2(text[], uuid) OWNER TO app_dormant_user_executor;
ALTER FUNCTION public.prune_dormant_users_v2(text[]) OWNER TO app_dormant_user_executor;
REVOKE CREATE ON SCHEMA public FROM app_dormant_user_executor;

SET ROLE app_dormant_user_executor;
GRANT EXECUTE ON FUNCTION public.dormant_warning_candidate_v2(text[], uuid),
    public.record_dormant_warning_v2(text[], uuid), public.prune_dormant_users_v2(text[])
    TO app_worker;
DO $$
BEGIN
    EXECUTE format(
        'GRANT EXECUTE ON FUNCTION public.dormant_warning_candidate_v2(text[], uuid), public.record_dormant_warning_v2(text[], uuid), public.prune_dormant_users_v2(text[]) TO %I',
        SESSION_USER
    );
END
$$;
RESET ROLE;
