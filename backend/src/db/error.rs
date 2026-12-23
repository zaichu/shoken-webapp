use super::bind::Bind;
use super::tag;
use postgres_types::{ToSql, Type};
use std::pin::Pin;

pub(crate) type DbFuture<'a, T> = Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn db_future<'a, T>(
    fut: impl std::future::Future<Output = T> + Send + 'a,
) -> DbFuture<'a, T> {
    Box::pin(fut)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn db_future<'a, T>(fut: impl std::future::Future<Output = T> + 'a) -> DbFuture<'a, T> {
    // wasm32 はシングルスレッドのため Send 化は安全。axum の handler が
    // `Future: Send` を要求するため `Rc<Client>` を跨ぐ future を包む
    Box::pin(worker::send::SendFuture::new(fut))
}

/// DB 実行エラー。`sql_state()` で PostgreSQL の SQLSTATE を取り出せる
#[derive(Debug)]
pub enum DbError {
    /// tokio-postgres が返すエラー（接続・クエリ実行・デコード）
    Pg(tokio_postgres::Error),
    /// 行が見つからない（fetch_one 相当）
    RowNotFound,
    /// プール取得失敗・接続設定など Postgres 以外の失敗
    Other(String),
    /// SQLSTATE を直接保持するエラー（Worker 経路・テスト用）
    State {
        state: tokio_postgres::error::SqlState,
        message: String,
    },
    /// トランザクション接続を利用できない
    TransactionUnavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbErrorKind {
    NotFound,
    UniqueViolation,
    ForeignKeyViolation,
    Other,
}

impl DbError {
    pub fn sql_state(&self) -> Option<tokio_postgres::error::SqlState> {
        match self {
            Self::Pg(e) => e.as_db_error().map(|e| e.code().clone()),
            Self::State { state, .. } => Some(state.clone()),
            Self::RowNotFound | Self::Other(_) | Self::TransactionUnavailable => None,
        }
    }

    pub fn kind(&self) -> DbErrorKind {
        if matches!(self, Self::RowNotFound) {
            DbErrorKind::NotFound
        } else {
            match self.sql_state() {
                Some(s) if s == tokio_postgres::error::SqlState::UNIQUE_VIOLATION => {
                    DbErrorKind::UniqueViolation
                }
                Some(s) if s == tokio_postgres::error::SqlState::FOREIGN_KEY_VIOLATION => {
                    DbErrorKind::ForeignKeyViolation
                }
                _ => DbErrorKind::Other,
            }
        }
    }

    pub fn is_unique_violation(&self) -> bool {
        matches!(self.kind(), DbErrorKind::UniqueViolation)
    }

    pub fn is_foreign_key_violation(&self) -> bool {
        matches!(self.kind(), DbErrorKind::ForeignKeyViolation)
    }
}

impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pg(e) => write!(f, "{e}"),
            Self::RowNotFound => f.write_str("no rows returned by a query that expected one"),
            Self::Other(m) => f.write_str(m),
            Self::State { message, .. } => f.write_str(message),
            Self::TransactionUnavailable => f.write_str("トランザクションの接続がありません"),
        }
    }
}

impl std::error::Error for DbError {}

impl From<tokio_postgres::Error> for DbError {
    fn from(e: tokio_postgres::Error) -> Self {
        Self::Pg(e)
    }
}

/// クエリを実行できる相手。`Db`（プール/共有クライアント）と `Tx`（トランザクション）
/// の双方に実装し、`&Db`/`&mut Tx` でも呼べるようにする
pub trait Executor {
    fn query_rows<'a>(
        &'a self,
        sql: &'a str,
        params: &'a [Bind],
    ) -> DbFuture<'a, Result<Vec<tokio_postgres::Row>, DbError>>;
    fn execute<'a>(
        &'a self,
        sql: &'a str,
        params: &'a [Bind],
    ) -> DbFuture<'a, Result<u64, DbError>>;
    /// `BEGIN`/`COMMIT` や複数文（migration）など、パラメータなしの一括実行
    fn batch_execute<'a>(&'a self, sql: &'a str) -> DbFuture<'a, Result<(), DbError>>;
}

