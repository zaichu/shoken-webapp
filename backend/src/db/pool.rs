use super::error::{self, DbError, DbFuture, Executor};
use super::rtt::{DbRttConfig, DbRttContext, DbRttOrigin, DbTimer};
use super::tag;
#[cfg(not(target_arch = "wasm32"))]
use super::tls;
#[cfg(not(target_arch = "wasm32"))]
use super::url;
use std::sync::Arc;

/// コネクションプール（ホスト）/ 共有クライアント（wasm）のハンドル。
/// `Clone` は内部ハンドルの共有のみ
#[derive(Clone)]
pub struct Db {
    pub(crate) inner: Arc<DbInner>,
    pub(crate) rtt: DbRttConfig,
    pub(crate) rtt_context: DbRttContext,
}

impl Db {
    #[must_use]
    pub fn with_rtt_context(mut self, origin: DbRttOrigin, colo: Option<&str>) -> Self {
        self.rtt_context = DbRttContext::new(origin, colo);
        self
    }
}

impl std::fmt::Debug for Db {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Db").finish_non_exhaustive()
    }
}

pub(crate) enum DbInner {
    #[cfg(not(target_arch = "wasm32"))]
    Pool(deadpool_postgres::Pool),
    #[cfg(target_arch = "wasm32")]
    Worker(WorkerDb),
}

#[cfg(not(target_arch = "wasm32"))]
pub fn connect_pool_lazy(database_url: &str, max_connections: u32) -> Result<Db, String> {
    let database_url = database_url.trim();
    url::validate_database_url(database_url)?;
    let tls_mode = tls::tls_mode_from_url(database_url)?;
    let sanitized_url = url::sanitize_database_url(database_url)?;
    let config = sanitized_url
        .parse::<tokio_postgres::Config>()
        .map_err(|e| format!("DB 接続設定の解析に失敗しました: {e}"))?;
    let tls = tls::build_tls_connector(&tls_mode)?;
    let manager = deadpool_postgres::Manager::from_config(
        config,
        tls,
        deadpool_postgres::ManagerConfig {
            // sqlx の test_before_acquire に近い「使う前に生存確認」を選ぶ
            recycling_method: deadpool_postgres::RecyclingMethod::Verified,
        },
    );
    let pool = deadpool_postgres::Pool::builder(manager)
        .max_size(max_connections as usize)
        .runtime(deadpool_postgres::Runtime::Tokio1)
        .build()
        .map_err(|e| format!("DB pool の初期化に失敗しました: {e}"))?;
    Ok(Db {
        inner: Arc::new(DbInner::Pool(pool)),
        rtt: DbRttConfig::from_host_env(),
        rtt_context: DbRttContext::new(DbRttOrigin::Unknown, None),
    })
}

#[cfg(target_arch = "wasm32")]
pub(crate) struct WorkerDb {
    connection_string: String,
    host: String,
    port: u16,
    // クライアントは Db 単位（= リクエスト単位）で使い回す。Socket は生成した
    // リクエストの I/O コンテキストに紐付くため、isolate 永続のキャッシュは
    // できない。Client は wasm では Clone できないため Rc で共有する
    client:
        worker::send::SendWrapper<std::cell::RefCell<Option<std::rc::Rc<tokio_postgres::Client>>>>,
}

