//! 行と最新取得のファイル取り込み。
//! どちらも同じ preview → import の API に流す。
//! 画面の保存操作を通らないため、安全装置の判定と件数激減の確認はここで行う

use super::{CsvKind, CsvKindExt, CsvSyncStore, KindStatus, ReceivedCsv, SkipReason, guard};
use crate::api::ApiClient;
use crate::api::dto::{CsvPreviewResponse, CsvUploadResponse, PaginatedSearchResponse};
use crate::features::receipts::ReceiptsTab;
use crate::support::csv_flow;
use crate::support::csv_flow::CsvChunking;
use crate::ui::labels;
use leptos::prelude::*;

#[cfg(test)]
mod tests;

/// 種類ごとの取り込み経路。パス・分割・保存方式は既存の CSV 管理の定義そのまま
struct ImportPlan {
    preview_path: &'static str,
    import_path: &'static str,
    /// 全件置換の対象だけ、激減判定のため保存済み件数を取る一覧 API
    count_path: Option<&'static str>,
    chunking: CsvChunking,
    /// 全件置換か(行エラー時の中止・激減確認の対象)。明細は追加なので対象外
    replace: bool,
    /// 取り込み後に再取得する取引明細タブ
    receipts_tab: Option<ReceiptsTab>,
}

const fn plan_of(kind: CsvKind) -> ImportPlan {
    let def = super::def(kind);
    ImportPlan {
        preview_path: def.preview_path,
        import_path: def.import_path,
        count_path: def.count_path,
        chunking: def.chunking,
        replace: def.replace,
        receipts_tab: def.receipts_tab,
    }
}

/// 取り込み後に再取得する明細タブ(保有残高は別の一覧を持つので None)
pub(crate) const fn receipts_tab_of(kind: CsvKind) -> Option<ReceiptsTab> {
    plan_of(kind).receipts_tab
}

/// 種類ごとの取り込み結果
enum Outcome {
    Imported(CsvUploadResponse),
    CancelledAfterWrite,
    Skipped(SkipReason),
    Failed(String),
    /// 件数激減の確認に移す(検証を通った行数と保存済み件数)
    NeedsConfirm {
        new_rows: usize,
        saved_rows: usize,
    },
    /// 応答待ちの間に実行・セッションが変わった。状態に何も書かず終わる
    Stale,
}

/// 激減の確認待ち。回答あれば残りを続ける
pub(crate) struct PendingImport {
    pub(crate) csv: ReceivedCsv,
    /// 確認の材料になった新しい行数(検証の有効行)と保存済み件数
    pub(crate) new_rows: usize,
    pub(crate) saved_rows: usize,
    pub(crate) rest: Vec<ReceivedCsv>,
    pub(crate) epoch: u64,
    pub(crate) generation: crate::session::Generation,
}

/// 受け取った全件を種類順に処理する。確認待ちになったら pending に残して止まる
pub(crate) async fn process(
    store: CsvSyncStore,
    epoch: u64,
    generation: crate::session::Generation,
    csvs: Vec<ReceivedCsv>,
    confirmed: Option<CsvKind>,
) {
    for (index, csv) in csvs.iter().enumerate() {
        if !store.alive(epoch, generation) {
            return;
        }
        store.set_kind(csv.kind, KindStatus::Importing);
        let outcome = import_csv(store, epoch, generation, csv, confirmed == Some(csv.kind)).await;
        // 応答待ちの間に実行・セッションが変わっていれば旧側の結果は何も書かない
        if !store.alive(epoch, generation) {
            if matches!(outcome, Outcome::Imported(_) | Outcome::CancelledAfterWrite) {
                store.import_finished_after_cancel(epoch, generation, csv.kind);
            }
            return;
        }
        match outcome {
            Outcome::Imported(result) => {
                store.state.update(|state| {
                    state.set_kind(
                        csv.kind,
                        KindStatus::Imported {
                            result,
                            fetched_at: csv.fetched_at.clone(),
                        },
                    );
                    state.import.imported.push(csv.kind);
                });
            }
            Outcome::Skipped(reason) => {
                store.set_kind(csv.kind, KindStatus::Skipped { reason });
            }
            Outcome::Failed(message) => {
                store.set_kind(csv.kind, KindStatus::Failed { reason: message });
            }
            Outcome::NeedsConfirm {
                new_rows,
                saved_rows,
            } => {
                store.hold_confirm(PendingImport {
                    csv: csv.clone(),
                    new_rows,
                    saved_rows,
                    rest: csvs[index + 1..].to_vec(),
                    epoch,
                    generation,
                });
                return;
            }
            Outcome::CancelledAfterWrite | Outcome::Stale => return,
        }
    }
    if store.alive(epoch, generation) {
        store.finish_import();
    }
}

