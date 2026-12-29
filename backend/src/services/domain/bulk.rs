use super::{Domain, WriteMode};
use crate::db::{Bind, Db, Executor, Query, QueryBuilder, Tx};
use crate::errors::ApiError;
use crate::models::common::BulkCreateResponse;
use crate::services::csv::pipeline::CsvImport;
use postgres_types::Kind;
use rust_decimal::Decimal;
use shared::value::UserId;
use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
use tracing::info;

/// 1ユーザーあたりの保存行数上限（USER_ROW_LIMIT 由来）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowLimit(i64);

impl RowLimit {
    pub const fn new(value: i64) -> Self {
        Self(value)
    }

    pub const fn get(self) -> i64 {
        self.0
    }
}

impl fmt::Display for RowLimit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// bulk_create の開始ログ・完了ログ・処理時間計測をまとめた補助構造体
/// wasm では Instant が未対応のため epoch ミリ秒で保持する
pub struct BulkTimer {
    domain: &'static str,
    #[cfg(not(target_arch = "wasm32"))]
    start: Instant,
    #[cfg(target_arch = "wasm32")]
    start_ms: u64,
    total: usize,
}

impl BulkTimer {
    pub fn new(domain: &'static str, total: usize) -> Self {
        info!("[{}.bulk_create] リクエスト受信: {}件", domain, total);
        Self {
            domain,
            #[cfg(not(target_arch = "wasm32"))]
            start: Instant::now(),
            #[cfg(target_arch = "wasm32")]
            start_ms: worker::Date::now().as_millis(),
            total,
        }
    }

    /// 空配列の場合は Err(即時レスポンス) を返し、非空なら Ok(タイマー) を返す。
    pub fn new_with_guard<T>(
        domain: &'static str,
        items: &[T],
    ) -> Result<Self, BulkCreateResponse> {
        let timer = Self::new(domain, items.len());
        if items.is_empty() {
            Err(timer.finish(0))
        } else {
            Ok(timer)
        }
    }

    pub fn finish(self, inserted: usize) -> BulkCreateResponse {
        let skipped = self.total - inserted;
        #[cfg(not(target_arch = "wasm32"))]
        let elapsed_ms = self.start.elapsed().as_secs_f64() * 1000.0;
        #[cfg(target_arch = "wasm32")]
        #[expect(
            clippy::cast_precision_loss,
            reason = "Elapsed time is used for logging only"
        )]
        let elapsed_ms = worker::Date::now()
            .as_millis()
            .saturating_sub(self.start_ms) as f64;
        info!(
            "[{}.bulk_create] 完了: inserted={}, skipped={}, 処理時間={:.2}ms",
            self.domain, inserted, skipped, elapsed_ms
        );
        BulkCreateResponse { inserted, skipped }
    }

    /// rows_affected を usize に変換して finish する。
    /// u64 → usize の変換が失敗した場合は ApiError を返す。
    pub fn finish_from_affected(self, rows_affected: u64) -> Result<BulkCreateResponse, ApiError> {
        let inserted = usize::try_from(rows_affected).map_err(|_| {
            ApiError::Internal("bulk insert の rows_affected が usize に収まりません")
        })?;
        Ok(self.finish(inserted))
    }
}

/// `UNNEST` で一括登録する1列。値は行の順に並ぶ
pub struct BulkColumn {
    name: &'static str,
    values: Bind,
}

impl BulkColumn {
    pub fn user_id(user_id: UserId, rows: usize) -> Self {
        Self {
            name: "user_id",
            values: Bind::from(vec![user_id; rows]),
        }
    }

    pub fn date<T>(name: &'static str, rows: &[T], value: impl Fn(&T) -> time::Date) -> Self {
        Self {
            name,
            values: Bind::from(rows.iter().map(value).collect::<Vec<_>>()),
        }
    }

    pub fn optional_date<T>(
        name: &'static str,
        rows: &[T],
        value: impl Fn(&T) -> Option<time::Date>,
    ) -> Self {
        Self {
            name,
            values: Bind::from(rows.iter().map(value).collect::<Vec<_>>()),
        }
    }

    pub fn text<T>(name: &'static str, rows: &[T], value: impl Fn(&T) -> &str) -> Self {
        let values: Vec<String> = rows.iter().map(|row| value(row).to_owned()).collect();
        Self {
            name,
            values: Bind::from(values),
        }
    }

