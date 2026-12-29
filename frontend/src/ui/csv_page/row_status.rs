use super::CsvKindRowData;
use crate::features::csv_page::CsvPageKindExt;
use crate::features::csv_sync::{CsvKind, KindStatus};
use crate::ui::format;
use crate::ui::labels;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowState {
    Fetching,
    Importing,
    Confirming,
    Failed,
    Skipped,
    /// 件数を取得できていない
    Unknown,
    /// 一度も取り込んでいない
    Never,
    Fresh,
    Stale,
}

impl RowState {
    pub(super) const fn key(self) -> &'static str {
        match self {
            Self::Fetching => "fetching",
            Self::Importing => "importing",
            Self::Confirming => "confirming",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
            Self::Unknown => "unknown",
            Self::Never => "never",
            Self::Fresh => "fresh",
            Self::Stale => "stale",
        }
    }

    pub(super) const fn text_class(self) -> &'static str {
        match self {
            Self::Fetching | Self::Importing | Self::Confirming => "text-accent-vivid",
            Self::Failed => "text-negative-vivid",
            Self::Skipped | Self::Unknown | Self::Never => "text-text-muted",
            Self::Fresh => "text-positive-vivid",
            Self::Stale => "text-warn-ink",
        }
    }

    /// 状態の塗り丸。取り込みの結果も進行も無い状態には出さない
    pub(super) const fn dot_class(self) -> Option<&'static str> {
        match self {
            Self::Fresh => Some("inline-block h-2.5 w-2.5 shrink-0 rounded-full bg-positive-vivid"),
            Self::Stale => Some("inline-block h-2.5 w-2.5 shrink-0 rounded-full bg-warn-ink"),
            Self::Failed => {
                Some("inline-block h-2.5 w-2.5 shrink-0 rounded-full bg-negative-vivid")
            }
            Self::Fetching | Self::Importing | Self::Confirming => {
                Some("inline-block h-2.5 w-2.5 shrink-0 rounded-full bg-accent-vivid")
            }
            Self::Skipped | Self::Unknown | Self::Never => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CsvRowStatus {
    pub(super) state: RowState,
    pub(super) text: String,
    pub(super) error_detail: Option<String>,
}

impl CsvRowStatus {
    fn new(state: RowState, text: impl Into<String>) -> Self {
        Self {
            state,
            text: text.into(),
            error_detail: None,
        }
    }

    fn row_errors(
        state: RowState,
        text: String,
        errors: &[shared::csv_import::CsvRowError],
    ) -> Self {
        let detail = errors
            .iter()
            .map(|error| labels::csv_row_error(error.row, &error.message))
            .collect::<Vec<_>>()
            .join("\n");
        Self {
            error_detail: Some(detail),
            ..Self::new(state, text)
        }
    }

    /// 進行中と直近の失敗を優先し、無ければ最終取込日時で決める
    pub(super) fn of(row: &CsvKindRowData, today: crate::support::clock::Date) -> Self {
        row.sync_status
            .as_ref()
            .and_then(Self::of_sync)
            .unwrap_or_else(|| Self::of_last_import(row, today))
    }

    fn of_sync(status: &KindStatus) -> Option<Self> {
        Some(match status {
            KindStatus::Fetching => Self::new(RowState::Fetching, labels::CSV_MANAGE_FETCH_RUNNING),
            KindStatus::Importing | KindStatus::Saving => {
                Self::new(RowState::Importing, labels::CSV_STATUS_IMPORTING)
            }
            KindStatus::CheckingSave => {
                Self::new(RowState::Confirming, labels::CSV_STATUS_CHECKING_SAVE)
            }
            KindStatus::Saved { inserted, errors } if errors.is_empty() => {
                Self::new(RowState::Fresh, labels::csv_saved(*inserted))
            }
            KindStatus::Saved { inserted, errors } => Self::row_errors(
                RowState::Failed,
                labels::csv_saved_with_errors(*inserted, errors.len()),
                errors,
            ),
            KindStatus::Interrupted {
                inserted,
                reason: None,
            } => Self::new(RowState::Skipped, labels::csv_save_interrupted(*inserted)),
            KindStatus::Interrupted {
                inserted,
                reason: Some(reason),
            } => Self {
                error_detail: Some(reason.clone()),
                ..Self::new(
                    RowState::Failed,
                    labels::csv_import_interrupted(*inserted, labels::CSV_MANAGE_IMPORT_FAILED),
                )
            },
            KindStatus::Confirming => {
                Self::new(RowState::Confirming, labels::CSV_STATUS_CONFIRMING)
            }
            KindStatus::Rejected { errors } => Self::row_errors(
                RowState::Skipped,
                labels::csv_manage_status_rejected(errors.len()),
                errors,
            ),
            KindStatus::PartialFailure { errors } => Self::row_errors(
                RowState::Failed,
                labels::csv_manage_status_partial_failure(errors.len()),
                errors,
            ),
            KindStatus::Failed { reason } => Self {
                error_detail: Some(reason.clone()),
                ..Self::new(RowState::Failed, labels::CSV_MANAGE_STATUS_FAILED)
            },
            KindStatus::FileReadFailed => Self::new(RowState::Failed, labels::CSV_FILE_READ_FAILED),
            KindStatus::ImportFailed { reason } => Self {
                error_detail: Some(reason.clone()),
                ..Self::new(RowState::Failed, labels::CSV_MANAGE_IMPORT_FAILED)
            },
            KindStatus::Skipped { reason } => Self::new(
                RowState::Skipped,
                labels::csv_manage_status_skipped(reason.label()),
            ),
            KindStatus::Done { .. } | KindStatus::Waiting => return None,
        })
    }

    fn of_last_import(row: &CsvKindRowData, today: crate::support::clock::Date) -> Self {
        match row.latest_imported_at.as_deref() {
            None if row.count.is_none() => Self::new(RowState::Unknown, labels::MISSING),
            Some(at) if let Some(imported) = format::jst_date(at) => Self::dated(
                row.kind,
                format::calendar_days_between(imported, today),
                &format::format_full_jst_date(at),
                &format::format_jst_time(at),
            ),
            _ => Self::new(RowState::Never, labels::CSV_MANAGE_STATUS_NEVER),
        }
    }

    /// 残高は当日だけ新しく、明細は7日以内が新しい
    pub(super) fn dated(kind: CsvKind, days_ago: i64, date: &str, time: &str) -> Self {
        let state = if days_ago <= 0 || kind.is_fresh(days_ago) {
            RowState::Fresh
        } else {
            RowState::Stale
        };
        let text = if days_ago <= 0 {
            labels::csv_manage_status_updated_today(date, time)
        } else {
            labels::csv_manage_status_updated_days_ago(days_ago, date, time)
        };
        Self::new(state, text)
    }
}
