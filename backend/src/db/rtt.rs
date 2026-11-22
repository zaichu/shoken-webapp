use std::sync::atomic::{AtomicU64, Ordering};

/// DB 1往復の計測設定。`DB_RTT_SAMPLE_EVERY` で何回に1回出すかを変えられる(既定100、0で停止)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DbRttConfig {
    pub sample_every: u64,
}

impl DbRttConfig {
    pub const DEFAULT_SAMPLE_EVERY: u64 = 100;

    pub const fn new(sample_every: u64) -> Self {
        Self { sample_every }
    }

    fn from_raw(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            None | Some("") => Self::new(Self::DEFAULT_SAMPLE_EVERY),
            Some(v) => Self::new(v.parse().unwrap_or(Self::DEFAULT_SAMPLE_EVERY)),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn from_host_env() -> Self {
        Self::from_raw(std::env::var("DB_RTT_SAMPLE_EVERY").ok().as_deref())
    }

    #[cfg(target_arch = "wasm32")]
    pub fn from_worker_env(env: &worker::Env) -> Self {
        let raw = env.var("DB_RTT_SAMPLE_EVERY").ok().map(|v| v.to_string());
        Self::from_raw(raw.as_deref())
    }
}

static DB_RTT_COUNTER: AtomicU64 = AtomicU64::new(0);

const fn sample_hit(count: u64, sample_every: u64) -> bool {
    sample_every > 0 && count.is_multiple_of(sample_every)
}

fn should_emit_rtt(sample_every: u64) -> bool {
    sample_hit(DB_RTT_COUNTER.fetch_add(1, Ordering::Relaxed), sample_every)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbRttOrigin {
    Fetch,
    Scheduled,
    Unknown,
}

impl DbRttOrigin {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Fetch => "fetch",
            Self::Scheduled => "scheduled",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct DbRttContext {
    origin: DbRttOrigin,
    colo: Option<[u8; 3]>,
}

impl DbRttContext {
    pub(crate) fn new(origin: DbRttOrigin, colo: Option<&str>) -> Self {
        let colo = colo.and_then(|value| {
            let bytes = value.as_bytes();
            (bytes.len() == 3 && bytes.iter().all(u8::is_ascii_alphabetic))
                .then(|| [bytes[0], bytes[1], bytes[2]])
        });
        Self { origin, colo }
    }
}

fn format_db_rtt(statement: &'static str, elapsed_ms: u64, context: DbRttContext) -> String {
    let colo = context.colo.map_or_else(
        || "unknown".to_string(),
        |code| String::from_utf8_lossy(&code).into_owned(),
    );
    format!(
        "db_rtt origin={} colo={colo} statement={statement} elapsed_ms={elapsed_ms}",
        context.origin.as_str()
    )
}

fn emit_db_rtt(statement: &'static str, elapsed_ms: u64, context: DbRttContext) {
    let line = format_db_rtt(statement, elapsed_ms, context);
    #[cfg(target_arch = "wasm32")]
    worker::console_warn!("{line}");
    #[cfg(not(target_arch = "wasm32"))]
    tracing::warn!("{line}");
}

/// 問い合わせ1回の往復時間の計測。wasm では Instant が未対応のため
/// epoch ミリ秒で保持する(CronTimer・BulkTimer と同じ方式)
pub(crate) struct DbTimer {
    #[cfg(not(target_arch = "wasm32"))]
    start: std::time::Instant,
    #[cfg(target_arch = "wasm32")]
    start_ms: u64,
}

impl DbTimer {
    pub(crate) fn start() -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            start: std::time::Instant::now(),
            #[cfg(target_arch = "wasm32")]
            start_ms: worker::Date::now().as_millis(),
        }
    }

    fn elapsed_ms(&self) -> u64 {
        #[cfg(not(target_arch = "wasm32"))]
        return self
            .start
            .elapsed()
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX);
        #[cfg(target_arch = "wasm32")]
        return worker::Date::now()
            .as_millis()
            .saturating_sub(self.start_ms);
    }

    /// 計測の唯一の出口。`Executor` の各実装は問い合わせの前後で
    /// この関数を通すだけで、SQL 本文等を含めず計測する
    pub(crate) fn finish(self, statement: &'static str, sample_every: u64, context: DbRttContext) {
        if !should_emit_rtt(sample_every) {
            return;
        }
        emit_db_rtt(statement, self.elapsed_ms(), context);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn db_rtt_config_from_raw_defaults_and_disables() {
        assert_eq!(
            DbRttConfig::from_raw(None),
            DbRttConfig::new(DbRttConfig::DEFAULT_SAMPLE_EVERY)
        );
        assert_eq!(
            DbRttConfig::from_raw(Some("")),
            DbRttConfig::new(DbRttConfig::DEFAULT_SAMPLE_EVERY)
        );
        assert_eq!(DbRttConfig::from_raw(Some("50")), DbRttConfig::new(50));
        assert_eq!(DbRttConfig::from_raw(Some(" 10 ")), DbRttConfig::new(10));
        assert_eq!(DbRttConfig::from_raw(Some("0")), DbRttConfig::new(0));
        assert_eq!(
            DbRttConfig::from_raw(Some("not-a-number")),
            DbRttConfig::new(DbRttConfig::DEFAULT_SAMPLE_EVERY)
        );
    }

    #[test]
    fn db_rtt_sample_hit_is_periodic_and_zero_disables() {
        assert!(sample_hit(0, 100));
        assert!(!sample_hit(1, 100));
        assert!(!sample_hit(99, 100));
        assert!(sample_hit(100, 100));
        assert!(!sample_hit(0, 0));
        assert!(!sample_hit(100, 0));
    }

    #[test]
    fn db_rtt_format_carries_only_fixed_statement_and_ms() {
        assert_eq!(
            format_db_rtt(
                "SELECT",
                3,
                DbRttContext::new(DbRttOrigin::Fetch, Some("NRT"))
            ),
            "db_rtt origin=fetch colo=NRT statement=SELECT elapsed_ms=3"
        );
        assert_eq!(
            format_db_rtt(
                "app_enter",
                0,
                DbRttContext::new(DbRttOrigin::Scheduled, None)
            ),
            "db_rtt origin=scheduled colo=unknown statement=app_enter elapsed_ms=0"
        );
        assert_eq!(
            DbRttContext::new(DbRttOrigin::Fetch, Some("user input")).colo,
            None
        );
    }
}
