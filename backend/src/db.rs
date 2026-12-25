//! PostgreSQL アクセス層。ホスト（migrate bin・DB 統合テスト）は deadpool-postgres、
//! wasm (Workers) は Hyperdrive 経由の tokio-postgres を内部に持ち、サービス層は同一の API を使う。

mod bind;
mod builder;
mod error;
#[cfg(not(target_arch = "wasm32"))]
mod migrate;
pub mod numeric;
mod pool;
mod query;
mod rtt;
mod session;
mod tag;
#[cfg(not(target_arch = "wasm32"))]
mod tls;
mod transaction;
#[cfg(not(target_arch = "wasm32"))]
mod url;

pub use bind::Bind;
pub use builder::QueryBuilder;
pub use error::{DbError, DbErrorKind, Executor};
#[cfg(not(target_arch = "wasm32"))]
pub use migrate::run_migrations;
pub use numeric::Numeric;
pub use pool::Db;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use pool::DbInner;
#[cfg(not(target_arch = "wasm32"))]
pub use pool::connect_pool_lazy;
pub use query::{FromRow, Query, QueryAs, QueryScalar, query, query_as, query_scalar};
pub use rtt::{DbRttConfig, DbRttOrigin};
pub use tokio_postgres::Row;
pub use tokio_postgres::error::SqlState;
pub use transaction::Tx;
