use crate::db::{Bind, Db, DbError};
use crate::errors::ApiError;
use sha2::{Digest, Sha256};
use shared::value::UserId;
use time::OffsetDateTime;

pub fn token_hash(plaintext: &str) -> Vec<u8> {
    Sha256::digest(plaintext.as_bytes()).to_vec()
}

fn new_plaintext_token() -> String {
    let a = uuid::Uuid::new_v4().simple().to_string();
    let b = uuid::Uuid::new_v4().simple().to_string();
    format!("{a}{b}")
}

pub async fn get_setting(pool: &Db, user_id: UserId) -> Result<bool, DbError> {
    crate::db::query_scalar::<bool>(
        "SELECT login_notify_enabled FROM users WHERE id = $1",
        vec![Bind::from(user_id)],
    )
    .fetch_one_with_user(pool, user_id)
    .await
}

pub async fn set_setting(pool: &Db, user_id: UserId, enabled: bool) -> Result<bool, DbError> {
    let mut tx = pool.begin_with_user(user_id).await?;
    let updated = crate::db::query_scalar::<bool>(
        "UPDATE users SET login_notify_enabled = $2, updated_at = NOW() WHERE id = $1 RETURNING login_notify_enabled",
        vec![Bind::from(user_id), Bind::from(enabled)],
    )
    .fetch_one(&mut tx)
    .await?;
    tx.commit().await?;
    Ok(updated)
}

pub async fn recent_send_count(pool: &Db, user_id: UserId) -> Result<i64, DbError> {
    crate::db::query_scalar::<i64>(
        "SELECT COUNT(*) FROM login_notify_tokens WHERE user_id = $1 AND created_at > NOW() - INTERVAL '1 hour'",
        vec![Bind::from(user_id)],
    )
    .fetch_one_with_user(pool, user_id)
    .await
}

pub async fn issue_token(pool: &Db, user_id: UserId) -> Result<String, DbError> {
    let plaintext = new_plaintext_token();
    let mut tx = pool.begin_with_user(user_id).await?;
    crate::db::query(
        "INSERT INTO login_notify_tokens (user_id, token_hash) VALUES ($1, $2)",
        vec![Bind::from(user_id), Bind::Bytes(token_hash(&plaintext))],
    )
    .execute(&mut tx)
    .await?;
    tx.commit().await?;
    Ok(plaintext)
}

pub async fn peek_token(
    pool: &Db,
    plaintext: &str,
) -> Result<Option<(UserId, OffsetDateTime)>, DbError> {
    let mut tx = pool.begin_restricted().await?;
    let token = crate::db::query(
        "SELECT * FROM login_notify_peek_v2($1)",
        vec![Bind::Bytes(token_hash(plaintext))],
    )
    .fetch_optional::<(UserId, OffsetDateTime), _>(&mut tx)
    .await?;
    tx.commit().await?;
    Ok(token)
}

pub async fn consume_token(pool: &Db, plaintext: &str) -> Result<Option<UserId>, DbError> {
    let mut tx = pool.begin_restricted().await?;
    let user_id = crate::db::query_scalar::<Option<UserId>>(
        "SELECT login_notify_consume_v2($1)",
        vec![Bind::Bytes(token_hash(plaintext))],
    )
    .fetch_one(&mut tx)
    .await?;
    tx.commit().await?;
    Ok(user_id)
}

pub async fn prune_old_tokens_and_views(pool: &Db) -> Result<u64, ApiError> {
    let deleted = crate::db::query_scalar::<i64>(
        "SELECT public.prune_login_notify_tokens_and_admin_views_v2()",
        vec![],
    )
    .fetch_one(pool)
    .await?;
    u64::try_from(deleted).map_err(|_| ApiError::Internal("通知・閲覧記録の削除件数が不正です"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_hash_is_stable_and_hides_plaintext() {
        let hash = token_hash("abcdef");
        assert_eq!(hash, token_hash("abcdef"));
        assert_ne!(hash, token_hash("abcdeg"));
        assert!(!hex::encode(&hash).contains("abcdef"));
    }

    #[tokio::test]
    async fn prune_propagates_database_failure() {
        let pool = crate::db::connect_pool_lazy("postgres://localhost/test_db", 1).unwrap();
        pool.close().await;
        assert!(matches!(
            super::prune_old_tokens_and_views(&pool).await,
            Err(ApiError::Database(_))
        ));
    }

    #[tokio::test]
    #[ignore = "requires Docker to run Postgres container"]
    async fn old_tokens_and_views_are_pruned_and_recent_rows_remain() {
        let (pool, _node) = crate::test_db::start_test_pool().await;
        let user_id: UserId = crate::db::query_scalar(
            "INSERT INTO users (google_id, email) VALUES ('prune-test', 'prune-test@example.com') RETURNING id",
            vec![],
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        crate::db::query(
            "INSERT INTO login_notify_tokens (user_id, token_hash, created_at, expires_at, used_at)
              VALUES ($1, $2, NOW() - INTERVAL '91 days', NOW() - INTERVAL '90 days', NOW() - INTERVAL '90 days'),
                     ($1, $3, NOW() - INTERVAL '91 days', NOW() - INTERVAL '90 days', NULL),
                     ($1, $4, NOW(), NOW() + INTERVAL '1 day', NOW()),
                     ($1, $5, NOW(), NOW() + INTERVAL '1 day', NULL)",
            vec![
                Bind::from(user_id),
                Bind::Bytes(vec![1; 32]),
                Bind::Bytes(vec![2; 32]),
                Bind::Bytes(vec![3; 32]),
                Bind::Bytes(vec![4; 32]),
            ],
        )
        .execute(&pool)
        .await
        .unwrap();
        crate::db::query(
            "INSERT INTO admin_login_views (user_id, occurred_at)
              VALUES ($1, NOW() - INTERVAL '366 days'), ($1, NOW())",
            vec![Bind::from(user_id)],
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(prune_old_tokens_and_views(&pool).await.unwrap(), 3);
        let remaining_tokens: i64 = crate::db::query_scalar(
            "SELECT COUNT(*) FROM login_notify_tokens WHERE user_id = $1",
            vec![Bind::from(user_id)],
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(remaining_tokens, 2);
        let remaining_views: i64 = crate::db::query_scalar(
            "SELECT COUNT(*) FROM admin_login_views WHERE user_id = $1",
            vec![Bind::from(user_id)],
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(remaining_views, 1);
        let restricted: bool = crate::db::query_scalar(
            "SELECT has_function_privilege('app_restricted', 'public.prune_login_notify_tokens_and_admin_views_v2()', 'EXECUTE')",
            vec![],
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(!restricted);
        let worker: bool = crate::db::query_scalar(
            "SELECT has_function_privilege('app_worker', 'public.prune_login_notify_tokens_and_admin_views_v2()', 'EXECUTE')",
            vec![],
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(worker);
        let is_definer: bool = crate::db::query_scalar(
            "SELECT prosecdef FROM pg_proc WHERE oid = 'public.prune_login_notify_tokens_and_admin_views_v2()'::regprocedure",
            vec![],
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(is_definer);
    }
}
