use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CsvKind {
    AssetBalance,
    FundBalance,
    Dividend,
    DomesticStock,
    MutualFund,
}

impl CsvKind {
    pub const ALL: [Self; 5] = [
        Self::AssetBalance,
        Self::FundBalance,
        Self::Dividend,
        Self::DomesticStock,
        Self::MutualFund,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::AssetBalance => "assetbalance",
            Self::FundBalance => "fundbalance",
            Self::Dividend => "dividend",
            Self::DomesticStock => "domesticstock",
            Self::MutualFund => "mutualfund",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "assetbalance" => Some(Self::AssetBalance),
            "fundbalance" => Some(Self::FundBalance),
            "dividend" => Some(Self::Dividend),
            "domesticstock" => Some(Self::DomesticStock),
            "mutualfund" => Some(Self::MutualFund),
            _ => None,
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }
}

/// CSV種類ごとの統計情報
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CsvKindStat {
    /// 種類識別子 (assetbalance, fundbalance, dividend, domesticstock, mutualfund)
    pub kind: String,
    /// 表示名
    pub label: String,
    /// 保存済み件数
    pub count: i64,
    /// 対象期間の開始日（残高は基準日、配当金は入金日、売却明細は約定日）
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "utoipa", schema(format = Date))]
    pub date_from: Option<String>,
    /// 対象期間の終了日（対象日がないときは開始日とともに省略）
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "utoipa", schema(format = Date))]
    pub date_to: Option<String>,
    /// 最終取込日時 (ISO 8601, UTC)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_imported_at: Option<String>,
}

/// CSV種類統計のレスポンス
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CsvKindStatsResponse {
    pub kinds: Vec<CsvKindStat>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_kind_keys_round_trip() {
        let keys = [
            "assetbalance",
            "fundbalance",
            "dividend",
            "domesticstock",
            "mutualfund",
        ];
        for (kind, key) in CsvKind::ALL.into_iter().zip(keys) {
            assert_eq!(kind.key(), key);
            assert_eq!(CsvKind::from_key(key), Some(kind));
        }
        assert_eq!(CsvKind::from_key("unknown"), None);
    }

    #[test]
    fn csv_kind_index_matches_all_order() {
        for (index, kind) in CsvKind::ALL.into_iter().enumerate() {
            assert_eq!(kind.index(), index);
        }
    }

    #[test]
    fn csv_kind_stat_roundtrips() {
        let stat = CsvKindStat {
            kind: "assetbalance".to_string(),
            label: "資産管理(国内株式)".to_string(),
            count: 100,
            date_from: Some("2026-09-30".to_string()),
            date_to: Some("2026-10-23".to_string()),
            latest_imported_at: Some("2026-10-25T12:39:00Z".to_string()),
        };
        let json = serde_json::to_value(&stat).expect("serialize");
        assert_eq!(
            json,
            serde_json::json!({
                "kind": "assetbalance",
                "label": "資産管理(国内株式)",
                "count": 100,
                "date_from": "2026-09-30",
                "date_to": "2026-10-23",
                "latest_imported_at": "2026-10-25T12:39:00Z"
            })
        );
        let parsed: CsvKindStat = serde_json::from_value(json).expect("deserialize");
        assert_eq!(parsed, stat);
    }

    #[test]
    fn csv_kind_stat_roundtrips_without_latest() {
        let stat = CsvKindStat {
            kind: "dividend".to_string(),
            label: "取引明細(配当金)".to_string(),
            count: 0,
            date_from: None,
            date_to: None,
            latest_imported_at: None,
        };
        let json = serde_json::to_value(&stat).expect("serialize");
        assert_eq!(
            json,
            serde_json::json!({
                "kind": "dividend",
                "label": "取引明細(配当金)",
                "count": 0
            })
        );
        let parsed: CsvKindStat = serde_json::from_value(json).expect("deserialize");
        assert_eq!(parsed, stat);
    }

    #[test]
    fn csv_kind_stats_response_roundtrips() {
        let response = CsvKindStatsResponse {
            kinds: vec![
                CsvKindStat {
                    kind: "assetbalance".to_string(),
                    label: "資産管理(国内株式)".to_string(),
                    count: 50,
                    date_from: None,
                    date_to: None,
                    latest_imported_at: Some("2026-10-25T12:39:00Z".to_string()),
                },
                CsvKindStat {
                    kind: "dividend".to_string(),
                    label: "取引明細(配当金)".to_string(),
                    count: 0,
                    date_from: None,
                    date_to: None,
                    latest_imported_at: None,
                },
            ],
        };
        let json = serde_json::to_value(&response).expect("serialize");
        let parsed: CsvKindStatsResponse = serde_json::from_value(json).expect("deserialize");
        assert_eq!(parsed, response);
    }
}
