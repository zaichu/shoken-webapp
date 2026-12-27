SET LOCAL lock_timeout = '5s';

DO $$
DECLARE
    grantees text;
BEGIN
    SELECT concat_ws(', ', 'PUBLIC', string_agg(quote_ident(rolname), ', '))
    INTO grantees
    FROM pg_catalog.pg_roles
    WHERE rolname IN ('app_restricted', 'app_worker', 'anon', 'authenticated', 'service_role');

    EXECUTE format(
        'REVOKE EXECUTE ON FUNCTION
            public.auth_session_last_used_at(bytea),
            public.auth_session_user_by_token_with_idle_timeout(bytea, timestamptz, boolean),
            public.auth_lookup_user_id_by_session_with_idle_timeout(bytea, timestamptz)
         FROM %s', grantees
    );
END
$$;
