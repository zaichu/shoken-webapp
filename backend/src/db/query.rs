use super::bind::Bind;
use super::error::{DbError, Executor};
use super::pool::Db;
use postgres_types::FromSql;
use tokio_postgres::Row;

/// `Row` → モデル変換。`sqlx::FromRow` 相当を手書き impl で提供する
pub trait FromRow: Sized {
    fn from_row(row: &Row) -> Result<Self, DbError>;
}

/// 組み立て済みクエリ。`db::query()` または `QueryBuilder::build*()` で作る
pub struct Query {
    pub(crate) sql: String,
    pub(crate) params: Vec<Bind>,
}

pub fn query(sql: impl Into<String>, params: Vec<Bind>) -> Query {
    Query {
        sql: sql.into(),
        params,
    }
}

/// `sqlx::query_as` 相当。戻り行は `T::from_row` で変換する
pub fn query_as<T: FromRow>(sql: impl Into<String>, params: Vec<Bind>) -> QueryAs<T> {
    QueryAs::new(query(sql, params))
}

/// `sqlx::query_scalar` 相当（先頭行の先頭カラムを読む）
pub fn query_scalar<S: for<'a> FromSql<'a>>(
    sql: impl Into<String>,
    params: Vec<Bind>,
) -> QueryScalar<S> {
    QueryScalar::new(query(sql, params))
}

/// 単一カラム行をタプルとして読む（テスト・補助クエリ用）
impl<T0> FromRow for (T0,)
where
    T0: for<'a> FromSql<'a>,
{
    fn from_row(row: &Row) -> Result<Self, DbError> {
        Ok((row.try_get::<_, T0>(0).map_err(DbError::Pg)?,))
    }
}

/// 2カラム行をタプルとして読む
impl<T0, T1> FromRow for (T0, T1)
where
    T0: for<'a> FromSql<'a>,
    T1: for<'a> FromSql<'a>,
{
    fn from_row(row: &Row) -> Result<Self, DbError> {
        Ok((
            row.try_get::<_, T0>(0).map_err(DbError::Pg)?,
            row.try_get::<_, T1>(1).map_err(DbError::Pg)?,
        ))
    }
}

/// `query_as!` 相当。`Query` に行変換型を乗せたもの
pub struct QueryAs<T> {
    inner: Query,
    _marker: std::marker::PhantomData<fn() -> T>,
}

/// `query_scalar!` 相当（先頭行の先頭カラムを読む）
pub struct QueryScalar<S> {
    inner: Query,
    _marker: std::marker::PhantomData<fn() -> S>,
}

impl Query {
    pub async fn execute<E: Executor>(&self, executor: E) -> Result<u64, DbError> {
        executor.execute(&self.sql, &self.params).await
    }

    pub async fn fetch_all<T: FromRow, E: Executor>(&self, executor: E) -> Result<Vec<T>, DbError> {
        let rows = executor.query_rows(&self.sql, &self.params).await?;
        rows.iter().map(T::from_row).collect()
    }

    pub async fn fetch_all_with_user<T: FromRow>(
        &self,
        db: &Db,
        user_id: shared::value::UserId,
    ) -> Result<Vec<T>, DbError> {
        let rows = db
            .query_rows_with_user(user_id, &self.sql, &self.params)
            .await?;
        rows.iter().map(T::from_row).collect()
    }

    pub async fn fetch_optional<T: FromRow, E: Executor>(
        &self,
        executor: E,
    ) -> Result<Option<T>, DbError> {
        let rows = executor.query_rows(&self.sql, &self.params).await?;
        rows.first().map(T::from_row).transpose()
    }

    pub async fn fetch_optional_with_user<T: FromRow>(
        &self,
        db: &Db,
        user_id: shared::value::UserId,
    ) -> Result<Option<T>, DbError> {
        let rows = db
            .query_rows_with_user(user_id, &self.sql, &self.params)
            .await?;
        rows.first().map(T::from_row).transpose()
    }

    pub async fn fetch_one<T: FromRow, E: Executor>(&self, executor: E) -> Result<T, DbError> {
        self.fetch_optional(executor)
            .await?
            .ok_or(DbError::RowNotFound)
    }