/// 安全装置 → 検証(preview) → 取り込み(import)。
/// confirmed は激減確認「はい」のあとの再実行で、件数判定を飛ばす。
/// 応答待ちの間に実行やセッションが切り替わると Stale を返し、変更系の
/// upload は送らない(旧ユーザーの CSV が新しいセッションで投げられないように)
async fn import_csv(
    store: CsvSyncStore,
    epoch: u64,
    generation: crate::session::Generation,
    csv: &ReceivedCsv,
    confirmed: bool,
) -> Outcome {
    let Some(file) = csv_to_file(csv) else {
        return Outcome::Failed(labels::CSV_SYNC_FILE_FAILED.to_string());
    };
    import_with_file(
        store,
        epoch,
        generation,
        csv.kind,
        &file,
        &csv.content,
        confirmed,
    )
    .await
}

/// ファイル選択からの中身を同じ安全装置に通す本体。拡張機能の取り込みと共有する
async fn import_with_file(
    store: CsvSyncStore,
    epoch: u64,
    generation: crate::session::Generation,
    kind: CsvKind,
    file: &web_sys::File,
    content: &str,
    confirmed: bool,
) -> Outcome {
    let reason = guard::inspect(kind, content);
    if let Some(reason) = reason
        && reason == SkipReason::Columns
    {
        return Outcome::Failed(columns_failure_reason(kind, content));
    } else if let Some(reason) = reason {
        return Outcome::Skipped(reason);
    }
    let plan = plan_of(kind);
    let alive = || store.alive(epoch, generation);
    let preview: CsvPreviewResponse =
        match csv_flow::preview_csv(plan.preview_path, file, plan.chunking, alive).await {
            Ok(preview) => preview,
            Err(error) => return Outcome::Failed(error.message()),
        };
    if !alive() {
        return Outcome::Stale;
    }
    if preview.valid_rows == 0 {
        return Outcome::Skipped(SkipReason::NoValidRows);
    }
    // 全件置換は行エラーのあるファイルで上書きすると保存済み分が消えるため中止する
    if plan.replace && !preview.errors.is_empty() {
        return Outcome::Skipped(SkipReason::RowErrors);
    }
    if plan.replace && !confirmed {
        let Some(count_path) = plan.count_path else {
            return Outcome::Skipped(SkipReason::CountUnknown);
        };
        match saved_total(count_path).await {
            Ok(saved) if guard::is_plunge(preview.valid_rows, saved) => {
                return Outcome::NeedsConfirm {
                    new_rows: preview.valid_rows,
                    saved_rows: saved,
                };
            }
            Ok(_) => {}
            Err(_) => return Outcome::Skipped(SkipReason::CountUnknown),
        }
        if !alive() {
            return Outcome::Stale;
        }
    }
    let wrote_chunk = std::cell::Cell::new(false);
    match csv_flow::upload_csv_while_with_progress(
        plan.import_path,
        file,
        plan.chunking,
        alive,
        || wrote_chunk.set(true),
    )
    .await
    {
        Ok(result) => Outcome::Imported(result),
        Err(error) => {
            let uncertain = error.is_retryable() || error == crate::api::ApiError::Parse;
            if !alive() {
                return if wrote_chunk.get() || uncertain {
                    Outcome::CancelledAfterWrite
                } else {
                    Outcome::Stale
                };
            }
            if uncertain {
                store.refresh_lists(&[kind]);
                store.state.update(|state| state.finished = true);
            }
            Outcome::Failed(error.message())
        }
    }
}

/// 受け取った本文を multipart 送信できる File にする。
/// 拡張子ガードに合わせて名前は必ず .csv を付ける
fn csv_to_file(csv: &ReceivedCsv) -> Option<web_sys::File> {
    web_sys::window()?;
    let array = js_sys::Uint8Array::from(csv.content.as_bytes());
    let parts = js_sys::Array::of1(&array);
    web_sys::File::new_with_u8_array_sequence(&parts, &file_name(csv.kind)).ok()
}

