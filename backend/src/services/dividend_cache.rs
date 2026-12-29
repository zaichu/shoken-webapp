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
use shared::value::SecurityCode;
use time::OffsetDateTime;

use logic::compute_is_stale;
use logic::{DividendSplit, preferred_round_pair};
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

/// キャッシュをバッチ取得し、未登録の銘柄だけを pending 行として DB に積む。
/// scheduled イベント（毎分 cron）が drain_refresh_queue で消化する
pub async fn get_batch(
    pool: &Db,
    jquants_client: Option<&JQuantsClient>,
    codes: &[SecurityCode],
) -> Result<Vec<DividendPerShareItem>, ApiError> {
    let (items, refresh_codes) = fetch_cached_items(pool, codes).await?;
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
            DividendCacheStatus::Unknown => {}
        }
        if item.dividend_per_share.is_none() {
            none += 1;
        }
    }

    if refresh_codes.is_empty() {
        cache_info!(
            "配当キャッシュ要求: requested={}, cached={}, pending={}, ok={}, error={}, none={}, refresh=0, enqueue=false",
            requested,
            cached,
            pending,
            ok,
            error,
            none
        );
    } else if jquants_client.is_some() {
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

    Ok(items)
}

/// 未取得銘柄を pending 行として積む。銘柄の実在はここでは判定しない
/// （銘柄マスタは網羅性を保証できず、保有・取引テーブルは形式のみ検証で
/// ユーザーが任意コードを書き込めるため、どちらも実在の証拠にならない。
/// 未知コードの浪費は失敗行の再試行間隔で抑える）。
/// 既存行は stale_at / cooldown 経過で cron の選定条件を満たすため、そのままにする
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
    codes: &[SecurityCode],
) -> Result<(Vec<DividendPerShareItem>, Vec<SecurityCode>), ApiError> {
    if codes.is_empty() {
        return Ok((vec![], vec![]));
    }

    // DB からキャッシュを一括取得（ANY がDB側で重複を除く）
    let cached = crate::db::query_as::<DividendCache>(
        r"
        SELECT security_code, dividend_per_share, status, disclosed_date, split_date,
               fetched_at, stale_at,
               result_dividend_2q, result_dividend_fy,
               forecast_dividend_2q, forecast_dividend_fy,
               next_forecast_dividend_2q, next_forecast_dividend_fy
        FROM dividend_per_share_cache
        LEFT JOIN security_prices USING (security_code)
        WHERE security_code = ANY($1)
        ",
        vec![Bind::from(codes.to_vec())],
    )
    .fetch_all(pool)
    .await?;

    let now = OffsetDateTime::now_utc();

    let cache_map: std::collections::HashMap<&str, &DividendCache> = cached
        .iter()
        .map(|c| (c.security_code.as_str(), c))
        .collect();

    Ok(build_batch_items(codes, &cache_map, now))
}

async fn refresh_candidates(
    pool: &Db,
    code: Option<&SecurityCode>,
) -> Result<Vec<SecurityCode>, ApiError> {
    // 予想改定を早く拾うため、取得成功時だけ保存済み TTL に上限をかける。
    let codes = crate::db::query(
        r"
        SELECT security_code
        FROM (
            SELECT security_code, status, updated_at,
                   CASE WHEN status IN ('ok', 'zero') AND stale_at IS NOT NULL
                        THEN LEAST(stale_at, fetched_at + make_interval(secs => $2::integer))
                        ELSE stale_at
                   END AS refresh_at
            FROM dividend_per_share_cache
            WHERE $3::text IS NULL OR security_code = $3
        ) AS cache
        WHERE status = 'pending' OR refresh_at IS NULL OR refresh_at < NOW()
        ORDER BY refresh_at ASC NULLS FIRST, updated_at ASC
        LIMIT $1
        ",
        vec![
            Bind::from(self::MAX_DRAIN_CODES_PER_RUN),
            Bind::from(logic::FORECAST_TTL_SECS),
            Bind::from(code.map(SecurityCode::as_str)),
        ],
    )
    .fetch_all::<(SecurityCode,), _>(pool)
    .await?
    .into_iter()
    .map(|(code,)| code)
    .collect();
    Ok(codes)
}

