SET LOCAL lock_timeout = '5s';

ALTER TABLE public.users
    ADD COLUMN last_login_at timestamptz,
    ADD COLUMN dormant_warned_at timestamptz;

GRANT UPDATE (last_login_at) ON public.users TO app_restricted;

CREATE FUNCTION public.clear_dormant_warning_on_login()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $$
BEGIN
    NEW.dormant_warned_at := NULL;
    RETURN NEW;
END;
$$;
REVOKE ALL ON FUNCTION public.clear_dormant_warning_on_login() FROM PUBLIC;

CREATE TRIGGER clear_dormant_warning_on_login
    BEFORE UPDATE OF last_login_at ON public.users
    FOR EACH ROW EXECUTE FUNCTION public.clear_dormant_warning_on_login();