    pub async fn fetch_one_with_user<T: FromRow>(
        &self,
        db: &Db,
        user_id: shared::value::UserId,
    ) -> Result<T, DbError> {
        self.fetch_optional_with_user(db, user_id)
            .await?
            .ok_or(DbError::RowNotFound)
    }

    /// 先頭行の先頭カラム。行が無ければ RowNotFound
    pub async fn fetch_scalar<S, E>(&self, executor: E) -> Result<S, DbError>
    where
        S: for<'a> FromSql<'a>,
        E: Executor,
    {
        self.fetch_scalar_optional(executor)
            .await?
            .ok_or(DbError::RowNotFound)
    }

    pub async fn fetch_scalar_optional<S, E>(&self, executor: E) -> Result<Option<S>, DbError>
    where
        S: for<'a> FromSql<'a>,
        E: Executor,
    {
        let rows = executor.query_rows(&self.sql, &self.params).await?;
        rows.first()
            .map(|row| row.try_get::<_, S>(0).map_err(DbError::from))
            .transpose()
    }

    pub async fn fetch_nullable_scalar_optional<S, E>(
        &self,
        executor: E,
    ) -> Result<Option<S>, DbError>
    where
        S: for<'a> FromSql<'a>,
        E: Executor,
    {
        let value = self.fetch_scalar_optional::<Option<S>, E>(executor).await?;
        Ok(value.flatten())
    }
}

impl<T: FromRow> QueryAs<T> {
    pub(crate) fn new(inner: Query) -> Self {
        Self {
            inner,
            _marker: std::marker::PhantomData,
        }
    }

    pub async fn fetch_all<E: Executor>(&self, executor: E) -> Result<Vec<T>, DbError> {
        self.inner.fetch_all::<T, E>(executor).await
    }

    pub async fn fetch_one<E: Executor>(&self, executor: E) -> Result<T, DbError> {
        self.inner.fetch_one::<T, E>(executor).await
    }

    pub async fn fetch_one_with_user(
        &self,
        db: &Db,
        user_id: shared::value::UserId,
    ) -> Result<T, DbError> {
        self.inner.fetch_one_with_user(db, user_id).await
    }

    pub async fn fetch_optional<E: Executor>(&self, executor: E) -> Result<Option<T>, DbError> {
        self.inner.fetch_optional::<T, E>(executor).await
    }

    pub async fn fetch_all_with_user(
        &self,
        db: &Db,
        user_id: shared::value::UserId,
    ) -> Result<Vec<T>, DbError> {
        self.inner.fetch_all_with_user(db, user_id).await
    }

    pub async fn fetch_optional_with_user(
        &self,
        db: &Db,
        user_id: shared::value::UserId,
    ) -> Result<Option<T>, DbError> {
        self.inner.fetch_optional_with_user(db, user_id).await
    }
}

impl<S> QueryScalar<S>
where
    S: for<'a> FromSql<'a>,
{
    pub(crate) fn new(inner: Query) -> Self {
        Self {
            inner,
            _marker: std::marker::PhantomData,
        }
    }

    pub async fn fetch_one<E: Executor>(&self, executor: E) -> Result<S, DbError> {
        self.inner.fetch_scalar::<S, E>(executor).await
    }

    pub async fn fetch_one_with_user(
        &self,
        db: &Db,
        user_id: shared::value::UserId,
    ) -> Result<S, DbError> {
        let rows = db
            .query_rows_with_user(user_id, &self.inner.sql, &self.inner.params)
            .await?;
        rows.first()
            .ok_or(DbError::RowNotFound)?
            .try_get(0)
            .map_err(DbError::from)
    }

    pub async fn fetch_optional<E: Executor>(&self, executor: E) -> Result<Option<S>, DbError> {
        self.inner.fetch_scalar_optional::<S, E>(executor).await
    }

    pub async fn fetch_nullable_optional<E: Executor>(
        &self,
        executor: E,
    ) -> Result<Option<S>, DbError> {
        self.inner
            .fetch_nullable_scalar_optional::<S, E>(executor)
            .await
    }

    pub async fn fetch_optional_with_user(
        &self,
        db: &Db,
        user_id: shared::value::UserId,
    ) -> Result<Option<S>, DbError> {
        let rows = db
            .query_rows_with_user(user_id, &self.inner.sql, &self.inner.params)
            .await?;
        rows.first()
            .map(|row| row.try_get(0).map_err(DbError::from))
            .transpose()
    }
}
