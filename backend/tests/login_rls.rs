#![allow(clippy::unwrap_used, clippy::expect_used)]

use backend::{
    db::{self, Bind, Db, Executor, connect_pool_lazy, run_migrations},
    models::user::GoogleUserInfo,
    services::{
        auth,
        login_event::{self, ClientInfo, LoginOutcome},
    },
    test_constants::POSTGRES_TAG,
};
use shared::value::UserId;
use testcontainers::{ImageExt, runners::AsyncRunner};
use testcontainers_modules::postgres::Postgres;

async fn visible_cache_rows(pool: &Db, code: &str) -> i64 {
    db::query_scalar::<i64>(
        "SELECT count(*) FROM public.dividend_per_share_cache WHERE security_code = $1",
        vec![Bind::from(code)],
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn owner_pool() -> (Db, Db, Db, impl Drop) {
    let node = Postgres::default()
        .with_tag(POSTGRES_TAG)
        .start()
        .await
        .unwrap();
    let port = node.get_host_port_ipv4(5432).await.unwrap();
    let admin = connect_pool_lazy(
        &format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres"),
        1,
    )
    .unwrap();
    // 関数所有ロールを作るため、実行ロールに限定的な CREATEROLE 権限を与える。
    admin
        .batch_execute(
            "CREATE ROLE login_test_owner LOGIN PASSWORD 'test' CREATEROLE NOSUPERUSER BYPASSRLS;
         GRANT CREATE ON DATABASE postgres TO login_test_owner;
         GRANT CREATE ON SCHEMA public TO login_test_owner WITH GRANT OPTION;
         CREATE ROLE app_restricted NOLOGIN;
         GRANT app_restricted TO login_test_owner WITH ADMIN TRUE, SET TRUE, INHERIT FALSE;",
        )
        .await
        .unwrap();
    let pool = connect_pool_lazy(
        &format!("postgres://login_test_owner:test@127.0.0.1:{port}/postgres"),
        1,
    )
    .unwrap();
    run_migrations(&pool)
        .await
        .expect("非 superuser のテスト用 owner で migration を適用");
    admin
        .batch_execute(
            "ALTER FUNCTION public.auth_lookup_user_id_by_session_with_idle_timeout(bytea, timestamptz) OWNER TO postgres;
             ALTER FUNCTION public.auth_session_user_by_token_with_idle_timeout(bytea, timestamptz, boolean) OWNER TO postgres;
             ALTER FUNCTION public.auth_lookup_user_id_by_session_v2(bytea) OWNER TO postgres;
             ALTER FUNCTION public.auth_session_user_by_token_v2(bytea) OWNER TO postgres;
             ALTER FUNCTION public.auth_session_last_used_at(bytea) OWNER TO postgres;
             ALTER FUNCTION public.auth_delete_session_by_token(bytea) OWNER TO postgres;
             ALTER FUNCTION public.auth_upsert_user(text, text, text, text) OWNER TO postgres;
             ALTER FUNCTION public.auth_rotate_session(uuid, bytea, bytea) OWNER TO postgres;",
        )
        .await
        .unwrap();
    admin
        .batch_execute("ALTER ROLE login_test_owner NOBYPASSRLS")
        .await
        .unwrap();
    admin
        .batch_execute("ALTER ROLE app_worker PASSWORD 'test'")
        .await
        .unwrap();
    let worker = connect_pool_lazy(
        &format!("postgres://app_worker:test@127.0.0.1:{port}/postgres"),
        1,
    )
    .unwrap();
    // 本番の障害の再現: RLS が有効でポリシーが無いと、行があっても app_worker からは 0 行に見える。
    pool.batch_execute(
        "INSERT INTO public.dividend_per_share_cache (security_code, status) VALUES ('0000', 'ok');
         DROP POLICY app_worker_shared_read ON public.dividend_per_share_cache;
         DROP POLICY app_worker_shared_read ON public.market_data_provider_rate_control;
         DROP POLICY app_worker_shared_read ON public.stock;
         DROP POLICY app_worker_shared_read ON public.security_prices;
         DROP POLICY app_worker_shared_read ON public.fund_prices;
         DROP POLICY app_worker_shared_read ON public.fund_codes",
    )
    .await
    .unwrap();
    assert_eq!(visible_cache_rows(&worker, "0000").await, 0);
    pool.batch_execute(include_str!(
        "../migrations/archive/0036_shared_table_worker_rls.sql"
    ))
    .await
    .expect("RLS 有効化後に共有表 policy を適用");
    assert_eq!(visible_cache_rows(&worker, "0000").await, 1);
    pool.batch_execute("DELETE FROM public.dividend_per_share_cache WHERE security_code = '0000'")
        .await
        .unwrap();
    let (member, can_set) = db::query(
        "SELECT pg_has_role(current_user, 'app_restricted', 'MEMBER'), pg_has_role(current_user, 'app_restricted', 'SET')",
        vec![],
    ).fetch_one::<(bool, bool), _>(&pool).await.unwrap();
    assert!(member, "CREATEROLE による自動所属がある");
    assert!(can_set, "所属だけでなく SET ROLE の許可が必要");
    let owner_is_non_superuser = db::query_scalar::<bool>(
        "SELECT rolcanlogin AND NOT rolsuper AND NOT rolbypassrls
         FROM pg_catalog.pg_roles WHERE rolname = current_user",
        vec![],
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        owner_is_non_superuser,
        "旧 postgres 接続相当は非 superuser のはず"
    );
    (pool, worker, admin, node)
}

async fn login(
    pool: &Db,
    info: &GoogleUserInfo,
    with_device: bool,
) -> (auth::SessionToken, UserId) {
    if with_device {
        let (token, user, _) = auth::upsert_user_rotate_session_with_login_event(
            pool,
            info,
            vec![11; 32],
            &ClientInfo {
                country: Some("JP".into()),
                region: Some("13".into()),
                browser: Some("chrome".into()),
                os: Some("windows".into()),
            },
        )
        .await
        .expect("端末付きの本番ログイン取引");
        assert_eq!(user.name, info.name);
        (token, user.id)
    } else {
        let token = auth::upsert_user_and_rotate_session(pool, info)
            .await
            .expect("端末なしのログイン取引");
        let id = auth::select_user_id_by_session(pool, token)
            .await
            .unwrap()
            .unwrap();
        (token, id)
    }
}

async fn assert_owner_reset(pool: &Db) {
    let (role, setting) = db::query(
        "SELECT current_user::text, current_setting('app.current_user_id', true)",
        vec![],
    )
    .fetch_one::<(String, Option<String>), _>(pool)
    .await
    .unwrap();
    assert_eq!(role, "login_test_owner");
    assert!(setting.is_none_or(|value| value.is_empty()));
}

async fn login_case(existing: bool, with_device: bool) {
    let (pool, _, _, _node) = owner_pool().await;
    let mut info = GoogleUserInfo {
        sub: "login-rls-synthetic".into(),
        email: "login-rls@example.com".into(),
        name: Some("架空の長い名前のログイン利用者".into()),
        picture_url: None,
    };
    let previous = if existing {
        Some(login(&pool, &info, with_device).await)
    } else {
        None
    };
    info.name = Some("更新した架空の長い名前のログイン利用者".into());
    let (token, id) = login(&pool, &info, with_device).await;
    assert_owner_reset(&pool).await;
    if let Some((old_token, previous_id)) = previous {
        assert_eq!(id, previous_id);
        assert!(
            auth::select_user_id_by_session(&pool, old_token)
                .await
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(
        auth::select_user_id_by_session(&pool, token).await.unwrap(),
        Some(id)
    );
    let count: i64 = db::query_scalar(
        "SELECT COUNT(*) FROM sessions WHERE user_id = $1",
        vec![Bind::from(id)],
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 1);
    if with_device {
        let events = login_event::list_login_history(&pool, id, 10, 0)
            .await
            .unwrap();
        assert_eq!(events.len(), if existing { 2 } else { 1 });
        assert!(
            events
                .iter()
                .any(|e| e.result == LoginOutcome::NewDevice.as_str())
        );
        if existing {
            assert!(
                events
                    .iter()
                    .any(|e| e.result == LoginOutcome::Success.as_str())
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn login_rls_new_without_device() {
    login_case(false, false).await;
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn login_rls_existing_without_device() {
    login_case(true, false).await;
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn login_rls_new_with_device() {
    login_case(false, true).await;
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn login_rls_existing_with_device() {
    login_case(true, true).await;
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn login_rls_repairs_existing_membership_without_inheriting() {
    let (pool, _, admin, _node) = owner_pool().await;
    admin
        .batch_execute(
            "REVOKE app_restricted FROM login_test_owner CASCADE;
             GRANT app_restricted TO login_test_owner WITH ADMIN TRUE, SET FALSE, INHERIT FALSE",
        )
        .await
        .unwrap();
    let (member_without_inherit, can_set) = db::query(
        "SELECT pg_has_role(current_user, 'app_restricted', 'MEMBER') AND NOT pg_has_role(current_user, 'app_restricted', 'USAGE'), pg_has_role(current_user, 'app_restricted', 'SET')",
        vec![],
    ).fetch_one::<(bool, bool), _>(&pool).await.unwrap();
    assert!(member_without_inherit);
    assert!(!can_set);
    let mut tx = pool.begin().await.unwrap();
    let error = db::query("SELECT app_enter($1)", vec![Bind::from(uuid::Uuid::nil())])
        .execute(&mut tx)
        .await
        .unwrap_err();
    assert_eq!(
        error.sql_state(),
        Some(db::SqlState::INSUFFICIENT_PRIVILEGE)
    );
    assert_eq!(
        backend::errors::ApiError::Database(error).code(),
        "DATABASE_ERROR"
    );
    tx.rollback().await.unwrap();
    for _ in 0..2 {
        pool.batch_execute(include_str!(
            "../migrations/archive/0029_app_restricted_set_option.sql"
        ))
        .await
        .unwrap();
    }
    let (can_set, inherits) = db::query(
        "SELECT pg_has_role(current_user, 'app_restricted', 'SET'), pg_has_role(current_user, 'app_restricted', 'USAGE')",
        vec![],
    ).fetch_one::<(bool, bool), _>(&pool).await.unwrap();
    assert!(can_set);
    assert!(!inherits);
    let info = GoogleUserInfo {
        sub: "repaired-google".into(),
        email: "repaired@example.com".into(),
        name: None,
        picture_url: None,
    };
    login(&pool, &info, true).await;
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn login_rls_transaction_settings_reset() {
    let (pool, _, _, _node) = owner_pool().await;
    for commit in [true, false] {
        let mut tx = pool.begin().await.unwrap();
        let before = db::query_scalar::<i32>("SELECT pg_backend_pid()", vec![])
            .fetch_one(&mut tx)
            .await
            .unwrap();
        db::query("SELECT app_enter($1)", vec![Bind::from(uuid::Uuid::nil())])
            .execute(&mut tx)
            .await
            .unwrap();
        let (role, after) = db::query("SELECT current_user::text, pg_backend_pid()", vec![])
            .fetch_one::<(String, i32), _>(&mut tx)
            .await
            .unwrap();
        assert_eq!(role, "app_restricted");
        assert_eq!(before, after);
        if commit {
            tx.commit().await.unwrap();
        } else {
            tx.rollback().await.unwrap();
        }
        assert_owner_reset(&pool).await;
    }
    let mut tx = pool.begin().await.unwrap();
    db::query("SELECT app_enter($1)", vec![Bind::from(uuid::Uuid::nil())])
        .execute(&mut tx)
        .await
        .unwrap();
    drop(tx);
    assert_owner_reset(&pool).await;
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn auth_paths_use_limited_functions() {
    let (pool, _, _, _node) = owner_pool().await;

    let (is_super, can_bypass): (bool, bool) = db::query(
        "SELECT rolsuper, rolbypassrls FROM pg_roles WHERE rolname = CURRENT_USER",
        vec![],
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!is_super, "通常接続ロールは NOSUPERUSER であること");
    assert!(!can_bypass, "通常接続ロールは NOBYPASSRLS であること");

    for signature in [
        "public.auth_session_user_by_token_with_idle_timeout(bytea, timestamptz, boolean)",
        "public.auth_lookup_user_id_by_session_with_idle_timeout(bytea, timestamptz)",
        "public.auth_session_last_used_at(bytea)",
        "public.auth_delete_session_by_token(bytea)",
        "public.auth_rotate_session(uuid, bytea, bytea)",
        "public.auth_upsert_user(text, text, text, text)",
        "public.auth_session_user_by_token_v2(bytea)",
        "public.auth_lookup_user_id_by_session_v2(bytea)",
        "public.login_notify_peek_v2(bytea)",
        "public.login_notify_consume_v2(bytea)",
    ] {
        let executable = db::query_scalar::<bool>(
            format!("SELECT has_function_privilege('app_restricted', '{signature}', 'EXECUTE')"),
            vec![],
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(executable, "{signature} は app_restricted が実行できるはず");
        let public = db::query_scalar::<bool>(
            format!("SELECT has_function_privilege('public', '{signature}', 'EXECUTE')"),
            vec![],
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(!public, "{signature} は public から実行できないはず");
        let is_definer = db::query_scalar::<bool>(
            "SELECT prosecdef FROM pg_proc WHERE oid = $1::regprocedure",
            vec![Bind::from(signature)],
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(is_definer, "{signature} は DEFINER のはず");
    }
    // 旧 login_notify_*_by_token は削除済みで存在しない
    for signature in [
        "public.login_notify_peek_by_token(bytea)",
        "public.login_notify_consume_by_token(bytea)",
    ] {
        let exists = db::query_scalar::<bool>(
            "SELECT to_regprocedure($1) IS NOT NULL",
            vec![Bind::from(signature)],
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(!exists, "{signature} は存在しないはず");
    }
    for signature in [
        "public.auth_session_user_by_token(bytea)",
        "public.auth_lookup_user_id_by_session(bytea)",
    ] {
        let exists = db::query_scalar::<bool>(
            "SELECT to_regprocedure($1) IS NOT NULL",
            vec![Bind::from(signature)],
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(!exists, "{signature} は存在しないはず");
    }
    let volatile = db::query_scalar::<String>(
        "SELECT provolatile::text FROM pg_proc WHERE oid = 'public.auth_session_user_by_token_with_idle_timeout(bytea, timestamptz, boolean)'::regprocedure",
        vec![],
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        volatile, "v",
        "最終利用時刻を更新する照会関数は VOLATILE のはず"
    );
    let config = db::query(
        "SELECT unnest(proconfig) FROM pg_proc WHERE oid = 'public.auth_session_user_by_token_with_idle_timeout(bytea, timestamptz, boolean)'::regprocedure",
        vec![],
    )
    .fetch_all::<(String,), _>(&pool)
    .await
    .unwrap();
    assert!(
        config.contains(&("search_path=public, pg_temp".to_string(),)),
        "照会関数は search_path を固定するはず"
    );
    for signature in [
        "public.auth_session_user_by_token_v2(bytea)",
        "public.auth_lookup_user_id_by_session_v2(bytea)",
    ] {
        let args = db::query_scalar::<String>(
            "SELECT pg_get_function_arguments($1::regprocedure)",
            vec![Bind::from(signature)],
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            args, "p_token_hash bytea",
            "{signature} は期限の引数を取らないはず"
        );
    }

    let mut info = GoogleUserInfo {
        sub: "auth-paths-google".into(),
        email: "auth-paths@example.com".into(),
        name: Some("架空の認証経路利用者".into()),
        picture_url: None,
    };
    let token = auth::upsert_user_and_rotate_session(&pool, &info)
        .await
        .expect("新規ログインは通るはず");
    let user = auth::select_user_by_session(&pool, token)
        .await
        .expect("通常認証の照会は通るはず")
        .expect("新規ログインのセッションがあるはず");
    assert_eq!(user.email, info.email);
    let user_id = auth::select_user_id_by_session(&pool, token)
        .await
        .expect("利用者特定は通るはず")
        .expect("利用者 ID があるはず");
    assert_eq!(user.id, user_id);

    db::query(
        "UPDATE sessions SET last_used_at = NOW() - INTERVAL '30 seconds' WHERE token_hash = $1",
        vec![Bind::Bytes(token.hash())],
    )
    .execute(&pool)
    .await
    .unwrap();
    auth::select_user_by_session(&pool, token)
        .await
        .expect("1分以内の利用は通るはず")
        .expect("有効セッションがあるはず");
    let recently_used: bool = db::query_scalar(
        "SELECT last_used_at > NOW() - INTERVAL '30 seconds' FROM sessions WHERE token_hash = $1",
        vec![Bind::Bytes(token.hash())],
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!recently_used, "1分以内の再利用で時刻を更新しないこと");

    for _ in 1..=3 {
        db::query(
            "UPDATE sessions SET last_used_at = NOW() - make_interval(mins => $2::int) WHERE token_hash = $1",
            vec![Bind::Bytes(token.hash()), Bind::from(25)],
        )
        .execute(&pool)
        .await
        .unwrap();
        assert!(
            auth::select_user_by_session(&pool, token)
                .await
                .expect("25分おきの利用は通るはず")
                .is_some(),
            "25分おきの利用も有効であること"
        );
        let recently_touched: bool = db::query_scalar(
            "SELECT last_used_at > NOW() - INTERVAL '1 minute' FROM sessions WHERE token_hash = $1",
            vec![Bind::Bytes(token.hash())],
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(recently_touched, "25分後に最終利用時刻を更新すること");
    }

    db::query(
        "UPDATE sessions SET last_used_at = NOW() - INTERVAL '31 minutes' WHERE token_hash = $1",
        vec![Bind::Bytes(token.hash())],
    )
    .execute(&pool)
    .await
    .unwrap();
    for (age, valid) in [(31, false), (29, true)] {
        db::query(
            "UPDATE sessions SET last_used_at = NOW() - make_interval(mins => $2::int) WHERE token_hash = $1",
            vec![Bind::Bytes(token.hash()), Bind::from(age)],
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            auth::select_user_by_session(&pool, token)
                .await
                .expect("idle cutoff query should succeed")
                .is_some(),
            valid,
            "{age}分無操作の有効性"
        );
    }

    db::query(
        "UPDATE sessions SET last_used_at = NOW() - INTERVAL '30 seconds' WHERE token_hash = $1",
        vec![Bind::Bytes(token.hash())],
    )
    .execute(&pool)
    .await
    .unwrap();
    auth::select_user_by_session(&pool, token)
        .await
        .expect("1分以内の連続利用は通るはず")
        .expect("1分以内の連続利用で有効性を維持するはず");
    let unchanged: bool = db::query_scalar(
        "SELECT last_used_at < NOW() - INTERVAL '20 seconds' FROM sessions WHERE token_hash = $1",
        vec![Bind::Bytes(token.hash())],
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(unchanged, "1分以内の連続要求では更新しないこと");

    for (age, valid) in [(30, false), (31, false)] {
        db::query(
            "UPDATE sessions SET last_used_at = NOW() - make_interval(mins => $2::int) WHERE token_hash = $1",
            vec![Bind::Bytes(token.hash()), Bind::from(age)],
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            auth::select_user_by_session(&pool, token)
                .await
                .expect("idle cutoff query should succeed")
                .is_some(),
            valid,
            "{age}分無操作の有効性"
        );
    }

    let unknown: auth::SessionToken = "550e8400-e29b-41d4-a716-446655440000".parse().unwrap();
    assert!(
        auth::select_user_by_session(&pool, unknown)
            .await
            .expect("未知トークンの照会は通るはず")
            .is_none(),
        "未知のトークンは未認証扱いであること"
    );
    assert!(
        auth::select_user_id_by_session(&pool, unknown)
            .await
            .expect("未知トークンの特定は通るはず")
            .is_none(),
        "未知のトークンから利用者は特定できないこと"
    );

    let info_expired = GoogleUserInfo {
        sub: "auth-paths-expired".into(),
        email: "auth-paths-expired@example.com".into(),
        name: None,
        picture_url: None,
    };
    let expired_token = auth::upsert_user_and_rotate_session(&pool, &info_expired)
        .await
        .expect("期限切れ検証用のログインは通るはず");
    db::query(
        "UPDATE sessions SET expires_at = NOW() - INTERVAL '1 second' WHERE token_hash = $1",
        vec![Bind::Bytes(expired_token.hash())],
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        auth::select_user_by_session(&pool, expired_token)
            .await
            .expect("期限切れトークンの照会は通るはず")
            .is_none(),
        "期限切れのトークンは未認証扱いであること"
    );

    info.name = Some("更新した架空の認証経路利用者".into());
    let device_token = auth::upsert_user_rotate_session_with_login_event(
        &pool,
        &info,
        vec![22; 32],
        &ClientInfo {
            country: Some("JP".into()),
            region: Some("13".into()),
            browser: Some("chrome".into()),
            os: Some("windows".into()),
        },
    )
    .await
    .expect("端末付きの再ログインは通るはず")
    .0;
    assert!(
        auth::select_user_by_session(&pool, token)
            .await
            .expect("失効トークンの照会は通るはず")
            .is_none(),
        "再ログインで旧トークンは失効すること"
    );
    let relogin_user = auth::select_user_by_session(&pool, device_token)
        .await
        .expect("再ログイン後の照会は通るはず")
        .expect("再ログインのセッションがあるはず");
    assert_eq!(relogin_user.id, user_id);
    assert_eq!(relogin_user.name, info.name);

    auth::delete_session(&pool, device_token)
        .await
        .expect("ログアウトは通るはず");
    let count: i64 = db::query_scalar(
        "SELECT COUNT(*) FROM sessions WHERE user_id = $1",
        vec![Bind::from(user_id)],
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 0, "ログアウトでセッション行が消えること");
    assert!(
        auth::select_user_by_session(&pool, device_token)
            .await
            .expect("ログアウト後の照会は通るはず")
            .is_none(),
        "ログアウト後は未認証扱いであること"
    );
    auth::delete_session(&pool, device_token)
        .await
        .expect("二重ログアウトも冪等に成功すること");

    let retoken = auth::upsert_user_and_rotate_session(&pool, &info)
        .await
        .expect("削除前のログインは通るはず");
    assert_eq!(
        auth::select_user_id_by_session(&pool, retoken)
            .await
            .expect("削除前の特定は通るはず"),
        Some(user_id)
    );
    auth::delete_account(&pool, user_id)
        .await
        .expect("アカウント削除は通るはず");
    assert!(
        auth::select_user_by_session(&pool, retoken)
            .await
            .expect("削除後の照会は通るはず")
            .is_none(),
        "アカウント削除後は未認証扱いであること"
    );
    assert!(
        auth::select_user_id_by_session(&pool, retoken)
            .await
            .expect("削除後の特定は通るはず")
            .is_none(),
        "アカウント削除後は利用者を特定できないこと"
    );
    let users: i64 = db::query_scalar(
        "SELECT COUNT(*) FROM users WHERE id = $1",
        vec![Bind::from(user_id)],
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(users, 0, "アカウント削除で利用者行が消えること");

    let info_c = GoogleUserInfo {
        sub: "auth-paths-restricted".into(),
        email: "auth-paths-restricted@example.com".into(),
        name: None,
        picture_url: None,
    };
    let (token_c, id_c) = login(&pool, &info_c, false).await;
    let mut tx = pool.begin().await.unwrap();
    db::query("SELECT app_enter($1)", vec![Bind::from(id_c)])
        .execute(&mut tx)
        .await
        .expect("app_enter は通るはず");
    let (role,): (String,) = db::query("SELECT current_user::text", vec![])
        .fetch_one(&mut tx)
        .await
        .unwrap();
    assert_eq!(role, "app_restricted");
    let restricted_user = db::query_as::<backend::models::user::User>(
        "SELECT * FROM auth_session_user_by_token_with_idle_timeout($1, $2, $3)",
        {
            let now = time::OffsetDateTime::now_utc();
            let idle = backend::config::session_idle_cutoff(now);
            vec![
                Bind::Bytes(token_c.hash()),
                Bind::from(idle),
                Bind::from(true),
            ]
        },
    )
    .fetch_optional(&mut tx)
    .await
    .expect("制限ロールで照会関数は呼べるはず")
    .expect("本人のセッションがあるはず");
    assert_eq!(restricted_user.id, id_c);
    let restricted_id = db::query_scalar::<Option<UserId>>(
        "SELECT auth_lookup_user_id_by_session_with_idle_timeout($1, $2)",
        {
            let now = time::OffsetDateTime::now_utc();
            let idle = backend::config::session_idle_cutoff(now);
            vec![Bind::Bytes(token_c.hash()), Bind::from(idle)]
        },
    )
    .fetch_one(&mut tx)
    .await
    .expect("制限ロールで特定関数は呼べるはず");
    assert_eq!(restricted_id, Some(id_c));
    tx.rollback().await.unwrap();
    assert_owner_reset(&pool).await;
}
