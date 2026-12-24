use crate::api::dto::{CsvPreviewResponse, CsvUploadResponse};
use crate::api::{ApiClient, ApiError};
use crate::session::Generation;
use rust_decimal::prelude::ToPrimitive;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CsvTabState {
    pub error: Option<String>,
    pub deleting: bool,
    pub show_delete_confirm: bool,
}

impl CsvTabState {
    pub fn open_delete_confirm(&mut self) {
        self.error = None;
        self.show_delete_confirm = true;
    }

    // 誤起動しないよう確認表示中だけ開始する
    pub fn begin_delete(&mut self) -> bool {
        if self.deleting || !self.show_delete_confirm {
            return false;
        }
        self.show_delete_confirm = false;
        self.error = None;
        self.deleting = true;
        true
    }

    pub fn finish_delete(&mut self, result: Result<(), String>) {
        self.deleting = false;
        match result {
            Ok(()) => {}
            Err(message) => self.error = Some(message),
        }
    }

    pub fn set_delete_result(&mut self, result: Result<(), ApiError>) {
        self.finish_delete(result.map_err(|error| error.message()));
    }
}

/// 世代付きの CSV タブ状態。ログアウト・ユーザー切替で世代が進むと古い値は読まない
pub type CsvSlot = Option<(Generation, CsvTabState)>;

pub fn csv_state(slot: &CsvSlot, generation: Generation) -> Option<&CsvTabState> {
    slot.as_ref()
        .filter(|(cached, _)| *cached == generation)
        .map(|(_, state)| state)
}

pub fn csv_state_mut(slot: &mut CsvSlot, generation: Generation) -> &mut CsvTabState {
    if csv_state(slot, generation).is_none() {
        *slot = Some((generation, CsvTabState::default()));
    }
    match slot {
        Some((_, state)) => state,
        None => unreachable!("csv slot holds the current generation after reset"),
    }
}

pub fn csv_meta(slot: &CsvSlot, generation: Generation) -> CsvTabState {
    csv_state(slot, generation).cloned().unwrap_or_default()
}

fn csv_form_data(file: &web_sys::File) -> Result<web_sys::FormData, ApiError> {
    let form = web_sys::FormData::new().map_err(|_| ApiError::Network)?;
    form.append_with_blob_and_filename("file", file, &ensure_csv_filename(&file.name()))
        .map_err(|_| ApiError::Network)?;
    Ok(form)
}

/// 環境により File の名前が multipart に載らないため backend の拡張子ガードに合わせて名前を明示する
pub(crate) fn ensure_csv_filename(original: &str) -> String {
    if original.to_lowercase().ends_with(".csv") {
        original.to_string()
    } else {
        format!("{original}.csv")
    }
}

fn chunk_form_data(chunk: &web_sys::Blob, filename: &str) -> Result<web_sys::FormData, ApiError> {
    let form = web_sys::FormData::new().map_err(|_| ApiError::Network)?;
    form.append_with_blob_and_filename("file", chunk, filename)
        .map_err(|_| ApiError::Network)?;
    Ok(form)
}

/// 1 リクエストあたりのデータ行上限。Workers 無料枠の CPU 10ms/呼び出しに収めるため
/// 余裕を持った値(wrangler dev 実測で parse+transform は約 4µs/行)
const CSV_CHUNK_ROWS: usize = 500;

#[derive(Clone, Copy)]
pub struct CsvChunking {
    /// 各チャンクの先頭に付ける前置行数(前置きスキップ行 + ヘッダ行)
    pub header_lines: usize,
    /// false のとき import は分割しない。
    /// 置換型ドメインは分割すると後続チャンクが前チャンクの行を消すため
    pub import_chunked: bool,
    /// false のとき preview も分割しない。
    /// 区切り行で口座を判定する形式など、前の行の文脈に依存するドメインは
    /// 分割すると 2 チャンク目以降の行で文脈が欠けるため
    pub preview_chunked: bool,
    /// 設定時、先頭10レコード以内でこの文字で始まるフィールドを含む行までを
    /// 前置行とする(backend の header_marker 見出し検出と同じ規則。
    /// 表題行つき形式ではファイルごとに前置行数が変わるため)
    /// 見つからなければ header_lines に倒す(backend が見出しなしエラーを返す)
    pub header_marker: Option<&'static str>,
}

/// CSV バイト列をレコード境界(引用符内の改行を除く)で切る。
/// '"'/'\n' は Shift_JIS(CP932)・UTF-8 のマルチバイト内に出現しないため
/// バイト走査だけで安全に分割できる
pub(crate) fn record_ranges(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start = 0;
    let mut in_quotes = false;
    let mut field_start = true;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' if !in_quotes && field_start => {
                in_quotes = true;
                field_start = false;
            }
            b'"' if in_quotes => {
                if bytes.get(i + 1) == Some(&b'"') {
                    i += 1;
                } else {
                    in_quotes = false;
                }
            }
            b',' if !in_quotes => field_start = true,
            b'\n' if !in_quotes => {
                ranges.push((start, i + 1));
                start = i + 1;
                field_start = true;
            }
            _ if !in_quotes => field_start = false,
            _ => {}
        }
        i += 1;
    }
    if start < bytes.len() {
        ranges.push((start, bytes.len()));
    }
    ranges
}

