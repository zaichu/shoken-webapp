//! 保有銘柄の現在値を cron で自動更新する。
//! 取得元は `fetch_close_price` 1関数に集約し、別の取得元への差し替えは
//! この関数だけを直せばよい形にする（Yahoo Finance chart API は非公式）。

use crate::db::{Bind, Db};
use crate::errors::{ApiError, UpstreamError};
use crate::services::price_cron;
use rust_decimal::Decimal;
use serde::Deserialize;
use shared::value::SecurityCode;
#[cfg(not(target_arch = "wasm32"))]
use std::future::Future;
use time::{Date, OffsetDateTime, Weekday};

/// Yahoo Finance chart API（非公式）。`<code>.T` は東証銘柄。
const CHART_BASE_URL: &str = "https://query2.finance.yahoo.com/v8/finance/chart";

/// User-Agent を付けない要求は Yahoo 側が 429 で拒否するため、ブラウザ相当の値を送る
#[cfg(any(target_arch = "wasm32", test))]
const CHART_REQUEST_HEADERS: &[(&str, &str)] = &[("User-Agent", "Mozilla/5.0")];

/// cron 1回で処理する銘柄数の上限。無料枠の CPU 時間に収まるよう絞る。
/// 残りは次回の cron に委ねる（最終試行時刻が古い順に処理するため循環する）
const MAX_CODES_PER_RUN: i64 = 15;

/// wasm は tracing subscriber を持たないため、Worker 上では console 系へ出す
#[cfg(target_arch = "wasm32")]
macro_rules! svc_log {
    (info, $($t:tt)*) => { worker::console_log!($($t)*) };
    (warn, $($t:tt)*) => { worker::console_warn!($($t)*) };
    (error, $($t:tt)*) => { worker::console_error!($($t)*) };
}

#[cfg(not(target_arch = "wasm32"))]
macro_rules! svc_log {
    (info, $($t:tt)*) => { tracing::info!($($t)*) };
    (warn, $($t:tt)*) => { tracing::warn!($($t)*) };
    (error, $($t:tt)*) => { tracing::error!($($t)*) };
}