/// `query_typed`/`execute_typed` に渡す「値 + 宣言型」のペア列。
/// Hyperdrive（caching 無効）では `query()`/`execute()` の untyped prepare が
/// 1接続2回目の呼び出しで接続を desync/Closed にするため、型を明示して
/// Parse+Bind+Execute を1往復に固める typed 経路を native/wasm 共通で使う
pub(crate) fn typed_params(params: &[Bind]) -> Vec<(&(dyn ToSql + Sync), Type)> {
    params
        .iter()
        .map(|p| (p as &(dyn ToSql + Sync), p.declared_type()))
        .collect()
}

impl DbError {
    pub(crate) fn log(&self, op: &'static str, sql: &str) {
        let pg = match self {
            Self::Pg(e) => e.as_db_error(),
            _ => None,
        };
        let kind = match self {
            Self::Pg(e) if e.is_closed() => "closed",
            Self::Pg(_) if pg.is_some() => "database",
            Self::Pg(_) => "client",
            Self::RowNotFound => "row_not_found",
            Self::Other(_) => "other",
            Self::State { .. } => "database",
            Self::TransactionUnavailable => "transaction_unavailable",
        };
        let state = self.sql_state();
        let sqlstate = state
            .as_ref()
            .map_or("-", tokio_postgres::error::SqlState::code);
        let constraint = pg.and_then(|e| e.constraint()).unwrap_or("-");
        let routine = pg.and_then(|e| e.routine()).unwrap_or("-");
        let statement = tag::query_tag(sql);
        #[cfg(target_arch = "wasm32")]
        worker::console_error!(
            "DB {op} 失敗 kind={kind} sqlstate={sqlstate} constraint={constraint} routine={routine} statement={statement}"
        );
        #[cfg(not(target_arch = "wasm32"))]
        tracing::error!(
            op,
            kind,
            sqlstate,
            constraint,
            routine,
            statement,
            "DB 失敗"
        );
    }
}