#[cfg(target_arch = "wasm32")]
impl Db {
    /// Hyperdrive バインディングから DB ハンドルを作る。接続自体は初回クエリ時に張る
    pub fn from_hyperdrive(hyperdrive: &worker::Hyperdrive, rtt: DbRttConfig) -> Self {
        Self {
            inner: Arc::new(DbInner::Worker(WorkerDb {
                connection_string: hyperdrive.connection_string(),
                host: hyperdrive.host(),
                port: hyperdrive.port(),
                client: worker::send::SendWrapper::new(std::cell::RefCell::new(None)),
            })),
            rtt,
            rtt_context: DbRttContext::new(DbRttOrigin::Unknown, None),
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod worker_db {
    use super::super::error::{self, DbError};
    use super::WorkerDb;
    use std::rc::Rc;
    use tokio_postgres::Client;

    pub(super) async fn connect(
        connection_string: &str,
        host: &str,
        port: u16,
    ) -> Result<Client, DbError> {
        let socket = worker::Socket::builder()
            .secure_transport(worker::SecureTransport::StartTls)
            .connect(host, port)
            .map_err(|e| DbError::Other(format!("socket connect 失敗: {e}")))?;
        let config = connection_string
            .parse::<tokio_postgres::Config>()
            .map_err(|e| DbError::Other(format!("Hyperdrive 接続文字列の解析失敗: {e}")))?;
        let (client, connection) = config
            .connect_raw(socket, worker::postgres_tls::PassthroughTls)
            .await
            .map_err(|e| error::db_err("connect", "", e))?;
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(e) = connection.await {
                error::db_err("connection", "", e);
            }
        });
        Ok(client)
    }

    impl WorkerDb {
        /// 同一リクエスト内で共有するクライアントを返す。
        /// トランザクション用途では `fresh_client` を使う
        pub(super) async fn client(&self) -> Result<Rc<Client>, DbError> {
            if let Some(client) = self.client.borrow().as_ref()
                && !client.is_closed()
            {
                return Ok(client.clone());
            }
            let client = Rc::new(connect(&self.connection_string, &self.host, self.port).await?);
            *self.client.borrow_mut() = Some(client.clone());
            Ok(client)
        }

        /// トランザクション用の独立接続（共有クライアント上で BEGIN すると
        /// 他クエリと混線するため、tx は接続を分ける）
        pub(crate) async fn fresh_client(&self) -> Result<Client, DbError> {
            connect(&self.connection_string, &self.host, self.port).await
        }
    }
}

impl Db {
    #[expect(
        clippy::unused_async,
        clippy::unused_async_trait_impl,
        reason = "await するまで閉じない契約にしており、テストでその挙動を固定している"
    )]
    pub async fn close(&self) {
        match &*self.inner {
            #[cfg(not(target_arch = "wasm32"))]
            DbInner::Pool(pool) => pool.close(),
            #[cfg(target_arch = "wasm32")]
            DbInner::Worker(_) => {}
        }
    }
}

impl Executor for Db {
    fn query_rows<'a>(
        &'a self,
        sql: &'a str,
        params: &'a [super::bind::Bind],
    ) -> DbFuture<'a, Result<Vec<tokio_postgres::Row>, DbError>> {
        error::db_future(async move {
            let sample_every = self.rtt.sample_every;
            let rtt_context = self.rtt_context;
            // 計時は接続取得の後に開始する。Worker の Db はリクエストごとに作られ、
            // 初回の問い合わせでは接続確立・認証の待ちが入るため、含めると
            // SQL 1往復の計測が汚れる
            match &*self.inner {
                #[cfg(not(target_arch = "wasm32"))]
                DbInner::Pool(pool) => {
                    let obj = pool
                        .get()
                        .await
                        .map_err(|e| DbError::Other(format!("pool からの接続取得に失敗: {e}")))?;
                    let timer = DbTimer::start();
                    let out = obj
                        .query_typed(sql, &error::typed_params(params))
                        .await
                        .map_err(|e| error::db_err("query", sql, e));
                    timer.finish(tag::query_tag(sql), sample_every, rtt_context);
                    out
                }
                #[cfg(target_arch = "wasm32")]
                DbInner::Worker(db) => {
                    let client = db.client().await?;
                    let timer = DbTimer::start();
                    let out = client
                        .query_typed(sql, &error::typed_params(params))
                        .await
                        .map_err(|e| error::db_err("query", sql, e));
                    timer.finish(tag::query_tag(sql), sample_every, rtt_context);
                    out
                }
            }
        })
    }

    fn execute<'a>(
        &'a self,
        sql: &'a str,
        params: &'a [super::bind::Bind],
    ) -> DbFuture<'a, Result<u64, DbError>> {
        error::db_future(async move {
            let sample_every = self.rtt.sample_every;
            let rtt_context = self.rtt_context;
            match &*self.inner {
                #[cfg(not(target_arch = "wasm32"))]
                DbInner::Pool(pool) => {
                    let obj = pool
                        .get()
                        .await
                        .map_err(|e| DbError::Other(format!("pool からの接続取得に失敗: {e}")))?;
                    let timer = DbTimer::start();
                    let out = obj
                        .execute_typed(sql, &error::typed_params(params))
                        .await
                        .map_err(|e| error::db_err("execute", sql, e));
                    timer.finish(tag::query_tag(sql), sample_every, rtt_context);
                    out
                }
                #[cfg(target_arch = "wasm32")]
                DbInner::Worker(db) => {
                    let client = db.client().await?;
                    let timer = DbTimer::start();
                    let out = client
                        .execute_typed(sql, &error::typed_params(params))
                        .await
                        .map_err(|e| error::db_err("execute", sql, e));
                    timer.finish(tag::query_tag(sql), sample_every, rtt_context);
                    out
                }
            }
        })
    }

    fn batch_execute<'a>(&'a self, sql: &'a str) -> DbFuture<'a, Result<(), DbError>> {
        error::db_future(async move {
            let sample_every = self.rtt.sample_every;
            let rtt_context = self.rtt_context;
            match &*self.inner {
                #[cfg(not(target_arch = "wasm32"))]
                DbInner::Pool(pool) => {
                    let obj = pool
                        .get()
                        .await
                        .map_err(|e| DbError::Other(format!("pool からの接続取得に失敗: {e}")))?;
                    let timer = DbTimer::start();
                    let out = obj
                        .batch_execute(sql)
                        .await
                        .map_err(|e| error::db_err("batch", sql, e));
                    timer.finish(tag::query_tag(sql), sample_every, rtt_context);
                    out
                }
                #[cfg(target_arch = "wasm32")]
                DbInner::Worker(db) => {
                    let client = db.client().await?;
                    let timer = DbTimer::start();
                    let out = client
                        .batch_execute(sql)
                        .await
                        .map_err(|e| error::db_err("batch", sql, e));
                    timer.finish(tag::query_tag(sql), sample_every, rtt_context);
                    out
                }
            }
        })
    }
}