/// データ行を最大 max_rows ずつの連続レンジに切る。
/// backend は送信単位で同一行の出現回数を数えるため、改行を除いて同じ行は同じチャンクに収める
fn chunk_record_groups<'a>(
    bytes: &[u8],
    data: &'a [(usize, usize)],
    max_rows: usize,
) -> Vec<&'a [(usize, usize)]> {
    use std::collections::HashMap;
    let record = |&(start, end): &(usize, usize)| {
        let row = &bytes[start..end];
        row.strip_suffix(b"\r\n")
            .or_else(|| row.strip_suffix(b"\n"))
            .unwrap_or(row)
    };
    let mut last_index: HashMap<&[u8], usize> = HashMap::new();
    for (i, range) in data.iter().enumerate() {
        last_index.insert(record(range), i);
    }
    let mut groups = Vec::new();
    let mut start = 0;
    while start < data.len() {
        let mut end = (start + max_rows).min(data.len());
        // チャンク内のレコードと同じバイト列が後方に残る限り末尾を伸ばす
        while let Some(last) = data[start..end]
            .iter()
            .map(|range| last_index[record(range)])
            .max()
            .filter(|last| *last >= end)
        {
            end = last + 1;
        }
        groups.push(&data[start..end]);
        start = end;
    }
    groups
}

/// backend の decode_bytes と同じ判定(UTF-8 を試み、失敗時は Shift-JIS)
pub(crate) fn decode_csv_bytes(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return std::borrow::Cow::Borrowed(text);
    }
    std::borrow::Cow::Owned(decode_non_utf8(bytes))
}

/// UTF-8 でない入力の復号。先頭の UTF-8 BOM は取り除いて残りを UTF-8 として置換復号する
fn decode_non_utf8(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF".as_slice()) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    decode_shift_jis(bytes)
}

/// Shift-JIS バイト列の復号。wasm はブラウザの TextDecoder を使う
#[cfg(target_arch = "wasm32")]
fn decode_shift_jis(bytes: &[u8]) -> String {
    web_sys::TextDecoder::new_with_label("shift_jis")
        .and_then(|decoder| decoder.decode_with_u8_array(bytes))
        .unwrap_or_else(|_| String::from_utf8_lossy(bytes).into_owned())
}

