use super::bind::Bind;
use super::error::{self, DbError, DbFuture, Executor};
use super::pool::{Db, DbInner};
use super::query;
use super::rtt::{DbRttConfig, DbRttContext, DbTimer};
use super::tag;

impl Db {
    /// トランザクションを開始する。`BEGIN` は batch_execute で送り、
    /// commit/rollback は `Tx` が担う
    pub async fn begin(&self) -> Result<Tx, DbError> {
        match &*self.inner {
            #[cfg(not(target_arch = "wasm32"))]
            DbInner::Pool(pool) => {
                let obj = pool
                    .get()
                    .await
                    .map_err(|e| DbError::Other(format!("pool からの接続取得に失敗: {e}")))?;
                let guard = TxGuard::new(TxConn::Native(obj), TxConn::rollback_and_release);
                guard.batch_execute("BEGIN").await?;
                Ok(Tx {
                    conn: Some(TxGuard::dismiss(guard)),
                    rtt: self.rtt,
                    rtt_context: self.rtt_context,
                })
            }
            #[cfg(target_arch = "wasm32")]
            DbInner::Worker(db) => {
                let client = db.fresh_client().await?;
                let guard = TxGuard::new(TxConn::Wasm(client), TxConn::rollback_and_release);
                guard.batch_execute("BEGIN").await?;
                Ok(Tx {
                    conn: Some(TxGuard::dismiss(guard)),
                    rtt: self.rtt,
                    rtt_context: self.rtt_context,
                })
            }
        }
    }

    /// 認証済み利用者のトランザクションを開始し、制限ロールへの切り替えと
    /// 行分離の利用者 ID をトランザクション内(`app_enter` 呼び出し)で設定する。
    /// Hyperdrive 経由のプールは接続を使い回すため、セッション単位の `SET` は使わない。
    /// 認証済み経路の DB 書き込みはこの経路で開く
    pub async fn begin_with_user(&self, user_id: shared::value::UserId) -> Result<Tx, DbError> {
        let mut tx = self.begin().await?;
        tx.set_local_user(user_id).await?;
        Ok(tx)
    }

    /// 利用者 ID を設定せず、制限ロールへ切り替えるトランザクションを開始する。
    pub async fn begin_restricted(&self) -> Result<Tx, DbError> {
        let mut tx = self.begin().await?;
        tx.set_local_restricted().await?;
        Ok(tx)
    }

    pub async fn query_rows_with_user(
        &self,
        user_id: shared::value::UserId,
        sql: &str,
        params: &[Bind],
    ) -> Result<Vec<tokio_postgres::Row>, DbError> {
        let tx = self.begin_with_user(user_id).await?;
        let rows = (&tx).query_rows(sql, params).await?;
        drop(tx);
        Ok(rows)
    }
}

/// トランザクション。`BEGIN`/`COMMIT`/`ROLLBACK` は batch_execute で実装している
/// （deadpool/tokio-postgres の Transaction は借用ベースで所有できないため）。
/// commit せず drop された場合は非同期で ROLLBACK を送る
pub struct Tx {
    conn: Option<TxConn>,
    rtt: DbRttConfig,
    rtt_context: DbRttContext,
}

enum TxConn {
    #[cfg(not(target_arch = "wasm32"))]
    Native(deadpool_postgres::Object),
    #[cfg(target_arch = "wasm32")]
    Wasm(tokio_postgres::Client),
}

impl TxConn {
    async fn batch_execute(&self, sql: &str) -> Result<(), DbError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Native(obj) => obj
                .batch_execute(sql)
                .await
                .map_err(|e| error::db_err("batch", sql, e)),
            #[cfg(target_arch = "wasm32")]
            Self::Wasm(client) => client
                .batch_execute(sql)
                .await
                .map_err(|e| error::db_err("batch", sql, e)),
        }
    }

    /// 開いたかもしれないトランザクションを ROLLBACK で確実に閉じてから
    /// 接続を手放す（ホストはプール返却、wasm は drop）。spawn できない
    /// 場合は接続をプールから切り離して破棄し、サーバー側でロールバックさせる
    fn rollback_and_release(self) {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Native(obj) => {
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    handle.spawn(async move {
                        if let Err(e) = obj.batch_execute("ROLLBACK").await {
                            error::db_err("rollback", "ROLLBACK", e);
                        }
                        drop(obj);
                    });
                } else {
                    drop(deadpool_postgres::Object::take(obj));
                }
            }
            #[cfg(target_arch = "wasm32")]
            Self::Wasm(client) => {
                wasm_bindgen_futures::spawn_local(async move {
                    if let Err(e) = client.batch_execute("ROLLBACK").await {
                        error::db_err("rollback", "ROLLBACK", e);
                    }
                    drop(client);
                });
            }
        }
    }
}

/// BEGIN/COMMIT/ROLLBACK の await 中に呼び出し Future がキャンセルされると、
/// 開いたトランザクションを残した接続がそのままプールへ戻り、次の借用者の
/// クエリが他人のトランザクション内で実行される。完了確認まで接続を握って
/// おくガード。Drop 時は ROLLBACK を送ってから接続を手放す
type TxGuard = core::mem::DropGuard<TxConn, fn(TxConn)>;

