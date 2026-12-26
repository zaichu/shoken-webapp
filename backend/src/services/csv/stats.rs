use crate::db::{Bind, Db};
use crate::errors::ApiError;
use shared::csv_kind_stats::{CsvKind, CsvKindStat, CsvKindStatsResponse};
use shared::value::UserId;
use time::{Date, OffsetDateTime};

// 残高の基準日は共有価格の採用で変わるため、一覧と同じビューを使う。
const STATS_SQL: &str = "SELECT agg.kind, agg.count, agg.max_created_at, agg.date_from, agg.date_to, h.last_imported_at \
    FROM ( \
        SELECT 'assetbalance' AS kind, 0 AS ord, COUNT(*) AS count, MAX(created_at) AS max_created_at, \
               MIN(price_as_of) AS date_from, MAX(price_as_of) AS date_to \
        FROM asset_balances_view WHERE user_id = $1 \
        UNION ALL \
        SELECT 'fundbalance', 1, COUNT(*), MAX(created_at), MIN(confirmed_price_as_of), MAX(confirmed_price_as_of) \
        FROM fund_balances_view WHERE user_id = $1 \
        UNION ALL \
        SELECT 'dividend', 2, COUNT(*), MAX(created_at), MIN(settlement_date), MAX(settlement_date) \
        FROM dividends WHERE user_id = $1 \
        UNION ALL \
        SELECT 'domesticstock', 3, COUNT(*), MAX(created_at), MIN(trade_date), MAX(trade_date) \
        FROM domestic_stocks WHERE user_id = $1 \
        UNION ALL \
        SELECT 'mutualfund', 4, COUNT(*), MAX(created_at), MIN(trade_date), MAX(trade_date) \
        FROM mutualfunds WHERE user_id = $1 \
    ) AS agg \
    LEFT JOIN csv_import_history h ON h.user_id = $1 AND h.kind = agg.kind \
    ORDER BY agg.ord";

/// 種類ごとの表示名。並びは `STATS_SQL` の `ORDER BY ord` と同じにする
const KIND_LABELS: [(CsvKind, &str); 5] = [
    (CsvKind::AssetBalance, "資産管理(国内株式)"),
    (CsvKind::FundBalance, "資産管理(投資信託)"),
    (CsvKind::Dividend, "取引明細(配当金)"),
    (CsvKind::DomesticStock, "取引明細(国内株式)"),
    (CsvKind::MutualFund, "取引明細(投資信託)"),
];

struct CsvKindStatRow {
    kind: String,
    count: i64,
    date_from: Option<Date>,
    date_to: Option<Date>,
    max_created_at: Option<OffsetDateTime>,
    last_imported_at: Option<OffsetDateTime>,
}

impl crate::db::FromRow for CsvKindStatRow {
    fn from_row(row: &crate::db::Row) -> Result<Self, crate::db::DbError> {
        Ok(Self {
            kind: row.try_get("kind")?,
            count: row.try_get("count")?,
            date_from: row.try_get("date_from")?,
            date_to: row.try_get("date_to")?,
            max_created_at: row.try_get("max_created_at")?,
            last_imported_at: row.try_get("last_imported_at")?,
        })
    }
}

/// 履歴があれば履歴を優先し、なければ直近の作成日時を使う。
/// 件数0(未取込・全削除後)は履歴が残っていても日時なしにする
fn resolve_latest(
    count: i64,
    max_created_at: Option<OffsetDateTime>,
    last_imported_at: Option<OffsetDateTime>,
) -> Option<String> {
    if count == 0 {
        return None;
    }
    last_imported_at.or(max_created_at).map(|timestamp| {
        timestamp
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default()
    })
}

pub async fn collect_csv_kind_stats(
    pool: &Db,
    user_id: UserId,
) -> Result<CsvKindStatsResponse, ApiError> {
    let rows = crate::db::query(STATS_SQL, vec![Bind::from(user_id)])
        .fetch_all_with_user::<CsvKindStatRow>(pool, user_id)
        .await?;
    let labels: std::collections::HashMap<&str, &str> = KIND_LABELS
        .into_iter()
        .map(|(kind, label)| (kind.key(), label))
        .collect();
    let kinds = rows
        .into_iter()
        .map(|row| CsvKindStat {
            label: labels
                .get(row.kind.as_str())
                .copied()
                .unwrap_or_default()
                .to_string(),
            kind: row.kind,
            date_from: row.date_from.map(|date| date.to_string()),
            date_to: row.date_to.map(|date| date.to_string()),
            latest_imported_at: resolve_latest(row.count, row.max_created_at, row.last_imported_at),
            count: row.count,
        })
        .collect();
    Ok(CsvKindStatsResponse { kinds })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timestamp(value: &str) -> OffsetDateTime {
        OffsetDateTime::parse(value, &time::format_description::well_known::Rfc3339).unwrap()
    }

    #[test]
    fn history_takes_precedence_over_max_created_at() {
        let latest = resolve_latest(
            2,
            Some(timestamp("2026-10-24T02:15:00Z")),
            Some(timestamp("2026-10-27T04:30:00Z")),
        );
        assert_eq!(latest.as_deref(), Some("2026-10-27T04:30:00Z"));
    }

    #[test]
    fn falls_back_to_max_created_at_without_history() {
        let latest = resolve_latest(2, Some(timestamp("2026-10-24T02:15:00Z")), None);
        assert_eq!(latest.as_deref(), Some("2026-10-24T02:15:00Z"));
    }

    #[test]
    fn zero_count_hides_timestamp_despite_history() {
        let latest = resolve_latest(0, None, Some(timestamp("2026-10-24T02:15:00Z")));
        assert_eq!(latest, None);
    }

    #[test]
    fn zero_count_without_history_has_no_timestamp() {
        assert_eq!(resolve_latest(0, None, None), None);
    }

    #[test]
    fn csv_kind_stats_queries_all_five_tables() {
        let expected = [
            ("assetbalance", "asset_balances"),
            ("fundbalance", "fund_balances"),
            ("dividend", "dividends"),
            ("domesticstock", "domestic_stocks"),
            ("mutualfund", "mutualfunds"),
        ];
        let mut last = 0;
        for (kind, table) in expected {
            let pos = STATS_SQL.find(&format!("'{kind}'")).unwrap();
            assert!(pos >= last);
            assert!(STATS_SQL.contains(table));
            last = pos;
        }
        assert_eq!(KIND_LABELS.len(), expected.len());
        for ((kind, _), (key, _)) in KIND_LABELS.iter().zip(expected) {
            assert_eq!(kind.key(), key);
        }
    }
}
