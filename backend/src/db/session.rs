use super::bind::Bind;
use super::error::{self, DbError};
use super::rtt::{DbRttConfig, DbRttContext, DbTimer};
use super::tag;

/// 取り出し済みの接続で SQL を1往復ずつ実行し、時間と失敗を記録する。
/// 接続の確立や待ちは計時に含めない
pub(super) struct Session<'a> {
    pub(super) client: &'a tokio_postgres::Client,
    pub(super) rtt: DbRttConfig,
    pub(super) rtt_context: DbRttContext,
}

impl Session<'_> {
    pub(super) async fn query_rows(
        &self,
        sql: &str,
        params: &[Bind],
    ) -> Result<Vec<tokio_postgres::Row>, DbError> {
        let params = error::typed_params(params);
        self.run("query", sql, self.client.query_typed(sql, &params))
            .await
    }

    pub(super) async fn execute(&self, sql: &str, params: &[Bind]) -> Result<u64, DbError> {
        let params = error::typed_params(params);
        self.run("execute", sql, self.client.execute_typed(sql, &params))
            .await
    }

    pub(super) async fn batch_execute(&self, sql: &str) -> Result<(), DbError> {
        self.run("batch", sql, self.client.batch_execute(sql)).await
    }

    async fn run<T>(
        &self,
        operation: &'static str,
        sql: &str,
        statement: impl Future<Output = Result<T, tokio_postgres::Error>>,
    ) -> Result<T, DbError> {
        let timer = DbTimer::start();
        let result = statement
            .await
            .map_err(|e| error::db_err(operation, sql, e));
        timer.finish(tag::query_tag(sql), self.rtt.sample_every, self.rtt_context);
        result
    }
}