fn file_name(kind: CsvKind) -> String {
    format!("sync-{}.csv", kind.request_value())
}

/// 中身はそのままに名前だけ .csv 付きの File にする。失敗時は元の File を返す
pub(crate) fn with_csv_extension(file: &web_sys::File) -> web_sys::File {
    let name = csv_flow::ensure_csv_filename(&file.name());
    if name == file.name() {
        return file.clone();
    }
    let parts = js_sys::Array::of1(file);
    web_sys::File::new_with_blob_sequence(&parts, &name).unwrap_or_else(|_| file.clone())
}

/// 必須列なしの失敗理由。渡されたファイルの切り分けに使うため先頭行も添える
pub(crate) fn columns_failure_reason(kind: CsvKind, content: &str) -> String {
    labels::csv_columns_failure(
        format_hint(kind),
        guard::first_line_snippet(content).as_deref(),
    )
}

/// 形式が合わないときに理由へ添える対応形式。成功前の案内には出さない
const fn format_hint(kind: CsvKind) -> &'static str {
    super::def(kind).format
}

/// 行で選んだ1件を同じ安全装置で取り込む。結果はその種類の状態に残す
pub(crate) async fn import_single_file(
    store: CsvSyncStore,
    epoch: u64,
    generation: crate::session::Generation,
    kind: CsvKind,
    file: web_sys::File,
) {
    let fetched_at = js_sys::Date::new_0()
        .to_iso_string()
        .as_string()
        .unwrap_or_default();
    let content = read_file_text(&file).await.unwrap_or_default();
    if !store.alive(epoch, generation) {
        return;
    }
    store.set_kind(kind, KindStatus::Importing);
    let outcome = import_with_file(store, epoch, generation, kind, &file, &content, false).await;
    if !store.alive(epoch, generation) {
        if matches!(outcome, Outcome::Imported(_) | Outcome::CancelledAfterWrite) {
            store.import_finished_after_cancel(epoch, generation, kind);
        }
        return;
    }
    match outcome {
        Outcome::Imported(result) => {
            store.state.update(|state| {
                state.set_kind(kind, KindStatus::Imported { result, fetched_at });
                state.import.imported.push(kind);
            });
            store.finish_import();
        }
        Outcome::Skipped(reason) => {
            store.set_kind(kind, KindStatus::Skipped { reason });
            store.state.update(|state| state.running = false);
        }
        Outcome::Failed(message) => {
            store.set_kind(kind, KindStatus::Failed { reason: message });
            store.state.update(|state| state.running = false);
        }
        Outcome::NeedsConfirm {
            new_rows,
            saved_rows,
        } => {
            // 実行中は回答まで維持し、answer_confirm → process → finish_import で下ろす
            store.hold_confirm(PendingImport {
                csv: ReceivedCsv {
                    kind,
                    content,
                    fetched_at,
                },
                new_rows,
                saved_rows,
                rest: Vec::new(),
                epoch,
                generation,
            });
        }
        Outcome::CancelledAfterWrite | Outcome::Stale => {}
    }
}

async fn read_file_text(file: &web_sys::File) -> Result<String, crate::api::ApiError> {
    let buf = wasm_bindgen_futures::JsFuture::from(file.array_buffer())
        .await
        .map_err(|_| crate::api::ApiError::Network)?;
    let bytes = js_sys::Uint8Array::new(&buf).to_vec();
    Ok(crate::support::csv_flow::decode_csv_bytes(&bytes).into_owned())
}

/// 激減判定のための保存済み件数。一覧 API の total を1行だけ取る
async fn saved_total(path: &'static str) -> Result<usize, crate::api::ApiError> {
    let response: PaginatedSearchResponse<serde_json::Value, serde_json::Value> =
        ApiClient::read_client()
            .get_json(
                path,
                &[
                    ("page", "1"),
                    ("per_page", "1"),
                    ("include_summary", "false"),
                ],
            )
            .await?;
    Ok(usize::try_from(response.total.max(0)).unwrap_or(usize::MAX))
}