impl Tx {
    /// 制限ロールへの切り替えと行分離の利用者 ID をこのトランザクション内に設定する。
    /// `app_enter` は `SET LOCAL` と同じくトランザクション終了で消えるため、
    /// プールの使い回しで他の利用者に残らない
    pub(crate) async fn set_local_user(
        &mut self,
        user_id: shared::value::UserId,
    ) -> Result<(), DbError> {
        query::query("SELECT app_enter($1)", vec![Bind::from(user_id)])
            .execute(&mut *self)
            .await?;
        Ok(())
    }

    pub(crate) async fn set_local_user_id(
        &mut self,
        user_id: shared::value::UserId,
    ) -> Result<(), DbError> {
        query::query(
            "SELECT set_config('app.current_user_id', $1, true)",
            vec![Bind::from(user_id.to_string())],
        )
        .execute(&mut *self)
        .await?;
        Ok(())
    }

    pub(crate) async fn set_local_restricted(&mut self) -> Result<(), DbError> {
        query::query("SELECT app_enter(NULL::uuid)", vec![])
            .execute(&mut *self)
            .await?;
        Ok(())
    }

    pub async fn commit(mut self) -> Result<(), DbError> {
        let conn = self.conn.take().ok_or(DbError::TransactionUnavailable)?;
        let guard = TxGuard::new(conn, TxConn::rollback_and_release);
        guard.batch_execute("COMMIT").await?;
        drop(TxGuard::dismiss(guard));
        Ok(())
    }

    /// 明示ロールバック。`Drop` の非同期 ROLLBACK と違い完了を待てる
    pub async fn rollback(mut self) -> Result<(), DbError> {
        let conn = self.conn.take().ok_or(DbError::TransactionUnavailable)?;
        let guard = TxGuard::new(conn, TxConn::rollback_and_release);
        guard.batch_execute("ROLLBACK").await?;
        drop(TxGuard::dismiss(guard));
        Ok(())
    }
}

impl Drop for Tx {
    fn drop(&mut self) {
        // 接続が残っている = commit/rollback 未完了で drop された = ロールバック要。
        // 接続をプールへ戻す前に ROLLBACK を送る（送れない環境では接続ごと破棄される）
        if let Some(conn) = self.conn.take() {
            conn.rollback_and_release();
        }
    }
}

macro_rules! impl_executor_for_tx {
    ($ty:ty) => {
        impl Executor for $ty {
            fn query_rows<'a>(
                &'a self,
                sql: &'a str,
                params: &'a [Bind],
            ) -> DbFuture<'a, Result<Vec<tokio_postgres::Row>, DbError>> {
                error::db_future(async move {
                    let timer = DbTimer::start();
                    let sample_every = self.rtt.sample_every;
                    let rtt_context = (**self).rtt_context;
                    let Some(conn) = self.conn.as_ref() else {
                        return Err(DbError::TransactionUnavailable);
                    };
                    let out = match conn {
                        #[cfg(not(target_arch = "wasm32"))]
                        TxConn::Native(obj) => obj
                            .query_typed(sql, &error::typed_params(params))
                            .await
                            .map_err(|e| error::db_err("query", sql, e)),
                        #[cfg(target_arch = "wasm32")]
                        TxConn::Wasm(client) => client
                            .query_typed(sql, &error::typed_params(params))
                            .await
                            .map_err(|e| error::db_err("query", sql, e)),
                    };
                    timer.finish(tag::query_tag(sql), sample_every, rtt_context);
                    out
                })
            }

            fn execute<'a>(
                &'a self,
                sql: &'a str,
                params: &'a [Bind],
            ) -> DbFuture<'a, Result<u64, DbError>> {
                error::db_future(async move {
                    let timer = DbTimer::start();
                    let sample_every = self.rtt.sample_every;
                    let rtt_context = (**self).rtt_context;
                    let Some(conn) = self.conn.as_ref() else {
                        return Err(DbError::TransactionUnavailable);
                    };
                    let out = match conn {
                        #[cfg(not(target_arch = "wasm32"))]
                        TxConn::Native(obj) => obj
                            .execute_typed(sql, &error::typed_params(params))
                            .await
                            .map_err(|e| error::db_err("execute", sql, e)),
                        #[cfg(target_arch = "wasm32")]
                        TxConn::Wasm(client) => client
                            .execute_typed(sql, &error::typed_params(params))
                            .await
                            .map_err(|e| error::db_err("execute", sql, e)),
                    };
                    timer.finish(tag::query_tag(sql), sample_every, rtt_context);
                    out
                })
            }

            fn batch_execute<'a>(&'a self, sql: &'a str) -> DbFuture<'a, Result<(), DbError>> {
                error::db_future(async move {
                    let timer = DbTimer::start();
                    let sample_every = self.rtt.sample_every;
                    let rtt_context = (**self).rtt_context;
                    let Some(conn) = self.conn.as_ref() else {
                        return Err(DbError::TransactionUnavailable);
                    };
                    let out = conn.batch_execute(sql).await;
                    timer.finish(tag::query_tag(sql), sample_every, rtt_context);
                    out
                })
            }
        }
    };
}

impl_executor_for_tx!(&Tx);
impl_executor_for_tx!(&mut Tx);
