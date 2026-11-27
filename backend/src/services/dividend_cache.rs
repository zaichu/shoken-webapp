mod logic;
// tests/db_price.rs からの検証用に公開しているため docs には出さない
#[doc(hidden)]
pub mod persistence;

use crate::db::{Bind, Db};
use crate::errors::{ApiError, UpstreamError};
use crate::models::dividend_cache::{DividendCache, DividendPerShareItem};
use crate::services::jquants::JQuantsClient;
use crate::services::price_cron;
use rust_decimal::prelude::ToPrimitive;
use shared::dividend_per_share::DividendCacheStatus;
use shared::value::{SecurityCode, UserId};
use std::collections::HashMap;
use time::{Date, OffsetDateTime};

use logic::compute_is_stale;
use persistence::{fetch_and_cache, update_cache_error};

#[cfg(target_arch = "wasm32")]
macro_rules! cache_info {
    ($($arg:tt)*) => { worker::console_log!($($arg)*) };
}

#[cfg(not(target_arch = "wasm32"))]
macro_rules! cache_info {
    ($($arg:tt)*) => { tracing::info!($($arg)*) };
}

#[cfg(target_arch = "wasm32")]
macro_rules! cache_warn {
    ($($arg:tt)*) => { worker::console_warn!($($arg)*) };
}

#[cfg(not(target_arch = "wasm32"))]
macro_rules! cache_warn {
    ($($arg:tt)*) => { tracing::warn!($($arg)*) };
}

#[cfg(target_arch = "wasm32")]
macro_rules! cache_error {
    ($($arg:tt)*) => { worker::console_error!($($arg)*) };
}

#[cfg(not(target_arch = "wasm32"))]
macro_rules! cache_error {
    ($($arg:tt)*) => { tracing::error!($($arg)*) };
}

/// 429 発生時の全インスタンス共有 cooldown 期間（秒）
const RATE_LIMIT_COOLDOWN_SECS: i32 = 60;

/// market_data_provider_rate_control.provider の J-Quants 用キー
const JQUANTS_PROVIDER: &str = "jquants";

/// scheduled イベント1回の実行で消化する銘柄数の上限。
/// 12秒間隔スロットで最大約4銘柄/分（設計 §8-4）。残りは次回の cron に委ねる
const MAX_DRAIN_CODES_PER_RUN: i64 = 4;

/// 429 以外で取得に失敗した行の再試行間隔(秒)。毎分の永久再試行を止めるため1日置きにする
const ERROR_RETRY_INTERVAL_SECS: i32 = 24 * 60 * 60;

/// 429 レートリミットエラーの場合に消化を打ち切るべきか判定する
const fn should_abort_on_error(e: &ApiError) -> bool {
    matches!(e, ApiError::Upstream(UpstreamError::RateLimited))
}

/// キャッシュをバッチ取得し、未取得/TTL切れ銘柄を pending 行として DB に積む。
/// scheduled イベント（毎分 cron）が drain_refresh_queue で消化する
pub async fn get_batch(
    pool: &Db,
    jquants_client: Option<&JQuantsClient>,
    user_id: UserId,
    codes: &[SecurityCode],
) -> Result<Vec<DividendPerShareItem>, ApiError> {
    let (items, refresh_codes) = fetch_cached_items(pool, user_id, codes).await?;
    let (requested, cached) = count_requested_and_cached(codes, &refresh_codes);
    let mut pending = 0;
    let mut ok = 0;
    let mut error = 0;
    let mut none = 0;
    for item in &items {
        match item.status {
            DividendCacheStatus::Pending => pending += 1,
            DividendCacheStatus::Ok | DividendCacheStatus::Zero => ok += 1,
            DividendCacheStatus::Error => error += 1,
        }
        if item.dividend_per_share.is_none() {
            none += 1;
        }
    }

    if !refresh_codes.is_empty() {
        if jquants_client.is_some() {
            enqueue_refresh(pool, &refresh_codes).await?;
            cache_info!(
                "配当キャッシュ要求: requested={}, cached={}, pending={}, ok={}, error={}, none={}, refresh={}, enqueue=true",
                requested,
                cached,
                pending,
                ok,
                error,
                none,
                refresh_codes.len(),
            );
        } else {
            cache_warn!("JQUANTS_API_KEY が未設定のため更新キュー投入をスキップ");
            cache_info!(
                "配当キャッシュ要求: requested={}, cached={}, pending={}, ok={}, error={}, none={}, refresh={}, enqueue=false",
                requested,
                cached,
                pending,
                ok,
                error,
                none,
                refresh_codes.len()
            );
        }
    } else {
        cache_info!(
            "配当キャッシュ要求: requested={}, cached={}, pending={}, ok={}, error={}, none={}, refresh=0, enqueue=false",
            requested,
            cached,
            pending,
            ok,
            error,
            none
        );
    }

    Ok(items)
}