    pub fn optional_text<T>(
        name: &'static str,
        rows: &[T],
        value: impl Fn(&T) -> Option<&str>,
    ) -> Self {
        let values: Vec<Option<String>> = rows
            .iter()
            .map(|row| value(row).map(str::to_owned))
            .collect();
        Self {
            name,
            values: Bind::from(values),
        }
    }

    pub fn numeric<T>(name: &'static str, rows: &[T], value: impl Fn(&T) -> Decimal) -> Self {
        Self {
            name,
            values: Bind::decimal_vec(rows.iter().map(value).collect()),
        }
    }

    pub fn optional_numeric<T>(
        name: &'static str,
        rows: &[T],
        value: impl Fn(&T) -> Option<Decimal>,
    ) -> Self {
        Self {
            name,
            values: Bind::optional_decimal_vec(rows.iter().map(value).collect()),
        }
    }

    fn placeholder(&self, position: usize) -> String {
        let ty = self.values.declared_type();
        let element = match ty.kind() {
            Kind::Array(element) => element,
            _ => &ty,
        };
        format!("${position}::{element}[]")
    }
}

pub fn columns_sql(columns: &[BulkColumn]) -> String {
    columns
        .iter()
        .map(|column| column.name)
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn unnest_params_sql(columns: &[BulkColumn]) -> String {
    columns
        .iter()
        .enumerate()
        .map(|(index, column)| column.placeholder(index + 1))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn binds(columns: Vec<BulkColumn>) -> Vec<Bind> {
    columns.into_iter().map(|column| column.values).collect()
}

#[cfg(test)]
pub fn assert_column_names(columns: &[BulkColumn], expected: &[&str]) {
    let names: Vec<&str> = columns.iter().map(|column| column.name).collect();
    assert_eq!(names, expected);
}

/// content_hash の算出式。保存するハッシュは旧式 (`md5(a || '|' || b ...)`) のままにし、
/// 新旧 Worker の互換性を保つ (migration 不要・デプロイ順不問・ロールバック容易)。
/// 同一内容の判定はハッシュ一致だけでなく内容列の突き合わせで行うため、
/// `|` を含む異なる明細 (`1234|A`+`B` と `1234`+`A|B`) の衝突も数え分けられる。
/// migration の backfill と同一実装にすること。
fn content_hash_expr(parts: &[&str]) -> String {
    format!("md5({})", parts.join(" || '|' || "))
}

/// 追記型ドメインの冪等 INSERT。単一方式: ハッシュは旧式のまま索引と保存に使い、
/// 同一内容の有無は内容列 (`columns` から `user_id` を除いた列) の
/// `IS NOT DISTINCT FROM` 突き合わせで数える (NULL と空文字は別内容とする。
/// CSV 経路は空文字を None に正規化するため実害はない)。
/// 採番は旧ハッシュ全体の既存最大値から振る: 衝突で同ハッシュに別内容が混ざっても
/// 一意キー (user_id, content_hash, occurrence_index) を保てる。未保存分だけを詰めて
/// 振り直すため、保存済みの分で飛ばした番号の穴は作らない (穴があると旧Workerの
/// 件数数えとずれて再取込で欠落するため)。
/// 新旧 Worker が同じ値を書くため、新→旧・旧→新どちらの順の再取込でも増えない。
fn dedup_insert_sql(
    table: &str,
    columns: &str,
    hash_expr: &str,
    unnest_params: &str,
    user_param: &str,
) -> String {
    let cols: Vec<String> = columns.split(',').map(|c| c.trim().to_string()).collect();
    let content_cols: Vec<&str> = cols
        .iter()
        .filter(|c| c.as_str() != "user_id")
        .map(String::as_str)
        .collect();
    let keys_list = content_cols.join(", ");
    let keys_prefixed = content_cols
        .iter()
        .map(|c| format!("k.{c}"))
        .collect::<Vec<_>>()
        .join(", ");
    let content_match = |left: &str, right: &str| {
        content_cols
            .iter()
            .map(|c| format!("{left}.{c} IS NOT DISTINCT FROM {right}.{c}"))
            .collect::<Vec<_>>()
            .join(" AND ")
    };
    let batch_to_keys = content_match("b", "s");
    let keys_to_table = content_match("t", "k");
    let select_new_list = cols
        .iter()
        .map(|c| format!("n.{c}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "WITH batch_data AS (SELECT {columns}, ordinality, {hash_expr} AS content_hash \
        FROM UNNEST({unnest_params}) WITH ORDINALITY AS t({columns}, ordinality)), \
        batch_indexed AS (SELECT *, \
        ROW_NUMBER() OVER (PARTITION BY content_hash, {keys_list} ORDER BY ordinality)::int4 \
        AS batch_occurrence_index FROM batch_data), \
        batch_keys AS (SELECT DISTINCT content_hash, {keys_list} FROM batch_indexed), \
        same_counts AS (SELECT k.content_hash, {keys_prefixed}, COUNT(t.content_hash)::int4 \
        AS existing_count FROM batch_keys k LEFT JOIN {table} t ON t.user_id = {user_param} \
        AND t.content_hash = k.content_hash AND {keys_to_table} \
        GROUP BY k.content_hash, {keys_prefixed}) \
        , group_tops AS (SELECT content_hash, MAX(occurrence_index)::int4 AS max_occurrence_index \
        FROM {table} WHERE user_id = {user_param} \
        AND content_hash IN (SELECT content_hash FROM batch_keys) GROUP BY content_hash), \
        new_rows AS (SELECT b.*, \
        ROW_NUMBER() OVER (PARTITION BY b.content_hash ORDER BY b.ordinality)::int4 \
        AS new_group_index FROM batch_indexed b JOIN same_counts s ON s.content_hash = b.content_hash \
        AND {batch_to_keys} WHERE b.batch_occurrence_index > s.existing_count) \
        INSERT INTO {table} ({columns}, content_hash, occurrence_index) \
        SELECT {select_new_list}, n.content_hash, \
        COALESCE(g.max_occurrence_index, 0) + n.new_group_index \
        FROM new_rows n \
        LEFT JOIN group_tops g ON g.content_hash = n.content_hash \
        ON CONFLICT (user_id, content_hash, occurrence_index) DO NOTHING"
    )
}

/// 上限判定の純粋ロジック(DB 非依存)。existing は追記型のみ使用する
fn exceeds_user_row_limit(
    mode: WriteMode,
    existing: Option<i64>,
    additional: usize,
    limit: RowLimit,
) -> bool {
    // usize→i64 は飽和扱い（usize::MAX 級は上限超過とみなしてよい）
    let additional = i64::try_from(additional).unwrap_or(i64::MAX);
    match mode {
        WriteMode::Replace => additional > limit.get(),
        WriteMode::Append => existing.unwrap_or(0) + additional > limit.get(),
    }
}

/// 追記型は現在の行数と未挿入分の合算、置換型は置換後の行数で上限を判定する。
/// `executor` には `&Db` または `&mut Tx`(同一 tx 内で直列化する場合)を渡す。
/// 上限値は引数で渡す(プロセス全体の環境変数に依存させない)
pub async fn ensure_user_row_limit_with<D, E>(
    executor: E,
    user_id: UserId,
    additional: usize,
    limit: RowLimit,
) -> Result<(), ApiError>
where
    D: Domain,
    E: Executor,
{
    let existing = match D::WRITE_MODE {
        WriteMode::Replace => None,
        WriteMode::Append => {
            let mut qb = QueryBuilder::new("SELECT COUNT(*) FROM ");
            qb.push(D::TABLE)
                .push(" WHERE user_id = ")
                .push_bind(user_id);
            qb.build_query_scalar::<Option<i64>>()
                .fetch_one(executor)
                .await?
        }
    };
    if exceeds_user_row_limit(D::WRITE_MODE, existing, additional, limit) {
        return Err(ApiError::Validation(format!(
            "1アカウントあたりの保存件数の上限({limit}件)を超えています。既存データを整理してから取り込んでください"
        )));
    }
    Ok(())
}

/// 同じ利用者の並行した一括登録を直列化する
/// (行数上限の同時突破と、置換型での A∪B の混入を防ぐ)。
/// Hyperdrive は advisory lock をサポートしないため、users 行の
/// `FOR UPDATE` ロックで代替する（同一 tx 内で直列化される点は同じ）
pub async fn lock_user_domain<D: Domain>(tx: &mut Tx, user_id: UserId) -> Result<(), ApiError> {
    crate::db::query(
        "SELECT id FROM users WHERE id = $1 FOR UPDATE",
        vec![Bind::from(user_id)],
    )
    .fetch_scalar_optional::<uuid::Uuid, _>(&mut *tx)
    .await?;
    Ok(())
}

pub async fn create<D: Domain + CsvImport>(
    pool: &Db,
    user_id: UserId,
    items: &[D::Row],
    limit: RowLimit,
) -> Result<BulkCreateResponse, ApiError> {
    if D::WRITE_MODE == WriteMode::Append && items.is_empty() {
        return Ok(BulkCreateResponse {
            inserted: 0,
            skipped: 0,
        });
    }
    let mut tx = pool.begin_with_user(user_id).await?;
    let result = D::write_rows(&mut tx, user_id, items, limit).await?;
    tx.commit().await?;
    Ok(result)
}

/// 追記型ドメインの一括登録（空なら DB に触れず即時応答）。
/// 同じ内容の行も入力にある数だけ保存し、保存済みの分だけを飛ばす。
/// 増分だけの CSV に保存済みと同じ内容の行があると、それも保存済みとして飛ばす
/// （区別するには取引 ID などの外部キーが要る）
pub async fn append<D: Domain, T: Sync>(
    tx: &mut Tx,
    user_id: UserId,
    items: &[T],
    limit: RowLimit,
    columns: Vec<BulkColumn>,
    hash_parts: &[&str],
) -> Result<BulkCreateResponse, ApiError> {
    let timer = match BulkTimer::new_with_guard(D::NAME, items) {
        Ok(timer) => timer,
        Err(empty) => return Ok(empty),
    };
    let sql = dedup_insert_sql(
        D::TABLE,
        &columns_sql(&columns),
        &content_hash_expr(hash_parts),
        &unnest_params_sql(&columns),
        &format!("${}::uuid", columns.len() + 1),
    );
    let mut params = binds(columns);
    params.push(Bind::from(user_id));
    lock_user_domain::<D>(tx, user_id).await?;
    let affected = crate::db::query(sql, params).execute(&mut *tx).await?;
    ensure_user_row_limit_with::<D, _>(tx, user_id, 0, limit).await?;
    timer.finish_from_affected(affected)
}

/// 置換型ドメインの一括登録共通骨格。既存行を全削除してから INSERT する
/// （空なら削除のみ）。ドメイン側は INSERT クエリ（バインド済み）だけを渡す
pub async fn bulk_replace<D: Domain>(
    tx: &mut Tx,
    user_id: UserId,
    total: usize,
    limit: RowLimit,
    insert: Query,
) -> Result<BulkCreateResponse, ApiError> {
    let timer = BulkTimer::new(D::NAME, total);
    lock_user_domain::<D>(tx, user_id).await?;
    ensure_user_row_limit_with::<D, _>(&mut *tx, user_id, total, limit).await?;
    super::delete_rows_query::<D>(user_id)
        .execute(&mut *tx)
        .await?;
    if total > 0 {
        insert.execute(tx).await?;
    }
    Ok(timer.finish(total))
}

/// ユーザーに紐づく全レコードを削除する共通実装
pub async fn delete_all<D: Domain>(pool: &Db, user_id: UserId) -> Result<u64, ApiError> {
    info!("[{}.delete_all] リクエスト受信", D::NAME);
    let mut tx = pool.begin_with_user(user_id).await?;
    lock_user_domain::<D>(&mut tx, user_id).await?;
    let deleted = super::delete_rows_query::<D>(user_id)
        .execute(&mut tx)
        .await?;
    crate::services::operation_log::record(&mut tx, user_id, "csv_delete", D::TABLE, deleted)
        .await?;
    tx.commit().await?;
    info!("[{}.delete_all] 完了: {}件削除", D::NAME, deleted);
    Ok(deleted)
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use crate::db::Bind;
    use crate::services::{asset_balance, operation_log};
    use rust_decimal_macros::dec;
    use shared::value::UserId;
    use std::time::Duration;
    use testcontainers::{ImageExt, runners::AsyncRunner};
    use testcontainers_modules::postgres::Postgres;
    use tokio::time::timeout;
    use uuid::Uuid;

    #[tokio::test]
    #[ignore = "requires Docker to run Postgres container"]
    async fn concurrent_delete_and_replace_complete_without_deadlock() {
        let node = Postgres::default()
            .with_tag(crate::test_constants::POSTGRES_TAG)
            .start()
            .await
            .expect("Postgres 起動");
        let port = node.get_host_port_ipv4(5432).await.expect("Postgres port");
        let pool = crate::db::connect_pool_lazy(
            &format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres"),
            4,
        )
        .expect("pool 作成");
        timeout(Duration::from_secs(30), crate::db::run_migrations(&pool))
            .await
            .expect("migration timeout")
            .expect("migration");
        let user_id = UserId::from(Uuid::new_v4());
        crate::db::query(
            "INSERT INTO users (id, google_id, email) VALUES ($1, $2, $3)",
            vec![
                Bind::from(user_id),
                Bind::from(format!("deadlock_{user_id}")),
                Bind::from(format!("deadlock_{user_id}@example.com")),
            ],
        )
        .execute(&pool)
        .await
        .expect("利用者作成");
        let item = || crate::models::asset_balance::CreateAssetBalanceRequest {
            security_code: "1111".parse().expect("security code"),
            security_name: "銘柄_1111".to_string(),
            account: "特定".parse().expect("account"),
            shares: dec!(10),
            average_purchase_price: dec!(100),
            total_purchase_amount: dec!(1000),
            current_price: dec!(110),
            daily_change: dec!(1),
            market_value: dec!(1100),
            profit_loss_rate: dec!(10),
            balance_as_of: None,
        };
        asset_balance::bulk_create(&pool, user_id, &[item()], RowLimit::new(i64::MAX))
            .await
            .expect("初期データ作成");
        let delete_pool = pool.clone();
        let replace_pool = pool.clone();
        let delete = tokio::spawn(async move {
            delete_all::<asset_balance::AssetBalanceDomain>(&delete_pool, user_id).await
        });
        let replace = tokio::spawn(async move {
            asset_balance::bulk_create(&replace_pool, user_id, &[item()], RowLimit::new(i64::MAX))
                .await
        });
        let (deleted, replaced) = timeout(Duration::from_secs(10), async {
            (
                delete.await.expect("delete task"),
                replace.await.expect("replace task"),
            )
        })
        .await
        .expect("同時削除・取り込みが終了する");
        deleted.expect("CSV 削除成功");
        replaced.expect("CSV 取り込み成功");
        let logs = operation_log::list(&pool, user_id, 10, 0)
            .await
            .expect("操作記録取得");
        assert!(logs.iter().any(|entry| entry.operation == "csv_delete"));
    }
}

#[cfg(test)]
mod tests {
    use super::{BulkColumn, BulkTimer, RowLimit, exceeds_user_row_limit};
    use crate::db::Bind;
    use crate::services::domain::WriteMode;
    use rust_decimal::Decimal;
    use shared::value::UserId;
    use uuid::Uuid;

    #[test]
    fn test_exceeds_user_row_limit() {
        // 追記型: existing + additional が limit を超えると true
        {
            let domain = WriteMode::Append;
            assert!(!exceeds_user_row_limit(
                domain,
                Some(0),
                0,
                RowLimit::new(100)
            ));
            assert!(!exceeds_user_row_limit(
                domain,
                Some(0),
                100,
                RowLimit::new(100)
            ));
            assert!(!exceeds_user_row_limit(
                domain,
                Some(99),
                1,
                RowLimit::new(100)
            ));
            assert!(exceeds_user_row_limit(
                domain,
                Some(100),
                1,
                RowLimit::new(100)
            ));
            assert!(exceeds_user_row_limit(
                domain,
                Some(0),
                101,
                RowLimit::new(100)
            ));
            assert!(exceeds_user_row_limit(
                domain,
                Some(99_999),
                2,
                RowLimit::new(100_000)
            ));
        }
        // 置換型(asset_balances): 既存行数を見ず追加分のみで判定
        assert!(!exceeds_user_row_limit(
            WriteMode::Replace,
            None,
            100,
            RowLimit::new(100)
        ));
        assert!(exceeds_user_row_limit(
            WriteMode::Replace,
            None,
            101,
            RowLimit::new(100)
        ));
        assert!(!exceeds_user_row_limit(
            WriteMode::Replace,
            Some(1_000_000),
            1,
            RowLimit::new(100)
        ));
    }

    #[test]
    fn test_domain_names() {
        use crate::services::asset_balance::AssetBalanceDomain;
        use crate::services::dividend::DividendDomain;
        use crate::services::domain::Domain;
        use crate::services::domestic_stock::DomesticStockDomain;
        use crate::services::mutualfund::MutualfundDomain;
        assert_eq!(
            [
                AssetBalanceDomain::NAME,
                DividendDomain::NAME,
                DomesticStockDomain::NAME,
                MutualfundDomain::NAME,
            ],
            ["asset_balance", "dividend", "domestic_stock", "mutualfund"]
        );
    }

    #[test]
    fn test_bulk_timer_finish() {
        for (inserted, expected) in [(0, (0, 5)), (5, (5, 0)), (3, (3, 2))] {
            let response = BulkTimer::new("test", 5).finish(inserted);
            assert_eq!((response.inserted, response.skipped), expected);
        }
    }

    #[test]
    fn test_content_hash_expr_uses_pipe() {
        assert_eq!(
            super::content_hash_expr(&["a::text", "b", "COALESCE(c, '')"]),
            "md5(a::text || '|' || b || '|' || COALESCE(c, ''))"
        );
    }

    #[test]
    fn user_id_column_repeats_the_id_for_every_row() {
        let id = UserId::from(Uuid::new_v4());
        for rows in [0, 3] {
            let column = BulkColumn::user_id(id, rows);
            assert_eq!(
                format!("{:?}", column.values),
                format!("{:?}", Bind::from(vec![id; rows]))
            );
        }
    }

    #[test]
    fn column_sql_follows_the_order_and_types_of_the_values() {
        let rows = [Decimal::ONE, Decimal::TWO];
        let columns = vec![
            BulkColumn::user_id(UserId::from(Uuid::new_v4()), rows.len()),
            BulkColumn::date("trade_date", &rows, |_| time::Date::MAX),
            BulkColumn::text("account", &rows, |_| "特定"),
            BulkColumn::optional_text("dividends", &rows, |_| None),
            BulkColumn::numeric("shares", &rows, |row| *row),
            BulkColumn::optional_numeric("total_return", &rows, |_| None),
        ];
        assert_eq!(
            super::columns_sql(&columns),
            "user_id, trade_date, account, dividends, shares, total_return"
        );
        assert_eq!(
            super::unnest_params_sql(&columns),
            "$1::uuid[], $2::date[], $3::text[], $4::text[], $5::numeric[], $6::numeric[]"
        );
        assert_eq!(super::binds(columns).len(), 6);
    }

    #[test]
    fn test_dedup_insert_sql_keeps_dedup_clauses() {
        let sql = super::dedup_insert_sql(
            "dividends",
            "user_id, settlement_date, product",
            "md5(settlement_date::text || '|' || product)",
            "$1::uuid[], $2::date[], $3::text[]",
            "$4::uuid",
        );
        for fragment in [
            "PARTITION BY content_hash, settlement_date, product",
            "PARTITION BY b.content_hash ORDER BY b.ordinality",
            "batch_keys",
            "same_counts",
            "group_tops",
            "new_rows",
            "new_group_index",
            "max_occurrence_index",
            "IS NOT DISTINCT FROM",
            "WHERE b.batch_occurrence_index > s.existing_count",
            "ON CONFLICT (user_id, content_hash, occurrence_index) DO NOTHING",
            "JOIN dividends",
            "INSERT INTO dividends",
            "n.user_id, n.settlement_date, n.product",
            // 同一内容の判定は内容列の突き合わせで行う (user_id は対象外)
            "t.settlement_date IS NOT DISTINCT FROM k.settlement_date",
            "b.product IS NOT DISTINCT FROM s.product",
        ] {
            assert!(sql.contains(fragment), "missing {fragment}: {sql}");
        }
        assert!(
            !sql.contains("user_id IS NOT DISTINCT FROM"),
            "user_id を内容突き合わせに含めない: {sql}"
        );
    }
}