/// scheduled イベントから stale/pending 銘柄を消化する。
/// レート制御は market_data_provider_rate_control で全インスタンス共有されるため、
/// isolate が並走しても 12 秒間隔は破られない（429→cooldown+中断、スロット失敗→中断）。
/// 戻り値は今回の実行で実際に取得を試みた件数（ログ・テスト用）
pub async fn drain_refresh_queue(
    pool: &Db,
    jquants_client: &JQuantsClient,
) -> Result<usize, ApiError> {
    let codes = self::refresh_candidates(pool, None).await?;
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
        if self::refresh_candidates(pool, Some(&code))
            .await?
            .is_empty()
        {
            continue;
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

fn build_batch_items(
    codes: &[SecurityCode],
    cache_map: &std::collections::HashMap<&str, &DividendCache>,
    now: OffsetDateTime,
) -> (Vec<DividendPerShareItem>, Vec<SecurityCode>) {
    // items は元の codes 順で構築し API の返却件数を維持する
    // refresh_codes は初出現順を保持しつつ重複を除去する（更新優先度順を維持するため）
    let mut refresh_seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut refresh_codes: Vec<SecurityCode> = Vec::new();
    let mut items: Vec<DividendPerShareItem> = Vec::with_capacity(codes.len());

    let today = now.to_offset(time::macros::offset!(+9)).date();
    for code in codes {
        let cached_entry = cache_map.get(code.as_str()).copied();
        if cached_entry.is_none() && refresh_seen.insert(code.as_str()) {
            refresh_codes.push(code.clone());
        }
        let usable = cached_entry.filter(|c| {
            c.status == DividendCacheStatus::Pending
                || c.split_date.is_none_or(|split| {
                    split > today || c.disclosed_date.is_some_and(|date| date >= split)
                })
        });
        let (interim, final_) = usable.map_or((None, None), |c| {
            preferred_round_pair(&DividendSplit {
                result_2q: c.result_dividend_2q,
                result_fy: c.result_dividend_fy,
                forecast_2q: c.forecast_dividend_2q,
                forecast_fy: c.forecast_dividend_fy,
                next_2q: c.next_forecast_dividend_2q,
                next_fy: c.next_forecast_dividend_fy,
            })
        });
        let item = DividendPerShareItem {
            security_code: code.clone(),
            dividend_per_share: usable
                .and_then(|c| c.dividend_per_share)
                .and_then(|d| d.to_f64()),
            interim_dividend_per_share: interim.and_then(|d| d.to_f64()),
            final_dividend_per_share: final_.and_then(|d| d.to_f64()),
            status: match (cached_entry, usable) {
                (_, Some(c)) => c.status,
                (Some(_), None) => DividendCacheStatus::Unknown,
                (None, None) => DividendCacheStatus::Pending,
            },
            fetched_at: cached_entry.and_then(|c| c.fetched_at),
            is_stale: cached_entry
                .is_some_and(|c| compute_is_stale(c.status, c.fetched_at, c.stale_at, now)),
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
            split_date: None,
            disclosed_date: None,
            fetched_at: Some(OffsetDateTime::now_utc()),
            stale_at,
            result_dividend_2q: None,
            result_dividend_fy: None,
            forecast_dividend_2q: None,
            forecast_dividend_fy: None,
            next_forecast_dividend_2q: None,
            next_forecast_dividend_fy: None,
        }
    }

    fn make_cache_map(caches: &[DividendCache]) -> std::collections::HashMap<&str, &DividendCache> {
        caches
            .iter()
            .map(|cache| (cache.security_code.as_str(), cache))
            .collect()
    }

    fn fixed_now() -> time::OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_704_844_800).expect("固定時刻の生成に失敗")
    }

    fn code(s: &str) -> SecurityCode {
        s.parse().unwrap()
    }

    #[tokio::test]
    #[ignore = "requires Docker to run Postgres container"]
    async fn mixed_batch_preserves_status_and_refresh_candidates() {
        let (pool, _node) = crate::test_db::start_test_pool().await;
        crate::db::query(
            "INSERT INTO dividend_per_share_cache
                (security_code, status, dividend_per_share, stale_at, updated_at)
             VALUES ('9901', 'pending', NULL, NULL, NOW() - INTERVAL '1 hour'),
                    ('9902', 'ok', 30, NOW() - INTERVAL '1 day', NOW()),
                    ('9903', 'error', NULL, NOW() + INTERVAL '1 hour', NOW())",
            vec![],
        )
        .execute(&pool)
        .await
        .unwrap();
        let client = JQuantsClient::new("test-api-key".to_string());
        let codes = [code("9901"), code("9902"), code("9903"), code("9904")];
        let items = get_batch(&pool, Some(&client), &codes).await.unwrap();

        assert_eq!(
            items
                .iter()
                .map(|item| (item.security_code.as_str(), item.status, item.is_stale))
                .collect::<Vec<_>>(),
            [
                ("9901", DividendCacheStatus::Pending, false),
                ("9902", DividendCacheStatus::Ok, true),
                ("9903", DividendCacheStatus::Error, false),
                ("9904", DividendCacheStatus::Pending, false),
            ]
        );
        assert_eq!(items[1].dividend_per_share, Some(30.0));
        assert_eq!(
            refresh_candidates(&pool, None).await.unwrap(),
            [code("9901"), code("9904"), code("9902")]
        );
    }

    #[test]
    fn split_masks_only_older_or_undated_disclosures_from_midnight_jst() {
        use time::macros::{date, datetime};
        let mut cache = make_cache("9901", DividendCacheStatus::Ok, None);
        cache.dividend_per_share = Some(rust_decimal_macros::dec!(120));
        cache.forecast_dividend_2q = Some(rust_decimal_macros::dec!(50));
        cache.forecast_dividend_fy = Some(rust_decimal_macros::dec!(70));
        let day = date!(2026 - 10 - 06);
        let midnight = datetime!(2026-10-05 15:00 UTC);
        let item = |entry: &DividendCache, now| {
            build_batch_items(
                &[code("9901")],
                &make_cache_map(std::slice::from_ref(entry)),
                now,
            )
            .0
            .remove(0)
        };
        let original = item(&cache, midnight);
        assert_eq!(original.dividend_per_share, Some(120.0));
        assert_eq!(original.interim_dividend_per_share, Some(50.0));
        assert_eq!(original.final_dividend_per_share, Some(70.0));
        cache.split_date = Some(day);
        for disclosed in [None, Some(date!(2026 - 10 - 05))] {
            cache.disclosed_date = disclosed;
            for status in [
                DividendCacheStatus::Ok,
                DividendCacheStatus::Error,
                DividendCacheStatus::Zero,
            ] {
                cache.status = status;
                let annual = if status == DividendCacheStatus::Zero {
                    0
                } else {
                    120
                };
                cache.dividend_per_share = Some(annual.into());
                let before = item(&cache, midnight - Duration::seconds(1));
                assert_eq!(before.status, status);
                assert_eq!(before.dividend_per_share, Some(f64::from(annual)));
                let after = item(&cache, midnight);
                assert_eq!(after.status, DividendCacheStatus::Unknown);
                assert_eq!(after.dividend_per_share, None);
                assert_eq!(after.interim_dividend_per_share, None);
                assert_eq!(after.final_dividend_per_share, None);
            }
        }
        cache.status = DividendCacheStatus::Ok;
        cache.dividend_per_share = Some(rust_decimal_macros::dec!(60));
        cache.disclosed_date = Some(day);
        assert_eq!(item(&cache, midnight).dividend_per_share, Some(60.0));
    }

    #[test]
    fn test_empty_codes() {
        let codes = Vec::new();
        let cache_map = std::collections::HashMap::new();

        let (items, refresh_codes) = build_batch_items(&codes, &cache_map, fixed_now());

        assert!(items.is_empty());
        assert_eq!(refresh_codes, [] as [shared::value::SecurityCode; 0]);
    }

    #[test]
    fn test_uncached_code() {
        let codes = vec![code("9931")];
        let cache_map = std::collections::HashMap::new();

        let (items, refresh_codes) = build_batch_items(&codes, &cache_map, fixed_now());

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

        let (items, refresh_codes) = build_batch_items(&codes, &cache_map, now);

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

        let (items, refresh_codes) = build_batch_items(&codes, &cache_map, now);

        assert_eq!(refresh_codes, [] as [shared::value::SecurityCode; 0]);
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

        let (items, refresh_codes) = build_batch_items(&codes, &cache_map, now);

        assert_eq!(refresh_codes, [] as [shared::value::SecurityCode; 0]);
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

        let (items, refresh_codes) = build_batch_items(&codes, &cache_map, now);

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
        let codes = vec![code("9931"), code("9932"), code("9931"), code("9932")];

        let (items, refresh_codes) = build_batch_items(&codes, &cache_map, now);

        assert_eq!(items.len(), 4);
        assert_eq!(refresh_codes, vec![code("9932")]);
        assert_eq!(count_requested_and_cached(&codes, &refresh_codes), (2, 1));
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

        let (items, refresh_codes) = build_batch_items(&codes, &cache_map, now);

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