/// host の単体テスト用。TextDecoder を使えないため UTF-8 の置換復号に倒す
#[cfg(not(target_arch = "wasm32"))]
fn decode_shift_jis(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// backend の csv パーサーと同じ規則でレコードをフィールドに切る。
/// 先頭が引用符のフィールドは閉じ引用符までが1フィールド("" はエスケープ)で
/// 引用符内のカンマは区切りにしない。引用符は取り除いた内容を返す
pub(crate) fn csv_fields(record: &str) -> Vec<String> {
    let chars: Vec<char> = record.chars().collect();
    let mut fields = Vec::new();
    let mut i = 0;
    while i <= chars.len() {
        if i < chars.len() && chars[i] == '"' {
            i += 1;
            let mut field = String::new();
            while i < chars.len() {
                if chars[i] == '"' {
                    if chars.get(i + 1) == Some(&'"') {
                        field.push('"');
                        i += 2;
                    } else {
                        i += 1;
                        break;
                    }
                } else {
                    field.push(chars[i]);
                    i += 1;
                }
            }
            while i < chars.len() && chars[i] != ',' {
                field.push(chars[i]);
                i += 1;
            }
            fields.push(field);
        } else {
            let start = i;
            while i < chars.len() && chars[i] != ',' {
                i += 1;
            }
            fields.push(chars[start..i].iter().collect());
        }
        if i >= chars.len() {
            break;
        }
        i += 1;
    }
    fields
}

/// 先頭10レコードのうち marker で始まるフィールドを含む最初のレコードまでを
/// 前置行とし、その行数を返す。見つからなければ None
fn detect_preamble_lines(bytes: &[u8], records: &[(usize, usize)], marker: &str) -> Option<usize> {
    records
        .iter()
        .take(10)
        .position(|(start, end)| {
            csv_fields(decode_csv_bytes(&bytes[*start..*end]).as_ref())
                .iter()
                .any(|field| field.trim().starts_with(marker))
        })
        .map(|index| index + 1)
}

/// ファイルを「前置行 + 最大 max_rows レコード」のチャンク Blob 列に切る。
/// 小さいファイルはそのまま 1 要素で返す
async fn split_file_chunks(
    file: &web_sys::File,
    chunking: CsvChunking,
    max_rows: usize,
) -> Result<Vec<web_sys::Blob>, ApiError> {
    let buf = wasm_bindgen_futures::JsFuture::from(file.array_buffer())
        .await
        .map_err(|_| ApiError::Network)?;
    let bytes = js_sys::Uint8Array::new(&buf).to_vec();
    let records = record_ranges(&bytes);
    let header_lines = chunking
        .header_marker
        .and_then(|marker| detect_preamble_lines(&bytes, &records, marker))
        .unwrap_or(chunking.header_lines);
    let header_records = records.len().min(header_lines);
    let data = &records[header_records..];
    if data.len() <= max_rows {
        // 前置行を含めてそのまま送れる
        return file
            .slice_with_f64_and_f64(0.0, file.size())
            .map(|b| vec![b])
            .map_err(|_| ApiError::Network);
    }
    let header_end = records
        .get(header_records.saturating_sub(1))
        .map_or(0.0, |(_, end)| end.to_f64().unwrap_or(f64::MAX));
    let header = file
        .slice_with_f64_and_f64(0.0, header_end)
        .map_err(|_| ApiError::Network)?;
    chunk_record_groups(&bytes, data, max_rows)
        .iter()
        .map(|group| {
            let Some((first, last)) = group.first().zip(group.last()) else {
                return Err(ApiError::Network);
            };
            let data_slice = file
                .slice_with_f64_and_f64(
                    first.0.to_f64().unwrap_or(f64::MAX),
                    last.1.to_f64().unwrap_or(f64::MAX),
                )
                .map_err(|_| ApiError::Network)?;
            let parts = js_sys::Array::new();
            parts.push(&header);
            parts.push(&data_slice);
            web_sys::Blob::new_with_u8_array_sequence(&parts).map_err(|_| ApiError::Network)
        })
        .collect()
}

pub async fn preview_csv<R: serde::de::DeserializeOwned>(
    path: &str,
    file: &web_sys::File,
    chunking: CsvChunking,
    alive: impl Fn() -> bool,
) -> Result<CsvPreviewResponse<R>, ApiError> {
    if !alive() {
        return Err(ApiError::Cancelled);
    }
    if !chunking.preview_chunked {
        return ApiClient::default_client()
            .post_multipart(path, &csv_form_data(file)?)
            .await;
    }
    let chunks = split_file_chunks(file, chunking, CSV_CHUNK_ROWS).await?;
    let client = ApiClient::default_client();
    // backend の拡張子ガードと E2E モックの filename ルックアップが実名を使うため維持する
    let filename = file.name();
    let mut merged = CsvPreviewResponse::<R>::default();
    for chunk in chunks {
        if !alive() {
            return Err(ApiError::Cancelled);
        }
        let mut response: CsvPreviewResponse<R> = client
            .post_multipart(path, &chunk_form_data(&chunk, &filename)?)
            .await?;
        // backend の行番号は「ヘッダ・空行・除外行を除いた処理対象レコードの連番」なので、
        // チャンク内番号に直前までの処理対象数(total_rows)を足すと単発送信と一致する
        for error in &mut response.errors {
            error.row += merged.total_rows;
        }
        merged.total_rows += response.total_rows;
        merged.valid_rows += response.valid_rows;
        merged.errors.append(&mut response.errors);
        merged.rows.append(&mut response.rows);
    }
    Ok(merged)
}

/// upload_csv に継続条件を渡す版。分割待ちの間に条件が切れると、残りの
/// チャンクは送らず Cancelled で中断する(セッション切替後に旧データを
/// 新しい Cookie で送らないためのもの)
pub async fn upload_csv_while_with_progress(
    path: &str,
    file: &web_sys::File,
    chunking: CsvChunking,
    alive: impl Fn() -> bool,
    on_send: impl FnOnce(),
) -> Result<CsvUploadResponse, ApiError> {
    if !alive() {
        return Err(ApiError::Cancelled);
    }
    let client = ApiClient::default_client().with_max_retries(0);
    if !chunking.import_chunked {
        let form = csv_form_data(file)?;
        on_send();
        return client.post_multipart(path, &form).await;
    }
    let chunks = split_file_chunks(file, chunking, CSV_CHUNK_ROWS).await?;
    if !alive() {
        return Err(ApiError::Cancelled);
    }
    let filename = file.name();
    let mut merged = CsvUploadResponse {
        inserted: 0,
        skipped: 0,
        errors: Vec::new(),
    };
    let mut offset = 0usize;
    let mut on_send = Some(on_send);
    for chunk in chunks {
        if !alive() {
            return Err(ApiError::Cancelled);
        }
        let form = chunk_form_data(&chunk, &filename)?;
        if let Some(send) = on_send.take() {
            send();
        }
        let mut response: CsvUploadResponse = client.post_multipart(path, &form).await?;
        for error in &mut response.errors {
            error.row += offset;
        }
        // 行番号は処理対象レコードの連番(= inserted+skipped+errors)
        offset += response.inserted + response.skipped + response.errors.len();
        merged.inserted += response.inserted;
        merged.skipped += response.skipped;
        merged.errors.append(&mut response.errors);
    }
    Ok(merged)
}

pub async fn delete_all(path: &str) -> Result<(), ApiError> {
    ApiClient::default_client()
        .with_max_retries(0)
        .delete_empty(path)
        .await
}

#[cfg(test)]
mod tests;