/// Yahoo chart API から取り出した終値
#[derive(Debug, Clone, PartialEq)]
pub struct ClosePrice {
    pub close: Decimal,
    /// 終値の基準日（JST）
    pub as_of: Date,
    /// 直前の取引日の終値。取得できたときだけ daily_change を更新する
    pub prev_close: Option<Decimal>,
    pub split: Option<StockSplit>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StockSplit {
    pub date: Date,
    pub numerator: Decimal,
    pub denominator: Decimal,
}

#[derive(Deserialize)]
struct ChartResponse {
    chart: ChartBody,
}

#[derive(Deserialize)]
struct ChartBody {
    result: Option<Vec<ChartResult>>,
    error: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct ChartResult {
    timestamp: Option<Vec<i64>>,
    indicators: Indicators,
    events: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct Indicators {
    quote: Vec<Quote>,
}

#[derive(Deserialize)]
struct Quote {
    close: Option<Vec<Option<f64>>>,
}

fn jst_date(timestamp: i64) -> Option<Date> {
    OffsetDateTime::from_unix_timestamp(timestamp)
        .ok()?
        .checked_add(time::Duration::hours(9))
        .map(OffsetDateTime::date)
}

fn latest_split(events: &serde_json::Value) -> Option<StockSplit> {
    events
        .get("splits")?
        .as_object()?
        .values()
        .filter_map(|event| {
            let date = self::jst_date(event.get("date")?.as_i64()?)?;
            let numerator: Decimal = Deserialize::deserialize(event.get("numerator")?).ok()?;
            let denominator: Decimal = Deserialize::deserialize(event.get("denominator")?).ok()?;
            (numerator > Decimal::ZERO && denominator > Decimal::ZERO).then_some(StockSplit {
                date,
                numerator,
                denominator,
            })
        })
        .max_by_key(|split| split.date)
}

/// chart API のレスポンス文字列から終値・基準日・前日終値を取り出す。
/// 日中バーを含まない日足（interval=1d）を想定し、max_as_of 以前のバーから
/// null でない終値を持つ最後のバーを採用する
pub fn parse_chart_close(body: &str, max_as_of: Date) -> Result<ClosePrice, ApiError> {
    let response: ChartResponse = serde_json::from_str(body).map_err(UpstreamError::Decode)?;
    if response.chart.error.is_some() {
        return Err(ApiError::Internal("chart API がエラーを返した"));
    }
    let no_data = || ApiError::Internal("chart API の応答に終値データがない");
    let result = response
        .chart
        .result
        .as_deref()
        .and_then(|results| results.first())
        .ok_or_else(no_data)?;
    let timestamps = result.timestamp.as_deref().ok_or_else(no_data)?;
    let closes = result
        .indicators
        .quote
        .first()
        .and_then(|quote| quote.close.as_deref())
        .ok_or_else(no_data)?;

    // 場中の暫定値は max_as_of より後の日付なのでここで弾かれる
    let mut bars = timestamps
        .iter()
        .zip(closes)
        .rev()
        .filter_map(|(&ts, &close)| Some((self::jst_date(ts)?, close)))
        .filter(|(as_of, _)| *as_of <= max_as_of);
    let (as_of, close) = bars
        .find_map(|(date, close)| Some((date, close?)))
        .ok_or_else(no_data)?;
    Ok(ClosePrice {
        close: price_cron::f64_price(close).ok_or_else(no_data)?,
        as_of,
        prev_close: bars.next().and_then(|(_, c)| price_cron::f64_price(c?)),
        split: result.events.as_ref().and_then(self::latest_split),
    })
}

#[cfg(any(target_arch = "wasm32", test))]
use price_cron::upstream_status_error as chart_status_error;

#[cfg(any(target_arch = "wasm32", test))]
fn chart_url(base_url: &str, code: &SecurityCode) -> String {
    format!(
        "{base_url}/{}.T?range=5d&interval=1d&events=split",
        code.as_str()
    )
}

/// Yahoo chart API から終値を取得する。ホスト側では実行経路がないためエラー固定
/// （テストは parse_chart_close / apply_close_price を直接検証する）
#[cfg(not(target_arch = "wasm32"))]
fn fetch_close_price(
    _base_url: &str,
    _code: &SecurityCode,
    _max_as_of: Date,
) -> impl Future<Output = Result<ClosePrice, ApiError>> {
    std::future::ready(Err(ApiError::Internal(
        "Yahoo Finance への接続は Workers 環境でのみ利用できます",
    )))
}

#[cfg(target_arch = "wasm32")]
async fn fetch_close_price(
    base_url: &str,
    code: &SecurityCode,
    max_as_of: Date,
) -> Result<ClosePrice, ApiError> {
    use worker::{Fetch, Headers, Method, Request, RequestInit};

    let url = self::chart_url(base_url, code);
    let headers = Headers::new();
    for &(name, value) in CHART_REQUEST_HEADERS {
        headers.set(name, value).map_err(UpstreamError::Transport)?;
    }
    let mut init = RequestInit::new();
    init.with_method(Method::Get).with_headers(headers);
    let request = Request::new_with_init(&url, &init).map_err(UpstreamError::Transport)?;
    let mut response = worker::send::SendFuture::new(Fetch::Request(request).send())
        .await
        .map_err(UpstreamError::Transport)?;

    let status = response.status_code();
    if !(200..300).contains(&status) {
        let body = worker::send::SendFuture::new(response.text())
            .await
            .unwrap_or_default();
        worker::console_error!("Yahoo chart API エラー: status={}, code={}", status, code);
        return Err(chart_status_error(status, body));
    }

    let body = worker::send::SendFuture::new(response.text())
        .await
        .map_err(UpstreamError::Transport)?;
    parse_chart_close(&body, max_as_of)
}

/// 取得した終値を共有の security_prices 行へ適用する(1銘柄1行)。
/// 保存済みの基準日より新しい取得日のときだけ更新し、日付の新しいほうを残す。
/// まだ行がない銘柄(マイグレーションとデプロイの隙間に取り込まれた保有など)は挿入する
// tests/db_price.rs からの検証用に公開しているため docs には出さない
#[doc(hidden)]
pub async fn apply_close_price(
    pool: &Db,
    code: &SecurityCode,
    price: &ClosePrice,
) -> Result<u64, ApiError> {
    let affected = crate::db::query_scalar::<i64>(
        "SELECT public.scheduled_stock_price_apply_v3($1, $2, $3, $4, $5, $6, $7)",
        vec![
            Bind::from(code.as_str()),
            Bind::from(price.close),
            Bind::opt(price.prev_close),
            Bind::from(price.as_of),
            Bind::opt(price.split.map(|split| split.date)),
            Bind::opt(price.split.map(|split| split.numerator)),
            Bind::opt(price.split.map(|split| split.denominator)),
        ],
    )
    .fetch_one(pool)
    .await
    .map_err(ApiError::from)?;
    u64::try_from(affected).map_err(|_| ApiError::Internal("株価更新件数が負の値です"))
}

/// 1つ前の平日を返す（土日・月曜は直前の金曜。祝日は扱わない）
fn prev_weekday(date: Date) -> Date {
    date - time::Duration::days(match date.weekday() {
        Weekday::Sunday => 2,
        Weekday::Monday => 3,
        _ => 1,
    })
}

/// 最新の終値が確定している基準日。場中のバーは暫定値のため取引日の
/// 16:00（引け 15:30 + 余裕）までは直前の取引日を、以降は当日を返す
fn latest_close_date(now: OffsetDateTime) -> Date {
    let jst = now + time::Duration::hours(9);
    let live = jst.date();
    if matches!(live.weekday(), Weekday::Saturday | Weekday::Sunday) || jst.hour() < 16 {
        prev_weekday(live)
    } else {
        live
    }
}

/// cron から呼ばれる更新処理。最新の終値の日より共有価格の price_as_of が
/// 古い保有銘柄を、最終試行時刻の古い順に上限件数だけ処理する（全銘柄が最新なら取得しない）。
/// 失敗した銘柄は前回値を残し、全件失敗時は取得元の変更を疑ってエラーログに出す。
/// 戻り値は取得に成功した銘柄数（ログ用）
pub async fn refresh_stock_prices(pool: &Db, base_url: Option<String>) -> Result<usize, ApiError> {
    let latest = latest_close_date(OffsetDateTime::now_utc());
    let codes: Vec<SecurityCode> = price_cron::select_targets(
        pool,
        "SELECT security_code FROM public.scheduled_stock_price_targets_v2($1, $2)",
        "SELECT public.scheduled_stock_price_mark_attempted_v2($1)",
        latest,
        MAX_CODES_PER_RUN,
    )
    .await?
    .into_iter()
    .map(SecurityCode::from_raw)
    .collect();

    let base_url = base_url.unwrap_or_else(|| CHART_BASE_URL.to_string());
    let mut fetched = 0;
    let mut failed = 0;
    for (i, code) in codes.iter().enumerate() {
        if i > 0 {
            price_cron::sleep_millis(price_cron::FETCH_GAP_MS).await;
        }
        match fetch_close_price(&base_url, code, latest).await {
            Ok(price) => {
                fetched += 1;
                match apply_close_price(pool, code, &price).await {
                    Ok(rows) => svc_log!(
                        info,
                        "現在値更新: code={}, as_of={}, rows={}",
                        code,
                        price.as_of,
                        rows
                    ),
                    Err(e) => {
                        failed += 1;
                        svc_log!(error, "現在値の反映に失敗: code={}, err={}", code, e);
                    }
                }
            }
            Err(e) => {
                failed += 1;
                svc_log!(
                    warn,
                    "現在値の取得に失敗（前回値を維持）: code={}, err={}",
                    code,
                    e
                );
            }
        }
    }

    // 件数の内訳を残し、cron が動いたか・どの段階で失敗したかを判別できるようにする
    svc_log!(
        info,
        "現在値更新の結果: 対象={}件, 成功={}件, 失敗={}件",
        codes.len(),
        codes.len() - failed,
        failed
    );
    if price_cron::none_succeeded(codes.len(), fetched) {
        // 全銘柄が失敗 = 個別障害ではなく取得元の応答・エンドポイント変更を疑う
        svc_log!(
            error,
            "現在値の自動取得が全銘柄失敗。取得元（Yahoo chart API）の変更の可能性あり"
        );
    }
    Ok(fetched)
}

/// 予定時刻（UTC エポックミリ秒）の分が5の倍数なら現在値更新を実行するかを返す
// JS からのミリ秒は f64 のため切り捨て・飽和する。範囲外は None→false になる
pub fn should_refresh_at(scheduled_ms: f64) -> bool {
    price_cron::scheduled_time_ms(scheduled_ms).is_some_and(|t| t.minute().is_multiple_of(5))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::Date;

    /// 東証の日足タイムスタンプ（9:00 JST = 0:00 UTC）からなる応答の雛形
    fn chart_body(bars: &[(i64, Option<f64>)]) -> String {
        let timestamps: Vec<String> = bars.iter().map(|(ts, _)| ts.to_string()).collect();
        let closes: Vec<String> = bars
            .iter()
            .map(|(_, c)| c.map_or("null".to_string(), |c| c.to_string()))
            .collect();
        format!(
            r#"{{"chart":{{"result":[{{"timestamp":[{}],"indicators":{{"quote":[{{"close":[{}]}}]}}}}],"error":null}}}}"#,
            timestamps.join(","),
            closes.join(",")
        )
    }

    // 2024-01-16 09:00 JST = 2024-01-16 00:00 UTC
    const T20240116: i64 = 1_705_363_200;
    const T20240117: i64 = T20240116 + 86400;
    const T20240118: i64 = T20240116 + 86400 * 2;
    const T20240119: i64 = T20240116 + 86400 * 3;
    const MAX: Date = Date::MAX;

    #[test]
    fn chart_requests_splits_with_daily_prices() {
        let url = super::chart_url(super::CHART_BASE_URL, &"9932".parse().unwrap());
        let url = url::Url::parse(&url).unwrap();
        assert!(url.path().ends_with("/9932.T"));
        let params: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(params["range"], "5d");
        assert_eq!(params["interval"], "1d");
        assert_eq!(params["events"], "split");
    }

    #[tokio::test]
    async fn apply_close_price_propagates_database_failure() {
        let pool = crate::db::connect_pool_lazy("postgresql:///test_db", 1).unwrap();
        let price = super::parse_chart_close(
            &self::chart_body(&[(self::T20240116, Some(1010.0))]),
            self::MAX,
        )
        .unwrap();
        let result = super::apply_close_price(&pool, &"9932".parse().unwrap(), &price).await;
        assert!(matches!(result, Err(ApiError::Database(_))));
    }

    #[test]
    fn chart_uses_latest_valid_split_by_jst_date() {
        let events = serde_json::json!({"splits": {
            "a": {"date": self::T20240118 - 9 * 3600, "numerator": 1.0, "denominator": 3.0},
            "b": {"date": self::T20240116, "numerator": 5, "denominator": 1},
            "c": {"date": self::T20240119, "numerator": 0, "denominator": 1}
        }});
        assert_eq!(
            super::latest_split(&events),
            Some(StockSplit {
                date: time::macros::date!(2024 - 01 - 18),
                numerator: dec!(1),
                denominator: dec!(3),
            })
        );
    }

    #[test]
    fn chart_keeps_close_when_split_is_missing_or_invalid() {
        let mut body: serde_json::Value =
            serde_json::from_str(&self::chart_body(&[(self::T20240116, Some(1010.0))])).unwrap();
        let expected = super::parse_chart_close(&body.to_string(), self::MAX).unwrap();
        assert_eq!(expected.close, dec!(1010));
        assert_eq!(expected.split, None);
        for splits in [
            serde_json::json!({}),
            serde_json::json!([]),
            serde_json::json!({"a": {"date": self::T20240116, "numerator": 5}}),
            serde_json::json!({"a": {"date": self::T20240116, "numerator": -1, "denominator": 2}}),
            serde_json::json!({"a": {"date": self::T20240116, "numerator": 1, "denominator": 0}}),
            serde_json::json!({"a": {"date": self::T20240116, "numerator": -1, "denominator": -2}}),
            serde_json::json!({"a": {"date": "不明", "numerator": 5, "denominator": 1}}),
        ] {
            body["chart"]["result"][0]["events"] = serde_json::json!({"splits": splits});
            assert_eq!(
                super::parse_chart_close(&body.to_string(), self::MAX).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn test_parse_chart_close_uses_last_finalized_close() {
        // max_as_of 以内の末尾バー（引け後の当日バー）は採用する
        let price = parse_chart_close(
            &chart_body(&[
                (T20240116, Some(3000.0)),
                (T20240117, Some(3100.5)),
                (T20240118, Some(3200.25)),
                (T20240119, Some(3300.0)),
            ]),
            MAX,
        )
        .expect("parse");

        assert_eq!(price.close, dec!(3300.0));
        assert_eq!(price.prev_close, Some(dec!(3200.25)));
        // JST のバー日付で基準日を記録する
        assert_eq!(
            price.as_of,
            Date::from_calendar_date(2024, time::Month::try_from(1).unwrap(), 19).unwrap()
        );
    }

    #[test]
    fn test_parse_chart_close_drops_provisional_last_bar() {
        // 場中の当日バーは max_as_of より後の日付なので採用しない
        let price = parse_chart_close(
            &chart_body(&[
                (T20240116, Some(3000.0)),
                (T20240117, Some(3100.5)),
                (T20240118, Some(3200.25)),
            ]),
            Date::from_calendar_date(2024, time::Month::try_from(1).unwrap(), 17).unwrap(),
        )
        .expect("parse");

        assert_eq!(price.close, dec!(3100.5));
        assert_eq!(
            price.as_of,
            Date::from_calendar_date(2024, time::Month::try_from(1).unwrap(), 17).unwrap()
        );
        assert_eq!(price.prev_close, Some(dec!(3000.0)));
    }

    #[test]
    fn test_parse_chart_close_skips_null_close_bars() {
        // 立会中など末尾バーの終値が null の場合、その前の確定バーを使う
        let price = parse_chart_close(
            &chart_body(&[
                (T20240116, Some(3000.0)),
                (T20240117, Some(3100.5)),
                (T20240118, None),
            ]),
            MAX,
        )
        .expect("parse");

        assert_eq!(price.close, dec!(3100.5));
        assert_eq!(
            price.as_of,
            Date::from_calendar_date(2024, time::Month::try_from(1).unwrap(), 17).unwrap()
        );
        assert_eq!(price.prev_close, Some(dec!(3000.0)));
    }

    #[test]
    fn test_parse_chart_close_rejects_non_positive_latest_price() {
        for close in [0.0, -1.0, 0.001] {
            let body = chart_body(&[(T20240116, Some(105.0)), (T20240117, Some(close))]);
            assert!(super::parse_chart_close(&body, MAX).is_err(), "{close}");
        }
    }

    #[test]
    fn test_parse_chart_close_does_not_bridge_missing_previous_close() {
        for previous in [None, Some(0.0), Some(-1.0), Some(0.001)] {
            let body = chart_body(&[
                (T20240116, Some(100.0)),
                (T20240117, previous),
                (T20240118, Some(110.0)),
            ]);
            let price = super::parse_chart_close(&body, MAX).expect("parse");
            assert_eq!(price.close, dec!(110));
            assert_eq!(price.prev_close, None, "{previous:?}");
        }
    }

    #[test]
    fn test_parse_chart_close_ignores_bars_after_max_as_of() {
        // 場中に当日の暫定バーが返ってきても、確定済み(max_as_of 以前)の最後のバーを採る
        let price = parse_chart_close(
            &chart_body(&[
                (T20240116, Some(3000.0)),
                (T20240117, Some(3100.5)),
                (T20240118, Some(3200.25)),
                (T20240119, Some(3300.0)),
            ]),
            Date::from_calendar_date(2024, time::Month::try_from(1).unwrap(), 17).unwrap(),
        )
        .expect("parse");

        assert_eq!(price.close, dec!(3100.5));
        assert_eq!(
            price.as_of,
            Date::from_calendar_date(2024, time::Month::try_from(1).unwrap(), 17).unwrap()
        );
        assert_eq!(price.prev_close, Some(dec!(3000.0)));
    }

    #[test]
    fn test_parse_chart_close_single_bar_has_no_prev_close() {
        // バーが1本だけ残るため前日終値は取れない
        let price =
            parse_chart_close(&chart_body(&[(T20240116, Some(3000.0))]), MAX).expect("parse");

        assert_eq!(price.close, dec!(3000));
        assert_eq!(price.prev_close, None);
    }

    #[test]
    fn test_parse_chart_close_rounds_float_error() {
        let price = parse_chart_close(
            &chart_body(&[
                (T20240116, Some(1500.2500000000002)),
                (T20240117, Some(2896.4999961853027)),
                (T20240118, Some(716.5999755859375)),
            ]),
            MAX,
        )
        .expect("parse");

        assert_eq!(price.close, dec!(716.6));
        assert_eq!(price.prev_close, Some(dec!(2896.5)));
    }

    #[test]
    fn test_parse_chart_close_errors() {
        // チャート API 側のエラー応答
        assert!(
            parse_chart_close(
                r#"{"chart":{"result":null,"error":{"code":"Not Found"}}}"#,
                MAX
            )
            .is_err()
        );
        // result 空・timestamp 欠落・close 欠落・全バー null・
        // 全バーが max_as_of より後のいずれもエラー
        assert!(parse_chart_close(r#"{"chart":{"result":[],"error":null}}"#, MAX).is_err());
        assert!(parse_chart_close(&chart_body(&[]), MAX).is_err());
        assert!(parse_chart_close(&chart_body(&[(T20240116, None)]), MAX).is_err());
        assert!(
            parse_chart_close(
                &chart_body(&[(T20240118, Some(3200.25))]),
                Date::from_calendar_date(2024, time::Month::try_from(1).unwrap(), 17).unwrap(),
            )
            .is_err()
        );
        // JSON として不正
        assert!(parse_chart_close("not json", MAX).is_err());
    }

    #[test]
    fn test_chart_request_headers_send_user_agent() {
        let user_agent = CHART_REQUEST_HEADERS
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("user-agent"))
            .map(|(_, value)| *value);

        assert!(user_agent.is_some_and(|value| !value.is_empty()));
    }

    #[test]
    fn test_chart_status_error_classifies_429_as_rate_limited() {
        assert!(matches!(
            chart_status_error(429, "ignored".to_string()),
            ApiError::Upstream(UpstreamError::RateLimited)
        ));

        match chart_status_error(503, "bad".to_string()) {
            ApiError::Upstream(UpstreamError::Http { status, body }) => {
                assert_eq!(status, 503);
                assert_eq!(body, "bad");
            }
            other => panic!("expected Http error, got {other}"),
        }
    }

    #[test]
    fn test_latest_close_date() {
        // JST の日時を渡す（内部で UTC に直して評価する）
        let jst = |y: i32, m: u32, d: u32, h: u32, mi: u32| {
            let utc = Date::from_calendar_date(
                y,
                time::Month::try_from(u8::try_from(m).unwrap()).unwrap(),
                u8::try_from(d).unwrap(),
            )
            .unwrap()
            .with_hms(u8::try_from(h).unwrap(), u8::try_from(mi).unwrap(), 0)
            .unwrap()
                - time::Duration::hours(9);
            latest_close_date(utc.assume_utc())
        };
        let date = |y: i32, m: u32, d: u32| {
            Date::from_calendar_date(
                y,
                time::Month::try_from(u8::try_from(m).unwrap()).unwrap(),
                u8::try_from(d).unwrap(),
            )
            .unwrap()
        };

        // 取引日の 16:00 までは直前の取引日、16:00 以降は当日が確定する
        assert_eq!(jst(2026, 10, 26, 8, 59), date(2026, 10, 23));
        assert_eq!(jst(2026, 10, 26, 9, 0), date(2026, 10, 23));
        assert_eq!(jst(2026, 10, 26, 15, 29), date(2026, 10, 23));
        assert_eq!(jst(2026, 10, 26, 15, 59), date(2026, 10, 23));
        assert_eq!(jst(2026, 10, 26, 16, 0), date(2026, 10, 26));
        assert_eq!(jst(2026, 10, 26, 22, 0), date(2026, 10, 26));
        assert_eq!(jst(2026, 10, 27, 8, 59), date(2026, 10, 26));
        assert_eq!(jst(2026, 10, 30, 15, 59), date(2026, 10, 29));
        assert_eq!(jst(2026, 10, 30, 16, 0), date(2026, 10, 30));

        // 土日は直前の金曜
        assert_eq!(jst(2026, 10, 31, 12, 0), date(2026, 10, 30));
        assert_eq!(jst(2026, 11, 1, 12, 0), date(2026, 10, 30));

        // 日付をまたぐ UTC 時刻でも JST で判定する
        let utc = |y: i32, m: u32, d: u32, h: u32, mi: u32| {
            Date::from_calendar_date(
                y,
                time::Month::try_from(u8::try_from(m).unwrap()).unwrap(),
                u8::try_from(d).unwrap(),
            )
            .unwrap()
            .with_hms(u8::try_from(h).unwrap(), u8::try_from(mi).unwrap(), 0)
            .unwrap()
            .assume_utc()
        };
        assert_eq!(
            latest_close_date(utc(2026, 10, 25, 15, 0)),
            date(2026, 10, 23)
        );
        assert_eq!(
            latest_close_date(utc(2026, 10, 26, 6, 59)),
            date(2026, 10, 23)
        );
        assert_eq!(
            latest_close_date(utc(2026, 10, 26, 7, 0)),
            date(2026, 10, 26)
        );
    }

    #[test]
    #[expect(
        clippy::cast_precision_loss,
        reason = "テストの時刻を JS と同じ f64 のエポックミリ秒で渡す。2^53 未満なので値は変わらない"
    )]
    fn test_should_refresh_at_runs_every_five_minutes() {
        let ms = |h: u32, m: u32, s: u32| {
            Date::from_calendar_date(2026, time::Month::try_from(10).unwrap(), 14)
                .unwrap()
                .with_hms(
                    u8::try_from(h).unwrap(),
                    u8::try_from(m).unwrap(),
                    u8::try_from(s).unwrap(),
                )
                .unwrap()
                .assume_utc()
                .unix_timestamp_nanos() as f64
                / 1_000_000.0
        };
        assert!(should_refresh_at(ms(0, 0, 0)));
        assert!(should_refresh_at(ms(15, 5, 0)));
        assert!(should_refresh_at(ms(23, 55, 0)));
        assert!(!should_refresh_at(ms(0, 1, 0)));
        assert!(!should_refresh_at(ms(12, 59, 0)));
        // 予定時刻の秒・ミリ秒がずれていても分で判定する
        assert!(!should_refresh_at(ms(10, 4, 59)));
        assert!(should_refresh_at(ms(10, 5, 30)));
    }

    #[test]
    fn test_should_refresh_at_boundary_floats() {
        // 範囲外の f64 は飽和する。NaN は 0（epoch）に飽和し、分 0 のため true になる
        assert!(should_refresh_at(f64::NAN));
        assert!(!should_refresh_at(f64::INFINITY));
        assert!(!should_refresh_at(f64::NEG_INFINITY));
        assert!(!should_refresh_at(-1.0));
    }
}