/// 未取得銘柄を pending 行として積む。銘柄の実在はここでは判定しない
/// （銘柄マスタは網羅性を保証できず、保有・取引テーブルは形式のみ検証で
/// ユーザーが任意コードを書き込めるため、どちらも実在の証拠にならない。
/// 未知コードの浪費は失敗行の再試行間隔で抑える）。
/// 既存行は stale_at / cooldown 経過で cron の選定条件を満たすため、そのままにする
/// （status が pending の間は compute_is_stale=false で再投入も起きない）
async fn enqueue_refresh(pool: &Db, codes: &[SecurityCode]) -> Result<(), ApiError> {
    crate::db::query(
        "SELECT public.dividend_cache_enqueue_v2($1)",
        vec![Bind::from(codes.to_vec())],
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn fetch_cached_items(
    pool: &Db,
    user_id: UserId,
    codes: &[SecurityCode],
) -> Result<(Vec<DividendPerShareItem>, Vec<SecurityCode>), ApiError> {
    if codes.is_empty() {
        return Ok((vec![], vec![]));
    }

    // DB からキャッシュを一括取得（ANY がDB側で重複を除く）
    let cached = crate::db::query_as::<DividendCache>(
        r#"
        SELECT security_code, dividend_per_share, status,
               fetched_at, stale_at, provider, created_at, updated_at
        FROM dividend_per_share_cache
        WHERE security_code = ANY($1)
        "#,
        vec![Bind::from(codes.to_vec())],
    )
    .fetch_all(pool)
    .await?;

    let now = OffsetDateTime::now_utc();
    let today = now.to_offset(time::macros::offset!(+9)).date();
    let annual_counts = fetch_annual_counts(pool, user_id, codes, today).await?;

    let cache_map: std::collections::HashMap<&str, &DividendCache> = cached
        .iter()
        .map(|c| (c.security_code.as_str(), c))
        .collect();

    Ok(build_batch_items(codes, &cache_map, &annual_counts, now))
}

fn annual_count_start(today: Date) -> Date {
    let year = today.year() - 1;
    today
        .replace_year(year)
        .or_else(|_| Date::from_calendar_date(year, time::Month::February, 28))
        .unwrap_or(Date::MIN)
}

async fn fetch_annual_counts(
    pool: &Db,
    user_id: UserId,
    codes: &[SecurityCode],
    today: Date,
) -> Result<HashMap<SecurityCode, i64>, ApiError> {
    let rows = crate::db::query(
        r#"
        SELECT security_code, COUNT(DISTINCT settlement_date)
        FROM dividends
        WHERE user_id = $1 AND security_code = ANY($2)
          AND settlement_date > $3 AND settlement_date <= $4
        GROUP BY security_code
        "#,
        vec![
            Bind::from(user_id),
            Bind::from(codes.to_vec()),
            Bind::from(annual_count_start(today)),
            Bind::from(today),
        ],
    )
    .fetch_all_with_user::<(SecurityCode, i64)>(pool, user_id)
    .await?;
    Ok(rows.into_iter().collect())
}

/// scheduled イベントから stale/pending 銘柄を消化する。
/// レート制御は market_data_provider_rate_control で全インスタンス共有されるため、
/// isolate が並走しても 12 秒間隔は破られない（429→cooldown+中断、スロット失敗→中断）。
/// 戻り値は今回の実行で実際に取得を試みた件数（ログ・テスト用）
pub async fn drain_refresh_queue(
    pool: &Db,
    jquants_client: &JQuantsClient,
) -> Result<usize, ApiError> {
    // error 行は再試行間隔(429 cooldown または ERROR_RETRY_INTERVAL_SECS)が
    // stale_at に入り、経過するまで対象外。pending 行は stale_at が NULL。
    let codes: Vec<SecurityCode> = crate::db::query(
        r#"
        SELECT security_code FROM dividend_per_share_cache
        WHERE status = 'pending' OR stale_at < NOW()
        ORDER BY stale_at ASC NULLS FIRST, updated_at ASC
        LIMIT $1
        "#,
        vec![Bind::from(MAX_DRAIN_CODES_PER_RUN)],
    )
    .fetch_all::<(SecurityCode,), _>(pool)
    .await?
    .into_iter()
    .map(|(code,)| code)
    .collect();

    cache_info!("配当キャッシュ drain 対象: count={}", codes.len());

    let selected = codes.len();
    let mut attempted = 0;
    let mut succeeded = 0;
    let mut failed = 0;
    let mut rate_limited = 0;
    let mut waited_seconds = 0;
    let mut gave_up = false;
    for code in codes {
        if let Ok(waited) = acquire_rate_slot(pool).await {
            waited_seconds += waited;
        } else {
            cache_error!("レート制御スロット取得失敗");
            gave_up = true;
            break;
        }
        attempted += 1;
        match fetch_and_cache(pool, jquants_client, &code).await {
            Ok(status) => {
                succeeded += 1;
                cache_info!("配当キャッシュ更新完了: status={}", status);
            }
            Err(e) if should_abort_on_error(&e) => {
                rate_limited += 1;
                cache_warn!("配当キャッシュ更新: レートリミット超過、消化を中断");
                if let Err(err) =
                    update_cache_error(pool, &code, &e.to_string(), RATE_LIMIT_COOLDOWN_SECS).await
                {
                    cache_error!("配当キャッシュ エラー記録失敗: code={}, err={}", code, err);
                }
                if let Err(err) = push_rate_control_cooldown(pool).await {
                    cache_error!("レートリミット cooldown 設定失敗: err={}", err);
                }
                break;
            }
            Err(e) => {
                failed += 1;
                cache_error!("配当キャッシュ更新エラー");
                let _ = update_cache_error(pool, &code, &e.to_string(), ERROR_RETRY_INTERVAL_SECS)
                    .await;
            }
        }
    }
    cache_info!(
        "配当キャッシュ drain 結果: selected={}, attempted={}, waited_seconds={}, gave_up={}, success={}, failure={}, rate_limited={}",
        selected,
        attempted,
        waited_seconds,
        gave_up,
        succeeded,
        failed,
        rate_limited
    );
    Ok(attempted)
}

#[expect(clippy::needless_lifetimes)]
fn build_batch_items<'a>(
    codes: &'a [SecurityCode],
    cache_map: &std::collections::HashMap<&str, &DividendCache>,
    annual_counts: &HashMap<SecurityCode, i64>,
    now: OffsetDateTime,
) -> (Vec<DividendPerShareItem>, Vec<SecurityCode>) {
    // items は元の codes 順で構築し API の返却件数を維持する
    // refresh_codes は初出現順を保持しつつ重複を除去する（更新優先度順を維持するため）
    let mut refresh_seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut refresh_codes: Vec<SecurityCode> = Vec::new();
    let mut items: Vec<DividendPerShareItem> = Vec::with_capacity(codes.len());

    for code in codes {
        let cached_entry = cache_map.get(code.as_str());
        let is_stale = cached_entry.is_none_or(|c| compute_is_stale(c.status, c.stale_at, now));
        if is_stale && refresh_seen.insert(code.as_str()) {
            refresh_codes.push(code.clone());
        }
        let item = DividendPerShareItem {
            security_code: code.clone(),
            annual_count: annual_counts
                .get(code)
                .map_or(1, |&count| u32::try_from(count.max(1)).unwrap_or(u32::MAX)),
            dividend_per_share: cached_entry
                .and_then(|c| c.dividend_per_share)
                .and_then(|d| d.to_f64()),
            status: cached_entry.map_or(DividendCacheStatus::Pending, |c| c.status),
            fetched_at: cached_entry.and_then(|c| c.fetched_at),
            is_stale: cached_entry.is_some_and(|_| is_stale),
        };
        items.push(item);
    }

    (items, refresh_codes)
}

fn count_requested_and_cached(
    codes: &[SecurityCode],
    refresh_codes: &[SecurityCode],
) -> (usize, usize) {
    let requested: std::collections::HashSet<_> = codes.iter().map(SecurityCode::as_str).collect();
    let refresh: std::collections::HashSet<_> =
        refresh_codes.iter().map(SecurityCode::as_str).collect();
    let cached = requested.difference(&refresh).count();
    (requested.len(), cached)
}

/// DBレート制御テーブルを使って次の実行スロットを予約し、必要なら待機する
/// 1リクエスト = 12秒間隔（60秒 / 5回）を全インスタンスで原子的に保証
pub async fn acquire_rate_slot(pool: &Db) -> Result<u64, ApiError> {
    // UPSERT でスロットを予約し、前のスロット開始時刻を返す
    let slot_time = crate::db::query_scalar::<Option<time::OffsetDateTime>>(
        "SELECT public.rate_control_acquire_jquants_v2()",
        vec![],
    )
    .fetch_one(pool)
    .await?;

    let mut waited_ms = 0;
    if let Some(slot_time) = slot_time {
        let now = OffsetDateTime::now_utc();
        if slot_time > now {
            let wait_ms = u64::try_from((slot_time - now).whole_milliseconds().max(0)).unwrap_or(0);
            if wait_ms > 0 {
                waited_ms = wait_ms;
                price_cron::sleep_millis(wait_ms).await;
            }
        }
    }

    Ok(waited_ms.div_ceil(1000))
}

/// 429 発生時に market_data_provider_rate_control.next_available_at を少なくとも cooldown 分先へ延ばす
/// 既存の future 値がある場合は後退させず、GREATEST で大きい方を維持する
async fn push_rate_control_cooldown(pool: &Db) -> Result<(), ApiError> {
    crate::db::query(
        "SELECT public.rate_control_cooldown_v2($1, $2)",
        vec![
            Bind::from(JQUANTS_PROVIDER),
            Bind::from(RATE_LIMIT_COOLDOWN_SECS),
        ],
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use time::Duration;

    fn make_cache(
        code: &str,
        status: DividendCacheStatus,
        stale_at: Option<time::OffsetDateTime>,
    ) -> DividendCache {
        DividendCache {
            security_code: code.parse().unwrap(),
            dividend_per_share: Some(rust_decimal_macros::dec!(30.0)),
            status,
            fetched_at: Some(OffsetDateTime::now_utc()),
            stale_at,
            provider: "jquants".to_string(),
            created_at: OffsetDateTime::now_utc(),
            updated_at: OffsetDateTime::now_utc(),
        }
    }

    fn make_cache_map(caches: &[DividendCache]) -> std::collections::HashMap<&str, &DividendCache> {
        caches
            .iter()
            .map(|cache| (cache.security_code.as_str(), cache))
            .collect()
    }

    fn fixed_now() -> time::OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1704844800).expect("固定時刻の生成に失敗")
    }

    fn code(s: &str) -> SecurityCode {
        s.parse().unwrap()
    }

    #[test]
    fn annual_count_window_starts_twelve_calendar_months_earlier() {
        use time::macros::date;

        assert_eq!(
            annual_count_start(date!(2026 - 11 - 28)),
            date!(2025 - 11 - 28)
        );
        assert_eq!(
            annual_count_start(date!(2024 - 02 - 29)),
            date!(2023 - 02 - 28)
        );
    }

    #[test]
    fn annual_count_uses_receipt_count_with_one_as_minimum() {
        let codes = [code("9902"), code("9904"), code("9900"), code("9901")];
        let counts = std::collections::HashMap::from([
            (code("9902"), 2),
            (code("9904"), 4),
            (code("9900"), 0),
        ]);
        let (items, _) = build_batch_items(
            &codes,
            &std::collections::HashMap::new(),
            &counts,
            fixed_now(),
        );

        let counts: Vec<_> = items.iter().map(|item| item.annual_count).collect();
        assert_eq!(counts, [2, 4, 1, 1]);
    }

    #[test]
    fn test_empty_codes() {
        let codes = Vec::new();
        let cache_map = std::collections::HashMap::new();

        let (items, refresh_codes) =
            build_batch_items(&codes, &cache_map, &HashMap::new(), fixed_now());

        assert!(items.is_empty());
        assert_eq!(refresh_codes, [] as [shared::value::SecurityCode; 0]);
    }

    #[test]
    fn test_uncached_code() {
        let codes = vec![code("9931")];
        let cache_map = std::collections::HashMap::new();

        let (items, refresh_codes) =
            build_batch_items(&codes, &cache_map, &HashMap::new(), fixed_now());

        assert_eq!(refresh_codes, vec![code("9931")]);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].security_code.as_str(), "9931");
        assert_eq!(items[0].status, DividendCacheStatus::Pending);
        assert_eq!(items[0].dividend_per_share, None);
        assert!(!items[0].is_stale);
    }

    #[test]
    fn test_cached_fresh() {
        let now = fixed_now();
        let caches = vec![make_cache(
            "9931",
            DividendCacheStatus::Ok,
            Some(now + Duration::days(1)),
        )];
        let cache_map = make_cache_map(&caches);
        let codes = vec![code("9931")];

        let (items, refresh_codes) = build_batch_items(&codes, &cache_map, &HashMap::new(), now);

        assert_eq!(refresh_codes, [] as [shared::value::SecurityCode; 0]);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].status, DividendCacheStatus::Ok);
        assert!(!items[0].is_stale);
    }

    #[test]
    fn test_cached_stale() {
        let now = fixed_now();
        let caches = vec![make_cache(
            "9931",
            DividendCacheStatus::Ok,
            Some(now - Duration::days(1)),
        )];
        let cache_map = make_cache_map(&caches);
        let codes = vec![code("9931")];

        let (items, refresh_codes) = build_batch_items(&codes, &cache_map, &HashMap::new(), now);

        assert_eq!(refresh_codes, vec![code("9931")]);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].status, DividendCacheStatus::Ok);
        assert!(items[0].is_stale);
    }

    #[test]
    fn test_cached_error() {
        let now = fixed_now();
        let caches = vec![make_cache("9931", DividendCacheStatus::Error, None)];
        let cache_map = make_cache_map(&caches);
        let codes = vec![code("9931")];

        let (items, refresh_codes) = build_batch_items(&codes, &cache_map, &HashMap::new(), now);

        assert_eq!(refresh_codes, vec![code("9931")]);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].status, DividendCacheStatus::Error);
        assert!(items[0].is_stale);
    }

    #[test]
    fn test_cached_error_with_future_stale_at_is_not_stale() {
        // 429 cooldown 中: status=error かつ stale_at が future の場合は
        // is_stale=false となり refresh_codes に入らない
        let now = fixed_now();
        let caches = vec![make_cache(
            "9931",
            DividendCacheStatus::Error,
            Some(now + Duration::hours(1)),
        )];
        let cache_map = make_cache_map(&caches);
        let codes = vec![code("9931")];

        let (items, refresh_codes) = build_batch_items(&codes, &cache_map, &HashMap::new(), now);

        assert_eq!(refresh_codes, [] as [shared::value::SecurityCode; 0]);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].status, DividendCacheStatus::Error);
        assert!(!items[0].is_stale);
    }

    #[test]
    fn test_duplicate_codes() {
        let now = fixed_now();
        let caches = vec![make_cache(
            "9931",
            DividendCacheStatus::Ok,
            Some(now - Duration::days(1)),
        )];
        let cache_map = make_cache_map(&caches);
        let codes = vec![code("9931"), code("9931")];

        let (items, refresh_codes) = build_batch_items(&codes, &cache_map, &HashMap::new(), now);

        assert_eq!(items.len(), 2);
        assert_eq!(refresh_codes, vec![code("9931")]);
        assert_eq!(count_requested_and_cached(&codes, &refresh_codes), (1, 0));
    }

    #[test]
    fn test_order_preserved() {
        let now = fixed_now();
        let caches = vec![
            make_cache(
                "1111",
                DividendCacheStatus::Ok,
                Some(now + Duration::days(1)),
            ),
            make_cache(
                "2222",
                DividendCacheStatus::Ok,
                Some(now + Duration::days(1)),
            ),
            make_cache(
                "3333",
                DividendCacheStatus::Ok,
                Some(now + Duration::days(1)),
            ),
        ];
        let cache_map = make_cache_map(&caches);
        let codes = vec![code("3333"), code("1111"), code("2222")];

        let (items, refresh_codes) = build_batch_items(&codes, &cache_map, &HashMap::new(), now);

        assert_eq!(refresh_codes, [] as [shared::value::SecurityCode; 0]);
        assert_eq!(
            items
                .iter()
                .map(|item| item.security_code.as_str())
                .collect::<Vec<_>>(),
            vec!["3333", "1111", "2222"]
        );
    }
}