impl Executor for &Db {
    fn query_rows<'a>(
        &'a self,
        sql: &'a str,
        params: &'a [super::bind::Bind],
    ) -> DbFuture<'a, Result<Vec<tokio_postgres::Row>, DbError>> {
        (*self).query_rows(sql, params)
    }

    fn execute<'a>(
        &'a self,
        sql: &'a str,
        params: &'a [super::bind::Bind],
    ) -> DbFuture<'a, Result<u64, DbError>> {
        (*self).execute(sql, params)
    }

    fn batch_execute<'a>(&'a self, sql: &'a str) -> DbFuture<'a, Result<(), DbError>> {
        (*self).batch_execute(sql)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn close_only_closes_pool_when_future_is_polled() {
        let db = connect_pool_lazy("postgres://user:pass@localhost/db", 1).unwrap();
        let DbInner::Pool(pool) = &*db.inner;

        let closing = db.close();
        assert!(!pool.is_closed());
        drop(closing);
        assert!(!pool.is_closed());

        db.close().await;
        assert!(pool.is_closed());
    }

    #[tokio::test]
    async fn test_connect_pool_lazy() {
        let database_url = "postgresql://user:password@localhost/test_db";
        assert!(connect_pool_lazy(database_url, 5).is_ok());
        assert!(connect_pool_lazy(database_url, 10).is_ok());
    }

    #[tokio::test]
    async fn test_connect_pool_lazy_invalid_url() {
        let err = connect_pool_lazy("", 5).unwrap_err();
        assert!(err.contains("空"), "空URLを拒否すること: {err}");
        let err = connect_pool_lazy("   ", 5).unwrap_err();
        assert!(err.contains("空"), "空白のみは空として拒否: {err}");

        let err = connect_pool_lazy("/relative", 5).unwrap_err();
        assert!(
            !err.contains("/relative"),
            "相対URLをエラーに含めない: {err}"
        );

        let err = connect_pool_lazy("http://example.com/db", 5).unwrap_err();
        assert!(
            !err.contains("example.com"),
            "エラーにホスト名を含めない: {err}"
        );
    }

    #[tokio::test]
    async fn test_connect_pool_lazy_sanitizes_channel_binding() {
        let url = "postgresql://user:password@localhost/test_db?channel_binding=require";
        assert!(
            connect_pool_lazy(url, 5).is_ok(),
            "channel_binding 付きでも pool 作成できる"
        );
    }

    #[test]
    fn test_connect_pool_lazy_verify_without_rootcert_fails() {
        // sslrootcert なしの verify-full はプール構築前に失敗する
        let err =
            connect_pool_lazy("postgresql://localhost/db?sslmode=verify-full", 1).unwrap_err();
        assert!(err.contains("sslrootcert"), "案内がない: {err}");
        assert!(!err.contains("localhost"), "ホストを漏らさない: {err}");
    }
}
