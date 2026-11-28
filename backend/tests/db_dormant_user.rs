#![allow(clippy::unwrap_used)]

use backend::db::{self, Bind, Executor};
use uuid::Uuid;

mod common;

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn dormant_maintenance_excludes_admins_and_cascades_only_after_grace_period() {
    let (_, worker, admin, _node) = common::owner_pool().await;
    admin
        .batch_execute(
            "INSERT INTO users (id, google_id, email, last_login_at) VALUES
               ('00000000-0000-0000-0000-000000000001', 'inactive', 'inactive@example.invalid', now() - interval '181 days'),
               ('00000000-0000-0000-0000-000000000002', 'admin', 'ADMIN@example.invalid', now() - interval '181 days'),
               ('00000000-0000-0000-0000-000000000003', 'unknown', 'unknown@example.invalid', NULL),
               ('00000000-0000-0000-0000-000000000004', 'active', 'active@example.invalid', now() - interval '179 days'),
               ('00000000-0000-0000-0000-000000000005', 'grace', 'grace@example.invalid', now() - interval '250 days');
             UPDATE users SET dormant_warned_at = now() - interval '29 days' WHERE google_id = 'grace';
             INSERT INTO sessions (user_id, token_hash) VALUES
               ('00000000-0000-0000-0000-000000000001', decode(repeat('ab', 32), 'hex'));",
        )
        .await
        .unwrap();
    let admins = vec!["admin@example.invalid".to_owned()];
    let claim = || {
        db::query(
            "SELECT user_id FROM public.dormant_warning_candidate_v2($1, $2)",
            vec![Bind::from(admins.clone()), Bind::Null],
        )
    };
    let user = Uuid::from_u128(1);
    let mut tx = worker.begin().await.unwrap();
    assert_eq!(
        claim().fetch_one::<(Uuid,), _>(&mut tx).await.unwrap().0,
        user
    );
    tx.rollback().await.unwrap();
    let mut tx = worker.begin().await.unwrap();
    assert_eq!(
        claim().fetch_one::<(Uuid,), _>(&mut tx).await.unwrap().0,
        user
    );
    assert!(
        db::query_scalar::<bool>(
            "SELECT public.record_dormant_warning_v2($1, $2)",
            vec![Bind::from(admins.clone()), Bind::from(user)],
        )
        .fetch_one(&mut tx)
        .await
        .unwrap()
    );
    tx.commit().await.unwrap();
    assert!(
        claim()
            .fetch_optional::<(Uuid,), _>(&worker)
            .await
            .unwrap()
            .is_none()
    );

    let prune = || {
        db::query_scalar::<i64>(
            "SELECT public.prune_dormant_users_v2($1)",
            vec![Bind::from(admins.clone())],
        )
    };
    assert_eq!(prune().fetch_one(&worker).await.unwrap(), 0);
    admin
        .batch_execute(
            "UPDATE users SET dormant_warned_at = now() - interval '31 days'
             WHERE google_id IN ('inactive', 'admin')",
        )
        .await
        .unwrap();
    assert_eq!(prune().fetch_one(&worker).await.unwrap(), 1);
    assert_eq!(prune().fetch_one(&worker).await.unwrap(), 0);
    assert_eq!(
        db::query_scalar::<i64>("SELECT count(*) FROM sessions", vec![])
            .fetch_one(&admin)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        db::query_scalar::<i64>("SELECT count(*) FROM users", vec![])
            .fetch_one(&admin)
            .await
            .unwrap(),
        4
    );
    let mut restricted = worker.begin_restricted().await.unwrap();
    assert!(prune().fetch_one(&mut restricted).await.is_err());
}