pub(crate) fn db_err(op: &'static str, sql: &str, e: tokio_postgres::Error) -> DbError {
    let error = DbError::Pg(e);
    error.log(op, sql);
    error
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::db::DbErrorKind;

    #[test]
    fn db_error_kind_classifies_four_categories() {
        let other_state = DbError::State {
            state: tokio_postgres::error::SqlState::NOT_NULL_VIOLATION,
            message: "db error".to_string(),
        };
        for (error, expected) in [
            (DbError::RowNotFound, DbErrorKind::NotFound),
            (
                DbError::State {
                    state: tokio_postgres::error::SqlState::UNIQUE_VIOLATION,
                    message: "db error".to_string(),
                },
                DbErrorKind::UniqueViolation,
            ),
            (
                DbError::State {
                    state: tokio_postgres::error::SqlState::FOREIGN_KEY_VIOLATION,
                    message: "db error".to_string(),
                },
                DbErrorKind::ForeignKeyViolation,
            ),
            (other_state, DbErrorKind::Other),
            (DbError::Other("db error".to_string()), DbErrorKind::Other),
            (DbError::TransactionUnavailable, DbErrorKind::Other),
        ] {
            assert_eq!(error.kind(), expected);
        }
    }

    #[test]
    fn db_error_violation_predicates_match_kind() {
        let unique = DbError::State {
            state: tokio_postgres::error::SqlState::UNIQUE_VIOLATION,
            message: "db error".to_string(),
        };
        assert!(unique.is_unique_violation());
        assert!(!unique.is_foreign_key_violation());
        let foreign_key = DbError::State {
            state: tokio_postgres::error::SqlState::FOREIGN_KEY_VIOLATION,
            message: "db error".to_string(),
        };
        assert!(!foreign_key.is_unique_violation());
        assert!(foreign_key.is_foreign_key_violation());
        for error in [
            DbError::RowNotFound,
            DbError::Other("db error".to_string()),
            DbError::TransactionUnavailable,
            DbError::State {
                state: tokio_postgres::error::SqlState::NOT_NULL_VIOLATION,
                message: "db error".to_string(),
            },
        ] {
            assert!(!error.is_unique_violation());
            assert!(!error.is_foreign_key_violation());
        }
    }

    #[derive(Clone, Default)]
    struct LogCapture(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

    impl tracing::Subscriber for LogCapture {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            true
        }

        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }

        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
        fn enter(&self, _: &tracing::span::Id) {}
        fn exit(&self, _: &tracing::span::Id) {}

        #[expect(
            clippy::unwrap_used,
            reason = "テスト用のログ収集で、書き込みやロックに失敗したらテストを落とす"
        )]
        fn event(&self, event: &tracing::Event<'_>) {
            struct Fields(String);
            impl tracing::field::Visit for Fields {
                fn record_debug(
                    &mut self,
                    field: &tracing::field::Field,
                    value: &dyn std::fmt::Debug,
                ) {
                    use std::fmt::Write;
                    write!(self.0, " {}={value:?}", field.name()).unwrap();
                }
            }
            let mut fields = Fields(event.metadata().level().to_string());
            event.record(&mut fields);
            self.0.lock().unwrap().push(fields.0);
        }
    }

    #[test]
    fn db_error_log_omits_sql_and_error_text() {
        let capture = LogCapture::default();
        let error = "invalid_secret_connection"
            .parse::<tokio_postgres::Config>()
            .unwrap_err();
        tracing::subscriber::with_default(capture.clone(), || {
            db_err("query", "SELECT 'private_sql_value'", error);
        });
        let entries = capture.0.lock().unwrap();
        assert_eq!(entries.len(), 1);
        assert!(entries[0].starts_with("ERROR"));
        assert!(entries[0].contains("sqlstate="));
        assert!(!entries[0].contains("private_sql_value"));
        assert!(!entries[0].contains("invalid_secret_connection"));
        assert!(!entries[0].contains("error="));
    }

    #[tokio::test]
    #[ignore = "requires Docker to run Postgres container"]
    async fn db_error_log_keeps_sqlstate_constraint_and_routine_only() {
        let (pool, _node) = crate::test_db::start_test_pool().await;
        let rows = pool
            .query_rows(
                "SELECT auth_upsert_user($1, $2, $3, $4)",
                &[
                    Bind::from("log-test-google"),
                    Bind::from("log-test@example.com"),
                    Bind::from(None::<&str>),
                    Bind::from(None::<&str>),
                ],
            )
            .await
            .unwrap();
        let id: uuid::Uuid = rows[0].get(0);
        let capture = LogCapture::default();
        let error = pool
            .query_rows(
                "INSERT INTO users (id, google_id, email) VALUES ($1, $2, $3)",
                &[
                    Bind::from(id),
                    Bind::from("private_google_value"),
                    Bind::from("private_email@example.com"),
                ],
            )
            .await
            .unwrap_err();
        let DbError::Pg(error) = error else {
            panic!("Postgres エラーが必要");
        };
        tracing::subscriber::with_default(capture.clone(), || {
            db_err(
                "execute",
                "INSERT INTO users (id, google_id, email) VALUES ($1, $2, $3)",
                error,
            );
        });
        let entries = capture.0.lock().unwrap();
        assert_eq!(entries.len(), 1);
        let entry = &entries[0];
        assert!(entry.starts_with("ERROR"));
        assert!(entry.contains("23505"));
        assert!(entry.contains("users_pkey"));
        assert!(entry.contains("_bt_check_unique"));
        for private in [
            id.to_string().as_str(),
            "private_google_value",
            "private_email@example.com",
            "INSERT INTO",
            "error=",
        ] {
            assert!(!entry.contains(private));
        }
    }
}
