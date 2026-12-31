use crate::config;
use crate::db::{Db, Tx};
use crate::errors::{ApiError, CsvError};
use crate::models::common::BulkCreateResponse;
use crate::models::csv_import::{CsvPreviewResponse, CsvRowError, CsvUploadResponse};
use crate::services::csv::util::{self, CsvRowView, HeaderIndex, RowNumber};
use crate::services::domain::bulk::RowLimit;
use shared::csv_kind_stats::CsvKind;
use shared::value::UserId;
use std::future::Future;

/// ヘッダー共有索引と StringRecord の行をそのまま保持する CSV テーブル。
/// 行ごとに HashMap<String, String> へ複製しない
pub struct CsvTable {
    index: HeaderIndex,
    records: Vec<csv::StringRecord>,
}

impl CsvTable {
    pub(crate) fn duplicate_header_error<'a>(
        &self,
        columns: impl IntoIterator<Item = &'a str>,
    ) -> Option<CsvRowError> {
        columns
            .into_iter()
            .find(|name| self.index.is_duplicate(name))
            .map(|name| CsvRowError {
                row: 1,
                message: format!("最初の見出しで「{name}」の列が重複しています"),
            })
    }

    /// 共有索引付きの行ビューを先頭から順に返す
    pub fn rows(&self) -> impl Iterator<Item = CsvRowView<'_>> + '_ {
        self.records
            .iter()
            .map(move |record| CsvRowView::new(record, &self.index))
    }
}

#[derive(Clone, Copy)]
pub struct CsvParserConfig {
    pub exclude_row_fn: Option<fn(&CsvRowView<'_>) -> bool>,
    /// この文字で始まる列を持つ最初の行を見出しとする
    pub header_marker: Option<&'static str>,
    /// header_marker で切り捨てた前置きの「■○○口座」見出しを見出し直後に戻すか（保有銘柄のみ）
    pub restore_pre_header_heading: bool,
}

/// 見出し行の自動検出で走査する先頭からの行数
const MAX_HEADER_SCAN_LINES: usize = 10;

pub fn parse_csv_with_config(bytes: &[u8], config: &CsvParserConfig) -> Result<CsvTable, ApiError> {
    if bytes.is_empty() {
        return Err(CsvError::Empty.into());
    }

    let content = util::decode_bytes(bytes);
    check_closed_quotes(&content)?;
    let stripped: std::borrow::Cow<'_, str> = match config.header_marker {
        Some(marker) => match find_header_offset(&content, marker) {
            Some(offset) if config.restore_pre_header_heading => find_pre_header_heading(
                &content[..offset],
            )
            .map_or_else(
                || std::borrow::Cow::Borrowed(&content[offset..]),
                |heading| {
                    std::borrow::Cow::Owned(insert_heading_row(&content[offset..], marker, heading))
                },
            ),
            Some(offset) => std::borrow::Cow::Borrowed(&content[offset..]),
            None => return Err(CsvError::HeaderNotFound(marker).into()),
        },
        None => std::borrow::Cow::Borrowed(&content),
    };
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .from_reader(stripped.as_bytes());

    let headers = reader
        .headers()
        .map_err(|error| CsvError::HeaderRead(error.to_string()))?;
    check_columns(headers.len())?;
    for field in headers {
        check_cell_len(field)?;
    }
    let index = HeaderIndex::new(headers.iter());

    let mut records = Vec::new();
    let mut seen_rows: usize = 0;
    for record in reader.records() {
        let record = record.map_err(|error| CsvError::RowRead(error.to_string()))?;
        seen_rows += 1;
        if seen_rows > config::MAX_CSV_ROWS {
            return Err(CsvError::TooManyRows(config::MAX_CSV_ROWS).into());
        }
        check_columns(record.len())?;
        for field in &record {
            check_cell_len(field)?;
        }

        if is_all_empty_record(&record) {
            continue;
        }

        let view = CsvRowView::new(&record, &index);
        if let Some(exclude_row) = config.exclude_row_fn
            && !view.has_extra_values()
            && exclude_row(&view)
        {
            continue;
        }
        records.push(record);
    }

    Ok(CsvTable { index, records })
}

// csv::Reader は引用符が閉じないまま EOF に達しても残りを1セルとして返す。
fn check_closed_quotes(content: &str) -> Result<(), CsvError> {
    let mut bytes = content.bytes().peekable();
    let mut field_start = true;
    let mut opening = None;
    let mut line = 1;
    while let Some(byte) = bytes.next() {
        if byte == b'\n' || (byte == b'\r' && bytes.peek() != Some(&b'\n')) {
            line += 1;
        }
        if let Some(start) = opening {
            if byte == b'"' && bytes.next_if_eq(&b'"').is_none() {
                // 次の行の開き引用符を、空白が続く場合も閉じ引用符と取り違えない。
                if line != start {
                    while matches!(bytes.peek(), Some(b' ' | b'\t')) {
                        bytes.next();
                    }
                    if !matches!(bytes.peek(), None | Some(b',' | b'\r' | b'\n')) {
                        break;
                    }
                }
                opening = None;
            }
        } else {
            if field_start && byte == b'"' {
                opening = Some(line);
            }
            field_start = matches!(byte, b',' | b'\n' | b'\r');
        }
    }
    if let Some(start) = opening {
        return Err(CsvError::RowRead(format!(
            "{start}行目の引用符が閉じていません"
        )));
    }
    Ok(())
}

fn check_columns(count: usize) -> Result<(), ApiError> {
    if count > config::MAX_CSV_COLUMNS {
        return Err(CsvError::TooManyColumns(config::MAX_CSV_COLUMNS).into());
    }
    Ok(())
}

fn check_cell_len(field: &str) -> Result<(), ApiError> {
    if field.chars().count() > config::MAX_CSV_CELL_CHARS {
        return Err(CsvError::CellTooLong(config::MAX_CSV_CELL_CHARS).into());
    }
    Ok(())
}

/// 先頭 MAX_HEADER_SCAN_LINES 行のうち、marker で始まる列を含む最初の行の開始位置を返す
fn find_header_offset(content: &str, marker: &str) -> Option<usize> {
    let mut offset = 0;
    for line in content.split_inclusive('\n').take(MAX_HEADER_SCAN_LINES) {
        if line_has_column_starting_with(line.trim_end(), marker) {
            return Some(offset);
        }
        offset += line.len();
    }
    None
}

/// 列見出しより前の最初の口座見出しは見出し検出で切り捨てられるため、見出し直後に戻す。
fn find_pre_header_heading(prefix: &str) -> Option<&str> {
    prefix
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .rfind(|line| line.starts_with('■') && line.contains("口座"))
}

/// 切り捨てで失われた口座見出しを見出し行の直後に挿入する。
/// 見出しは銘柄コード列に置く。列順を変えた CSV でも口座見出しとして判定されるため。
fn insert_heading_row(from_header: &str, marker: &str, heading: &str) -> String {
    let (header_line, rest) = from_header
        .split_once('\n')
        .map_or((from_header, ""), |(head, tail)| (head, tail));
    let mut record = csv::StringRecord::new();
    let marker_index = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(header_line.as_bytes())
        .read_record(&mut record)
        .ok()
        .and_then(|read| {
            read.then(|| {
                record
                    .iter()
                    .position(|field| field.trim().starts_with(marker))
            })
            .flatten()
        });
    marker_index.map_or_else(
        || format!("{header_line}\n{heading}\n{rest}"),
        |index| {
            let mut fields = vec![""; record.len()];
            fields[index] = heading;
            format!("{header_line}\n{}\n{rest}", fields.join(","))
        },
    )
}

/// 1行を CSV レコードとして読み、marker で始まる列を含むかを返す
fn line_has_column_starting_with(line: &str, marker: &str) -> bool {
    let mut record = csv::StringRecord::new();
    csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(line.as_bytes())
        .read_record(&mut record)
        .is_ok_and(|read| read && record.iter().any(|field| field.trim().starts_with(marker)))
}

fn is_all_empty_record(record: &csv::StringRecord) -> bool {
    record.iter().all(|value| value.trim().is_empty())
}

pub fn validate_csv_rows<T, F>(table: &CsvTable, transform_row: F) -> (Vec<T>, Vec<CsvRowError>)
where
    F: Fn(&CsvRowView<'_>, RowNumber) -> Result<T, CsvRowError>,
{
    let mut items = Vec::new();
    let mut errors = Vec::new();

    for (index, row) in table.rows().enumerate() {
        let row_num = RowNumber::new(index + 1);
        match row
            .validate_width(row_num)
            .and_then(|()| transform_row(&row, row_num))
        {
            Ok(item) => items.push(item),
            Err(error) => errors.push(error),
        }
    }

    (items, errors)
}

const fn build_preview_response<T>(
    items: Vec<T>,
    errors: Vec<CsvRowError>,
) -> CsvPreviewResponse<T> {
    CsvPreviewResponse {
        total_rows: items.len() + errors.len(),
        valid_rows: items.len(),
        errors,
        rows: items,
    }
}

/// bulk_create 結果と行エラーから CsvUploadResponse を構築
const fn finish_csv_upload(
    result: &BulkCreateResponse,
    errors: Vec<CsvRowError>,
) -> CsvUploadResponse {
    CsvUploadResponse {
        inserted: result.inserted,
        skipped: result.skipped,
        errors,
    }
}

pub fn ensure_full_replace_importable<T>(
    items: &[T],
    errors: &[CsvRowError],
    label: &str,
) -> Result<(), ApiError> {
    if let Some(first) = errors.first() {
        return Err(ApiError::Validation(format!(
            "{}行目を含む{}件のエラーがあるため{label}の取り込みを中止しました（既存のデータは変更されていません）",
            first.row,
            errors.len()
        )));
    }
    if items.is_empty() {
        return Err(ApiError::Validation(format!(
            "取り込める行がないため{label}の取り込みを中止しました（既存のデータは変更されていません）"
        )));
    }
    Ok(())
}

/// CSV bytes をパース → 行 transform → preview response 化を共通化する
fn build_csv_preview<T, F>(
    bytes: &[u8],
    config: &CsvParserConfig,
    transform_rows: F,
) -> Result<CsvPreviewResponse<T>, ApiError>
where
    F: FnOnce(&CsvTable) -> (Vec<T>, Vec<CsvRowError>),
{
    let table = parse_csv_with_config(bytes, config)?;
    let (items, errors) = transform_rows(&table);
    Ok(build_preview_response(items, errors))
}

/// CSV bytes をパース → 行 transform → 保存前ガード → bulk_create → upload response 化を共通化する
pub async fn run_csv_upload<T, F, G, BulkFn, BulkFut>(
    bytes: &[u8],
    config: &CsvParserConfig,
    transform_rows: F,
    ensure_importable: G,
    bulk_create: BulkFn,
) -> Result<CsvUploadResponse, ApiError>
where
    F: FnOnce(&CsvTable) -> (Vec<T>, Vec<CsvRowError>),
    G: FnOnce(&[T], &[CsvRowError]) -> Result<(), ApiError>,
    BulkFn: FnOnce(Vec<T>) -> BulkFut,
    BulkFut: Future<Output = Result<BulkCreateResponse, ApiError>>,
{
    let table = parse_csv_with_config(bytes, config)?;
    let (items, errors) = transform_rows(&table);
    ensure_importable(&items, &errors)?;
    if items.is_empty() && !errors.is_empty() {
        return Ok(CsvUploadResponse {
            inserted: 0,
            skipped: 0,
            errors,
        });
    }
    let result = bulk_create(items).await?;
    Ok(finish_csv_upload(&result, errors))
}
/// CSV から取り込めるドメイン。ドメインごとに持つのはパース設定・行の読み取り・一括登録だけ
pub trait CsvImport: Send + Sync + 'static {
    type Row: serde::Serialize + Send + Sync;
    const KIND: CsvKind;
    const CSV_CONFIG: CsvParserConfig;

    fn transform_rows(table: &CsvTable) -> (Vec<Self::Row>, Vec<CsvRowError>);

    fn write_rows(
        tx: &mut Tx,
        user_id: UserId,
        items: &[Self::Row],
        limit: RowLimit,
    ) -> impl Future<Output = Result<BulkCreateResponse, ApiError>> + Send;

    /// DB 書き込み前の検証フック。Err を返すと bulk_create に到達せず中断する。
    /// 全置換で部分取り込みを許さないドメインだけが override し、既定は何もしない
    fn ensure_importable(items: &[Self::Row], errors: &[CsvRowError]) -> Result<(), ApiError> {
        let _ = (items, errors);
        Ok(())
    }

    /// CSV バイト列をパースして DB 書き込みなしのプレビューを返す
    fn preview_csv(bytes: &[u8]) -> Result<CsvPreviewResponse<Self::Row>, ApiError> {
        build_csv_preview(bytes, &Self::CSV_CONFIG, Self::transform_rows)
    }

    /// CSV バイト列をパースして DB に一括登録する
    fn upload_csv(
        pool: &Db,
        user_id: UserId,
        bytes: &[u8],
        user_row_limit: RowLimit,
    ) -> impl Future<Output = Result<CsvUploadResponse, ApiError>> + Send {
        async move {
            run_csv_upload(
                bytes,
                &Self::CSV_CONFIG,
                Self::transform_rows,
                Self::ensure_importable,
                |items| async move {
                    let mut tx = pool.begin_with_user(user_id).await?;
                    let result = Self::write_rows(&mut tx, user_id, &items, user_row_limit).await?;
                    super::record_import_success(&mut tx, user_id, Self::KIND).await?;
                    tx.commit().await?;
                    Ok(result)
                },
            )
            .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::csv_columns;
    use std::fmt::Write;

    const BASIC_CONFIG: CsvParserConfig = CsvParserConfig {
        exclude_row_fn: None,
        header_marker: None,
        restore_pre_header_heading: false,
    };

    fn exclude_total_row(row: &CsvRowView<'_>) -> bool {
        row.cell("name").contains("合計")
    }

    fn collect(table: &CsvTable) -> Vec<CsvRowView<'_>> {
        table.rows().collect()
    }

    #[tokio::test]
    async fn unclosed_quote_aborts_upload_at_the_opening_line() {
        let config = CsvParserConfig {
            header_marker: Some("name"),
            ..BASIC_CONFIG
        };
        for next_row in ["baz,300", "\"baz\",\"300\""] {
            let csv = format!(
                "表紙\r\nname,note\r\nfoo,\"前行の\"\"注記\"\"\r\n続き\"\r\nbar,\"未完\r\n{next_row}"
            );
            let result = run_csv_upload(
                csv.as_bytes(),
                &config,
                collect_names,
                |_, _| Ok(()),
                |_| async { panic!("保存処理に到達しました") },
            )
            .await;
            assert!(matches!(
                result,
                Err(ApiError::Csv(CsvError::RowRead(message))) if message.contains("5行目")
            ));
        }
    }

    #[test]
    fn multiline_quote_allows_padding_before_a_delimiter_or_record_end() {
        for (suffix, amount) in [(",100", "100"), ("\r\n", ""), ("", "")] {
            let csv = format!("name,amount\n\"架空\n製作所\" \t {suffix}");
            let table = parse_csv_with_config(csv.as_bytes(), &BASIC_CONFIG).unwrap();
            let row = table.rows().next().unwrap();
            assert_eq!(row.cell("name"), "架空\n製作所");
            assert_eq!(row.cell("amount"), amount);
        }
    }

    #[tokio::test]
    async fn unclosed_name_cannot_merge_two_holdings_when_next_name_starts_with_space() {
        for padding in [" ", "\t", " \t "] {
            let csv = format!(
                "■特定口座\n{}\n\
                 9931,\"架空甲,100,0,100,0,1500,150000,1600,10,160000,6.67\n\
                 9932,\"{padding}架空乙\",200,0,200,0,1800,360000,1900,15,380000,5.56",
                csv_columns::ASSET_BALANCE_HEADER
            );
            let result = run_csv_upload(
                csv.as_bytes(),
                &AssetBalanceDomain::CSV_CONFIG,
                AssetBalanceDomain::transform_rows,
                AssetBalanceDomain::ensure_importable,
                |_| async { panic!("保存処理に到達しました") },
            )
            .await;
            assert!(matches!(
                result,
                Err(ApiError::Csv(CsvError::RowRead(message))) if message.contains("3行目")
            ));
        }
    }

    #[test]
    fn test_parse_csv_empty_bytes() {
        let result = parse_csv_with_config(b"", &BASIC_CONFIG);

        assert!(matches!(result, Err(ApiError::Csv(CsvError::Empty))));
    }

    #[test]
    fn test_parse_csv_skips_empty_lines() {
        let table =
            parse_csv_with_config(b"name,amount\nfoo,100\n,\nbar,200\n", &BASIC_CONFIG).unwrap();
        let rows = collect(&table);

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].cell("name"), "foo");
        assert_eq!(rows[1].cell("name"), "bar");

        let table = parse_csv_with_config(
            "name,amount\nfoo,100\n , \n\nbar,200\n".as_bytes(),
            &BASIC_CONFIG,
        )
        .unwrap();
        let rows = collect(&table);

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].cell("name"), "foo");
        assert_eq!(rows[1].cell("name"), "bar");
    }

    #[test]
    fn test_parse_csv_with_config() {
        let table =
            parse_csv_with_config(b"name,amount\nfoo,100\nbar\n,\n", &BASIC_CONFIG).unwrap();
        let rows = collect(&table);

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].cell("name"), "foo");
        assert_eq!(rows[1].cell("amount"), "");
        assert_eq!(rows[1].cell("missing"), "");

        let table = parse_csv_with_config(
            "name,amount\nfoo,100\n特定口座合計,200\n".as_bytes(),
            &CsvParserConfig {
                exclude_row_fn: Some(exclude_total_row),
                ..BASIC_CONFIG
            },
        )
        .unwrap();
        let rows = collect(&table);

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].cell("name"), "foo");
    }

    #[test]
    fn test_parse_csv_header_marker_detects_header_line() {
        let config = CsvParserConfig {
            header_marker: Some("入金日"),
            ..BASIC_CONFIG
        };
        // 表題行つき: 見出しより前の行は読み飛ばす
        let table = parse_csv_with_config(
            "配当金・分配金・利金一覧\n入金日(受渡日),商品\n\"2025/03/31\",\"国内株式\"\n"
                .as_bytes(),
            &config,
        )
        .unwrap();
        let rows = collect(&table);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].cell("入金日(受渡日)"), "2025/03/31");
        assert_eq!(rows[0].cell("商品"), "国内株式");

        // 先頭行が見出しの従来形式もそのまま読める
        let table = parse_csv_with_config(
            "入金日,商品\n\"2025/03/31\",\"国内株式\"\n".as_bytes(),
            &config,
        )
        .unwrap();
        assert_eq!(collect(&table).len(), 1);
    }

    #[test]
    fn test_find_pre_header_heading_ignores_non_account_lines() {
        assert_eq!(find_pre_header_heading("■特定口座\n"), Some("■特定口座"));
        assert_eq!(find_pre_header_heading("■メモ\n"), None);
        assert_eq!(
            find_pre_header_heading("■特定口座\n■メモ\n"),
            Some("■特定口座")
        );
        assert_eq!(
            find_pre_header_heading("■現在の評価額合計［円］,,\"1\"\n■特定口座\n"),
            Some("■特定口座")
        );
        assert_eq!(find_pre_header_heading("メモ\n\n"), None);
    }

    #[test]
    fn test_pre_header_heading_restored_only_when_enabled() {
        let bytes = "■特定口座\nname,amount\nfoo,100\n".as_bytes();
        let enabled = CsvParserConfig {
            header_marker: Some("name"),
            restore_pre_header_heading: true,
            ..BASIC_CONFIG
        };
        let table = parse_csv_with_config(bytes, &enabled).unwrap();
        let rows = collect(&table);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].cell("name"), "■特定口座");

        let disabled = CsvParserConfig {
            header_marker: Some("name"),
            restore_pre_header_heading: false,
            ..BASIC_CONFIG
        };
        let table = parse_csv_with_config(bytes, &disabled).unwrap();
        assert_eq!(collect(&table).len(), 1);
    }

    #[test]
    fn test_insert_heading_row_targets_marker_column() {
        assert_eq!(
            insert_heading_row("銘柄名,銘柄コード\n9901,xxx\n", "銘柄コード", "■特定口座"),
            "銘柄名,銘柄コード\n,■特定口座\n9901,xxx\n"
        );
        assert_eq!(
            insert_heading_row("銘柄コード,銘柄名\n", "銘柄コード", "■特定口座"),
            "銘柄コード,銘柄名\n■特定口座,\n"
        );
    }

    #[test]
    fn test_parse_csv_header_marker_not_found_is_single_error() {
        let config = CsvParserConfig {
            header_marker: Some("入金日"),
            ..BASIC_CONFIG
        };
        // 見出しに相当する行が無いファイルは行ごとのエラーではなく1件のエラー
        let result =
            parse_csv_with_config("商品,口座\n\"国内株式\",\"特定\"\n".as_bytes(), &config);
        assert!(matches!(
            result,
            Err(ApiError::Csv(CsvError::HeaderNotFound("入金日")))
        ));

        // 走査範囲(10行)を超えた位置にある見出しも見つからない扱い
        let content = format!("{}入金日,商品\nx,y\n", "メモ\n".repeat(10));
        let result = parse_csv_with_config(content.as_bytes(), &config);
        assert!(matches!(
            result,
            Err(ApiError::Csv(CsvError::HeaderNotFound(_)))
        ));
    }

    #[test]
    fn test_parse_csv_row_limit_boundary() {
        let mut csv = String::from("name\n");
        for i in 0..config::MAX_CSV_ROWS {
            writeln!(csv, "a{i}").unwrap();
        }
        assert_eq!(
            parse_csv_with_config(csv.as_bytes(), &BASIC_CONFIG)
                .unwrap()
                .rows()
                .count(),
            config::MAX_CSV_ROWS
        );

        csv.push_str("overflow\n");
        let result = parse_csv_with_config(csv.as_bytes(), &BASIC_CONFIG);
        assert!(matches!(
            result,
            Err(ApiError::Csv(CsvError::TooManyRows(limit))) if limit == config::MAX_CSV_ROWS
        ));
    }

    #[test]
    fn test_parse_csv_column_and_cell_limits() {
        let header: Vec<String> = Vec::from_fn(config::MAX_CSV_COLUMNS, |i| format!("c{i}"));
        let row: Vec<String> = Vec::from_fn(config::MAX_CSV_COLUMNS, |i| format!("v{i}"));
        let csv = format!("{}\n{}\n", header.join(","), row.join(","));
        assert_eq!(
            parse_csv_with_config(csv.as_bytes(), &BASIC_CONFIG)
                .unwrap()
                .rows()
                .count(),
            1
        );

        let wide_header: Vec<String> =
            Vec::from_fn(config::MAX_CSV_COLUMNS + 1, |i| format!("c{i}"));
        let result = parse_csv_with_config(
            format!("{}\n", wide_header.join(",")).as_bytes(),
            &BASIC_CONFIG,
        );
        assert!(matches!(
            result,
            Err(ApiError::Csv(CsvError::TooManyColumns(limit))) if limit == config::MAX_CSV_COLUMNS
        ));

        let long_cell = "x".repeat(config::MAX_CSV_CELL_CHARS + 1);
        let result =
            parse_csv_with_config(format!("name\n{long_cell}\n").as_bytes(), &BASIC_CONFIG);
        assert!(matches!(
            result,
            Err(ApiError::Csv(CsvError::CellTooLong(limit))) if limit == config::MAX_CSV_CELL_CHARS
        ));
        let ok_cell = "x".repeat(config::MAX_CSV_CELL_CHARS);
        assert_eq!(
            parse_csv_with_config(format!("name\n{ok_cell}\n").as_bytes(), &BASIC_CONFIG)
                .unwrap()
                .rows()
                .count(),
            1
        );
    }

    proptest::proptest! {
        #[test]
        fn prop_parse_csv_with_config_matches_reference(
            headers in proptest::collection::hash_set("[a-z]{1,8}", 1..5usize),
            cells in proptest::collection::vec(
                proptest::collection::vec("[a-zA-Z0-9 ]{0,12}", 0..7usize),
                0..8usize
            ),
        ) {
            let headers: Vec<String> = headers.into_iter().collect();
            let mut lines = vec![headers.join(",")];
            for row in &cells {
                lines.push(row.join(","));
            }
            let csv = lines.join("\n");

            let table = parse_csv_with_config(csv.as_bytes(), &BASIC_CONFIG).unwrap();

            let expected: Vec<&Vec<String>> = cells
                .iter()
                .filter(|record| !record.iter().all(|c| c.trim().is_empty()))
                .collect();
            proptest::prop_assert_eq!(table.rows().count(), expected.len());

            for (actual, record) in table.rows().zip(expected.iter()) {
                proptest::prop_assert_eq!(
                    actual.cell("required_missing"),
                    ""
                );
                for (index, header) in headers.iter().enumerate() {
                    let expected_cell = record
                        .get(index)
                        .map_or_default(|c| c.trim());
                    proptest::prop_assert_eq!(
                        actual.cell(header),
                        expected_cell,
                        "header={}",
                        header
                    );
                }
            }
        }
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn test_finish_csv_upload() {
        let response = finish_csv_upload(
            &crate::models::common::BulkCreateResponse {
                inserted: 3,
                skipped: 1,
            },
            vec![CsvRowError {
                row: 5,
                message: "エラー".to_string(),
            }],
        );
        assert_eq!(
            (
                response.inserted,
                response.skipped,
                response.errors.len(),
                response.errors.first().map(|error| error.row)
            ),
            (3, 1, 1, Some(5))
        );
    }

    const KEY_CONFIG: CsvParserConfig = CsvParserConfig {
        exclude_row_fn: None,
        header_marker: None,
        restore_pre_header_heading: false,
    };

    #[test]
    fn test_validate_csv_rows() {
        let table = parse_csv_with_config(b"key\na\nb", &KEY_CONFIG).unwrap();
        let (items, errors): (Vec<String>, _) =
            validate_csv_rows(&table, |row, _row_num| Ok(row.cell("key").to_string()));
        assert_eq!((items, errors.is_empty()), (strings(&["a", "b"]), true));

        let table = parse_csv_with_config(b"key\nok\nbad", &KEY_CONFIG).unwrap();
        let (items, errors): (Vec<String>, _) = validate_csv_rows(&table, |row, row_num| {
            let value = row.cell("key").to_string();
            if value == "bad" {
                Err(CsvRowError {
                    row: row_num.get(),
                    message: "invalid".to_string(),
                })
            } else {
                Ok(value)
            }
        });
        assert_eq!(items, strings(&["ok"]));
        assert_eq!(
            (errors.len(), errors.first().map(|error| error.row)),
            (1, Some(2))
        );

        let table = parse_csv_with_config(b"key", &KEY_CONFIG).unwrap();
        let (items, errors): (Vec<String>, _) = validate_csv_rows(&table, |_, _| Ok(String::new()));
        assert_eq!((items.is_empty(), errors.is_empty()), (true, true));
    }

    const PREVIEW_TEST_CONFIG: CsvParserConfig = CsvParserConfig {
        exclude_row_fn: None,
        header_marker: None,
        restore_pre_header_heading: false,
    };

    fn collect_names(table: &CsvTable) -> (Vec<String>, Vec<CsvRowError>) {
        let mut items = Vec::new();
        let mut errors = Vec::new();
        for (index, row) in table.rows().enumerate() {
            let name = row.cell("name").to_string();
            if name.is_empty() {
                errors.push(CsvRowError {
                    row: index + 1,
                    message: "name is empty".to_string(),
                });
            } else {
                items.push(name);
            }
        }
        (items, errors)
    }

    #[test]
    fn test_build_csv_preview() {
        let preview = build_csv_preview(
            "name,amount\nfoo,100\n,200\nbar,300\n".as_bytes(),
            &PREVIEW_TEST_CONFIG,
            collect_names,
        )
        .unwrap();
        assert_eq!(
            (
                preview.total_rows,
                preview.valid_rows,
                preview.errors.len(),
                preview.errors.first().map(|error| error.row),
                preview.rows.len(),
            ),
            (3, 2, 1, Some(2), 2)
        );

        assert!(matches!(
            build_csv_preview(b"", &PREVIEW_TEST_CONFIG, collect_names),
            Err(ApiError::Csv(_))
        ));
    }

    #[tokio::test]
    async fn test_run_csv_upload() {
        let response = run_csv_upload(
            b"name,amount\nfoo,1\n,2\nbar,3\n",
            &PREVIEW_TEST_CONFIG,
            collect_names,
            |_: &[String], _: &[CsvRowError]| Ok(()),
            |items| async move {
                Ok(BulkCreateResponse {
                    inserted: items.len(),
                    skipped: 0,
                })
            },
        )
        .await
        .unwrap();
        assert_eq!(
            (
                response.inserted,
                response.skipped,
                response.errors.len(),
                response.errors.first().map(|error| error.row),
            ),
            (2, 0, 1, Some(2))
        );

        let bulk_invoked = std::cell::Cell::new(false);
        let result = run_csv_upload(
            b"",
            &PREVIEW_TEST_CONFIG,
            collect_names,
            |_: &[String], _: &[CsvRowError]| Ok(()),
            |_items: Vec<String>| {
                bulk_invoked.set(true);
                async {
                    Ok(BulkCreateResponse {
                        inserted: 0,
                        skipped: 0,
                    })
                }
            },
        )
        .await;
        assert!(matches!(result, Err(ApiError::Csv(_))));
        assert!(
            !bulk_invoked.get(),
            "bulk_create must not run when parse fails"
        );
    }

    #[test]
    fn test_ensure_full_replace_importable_rejects_errors_then_empty() {
        let errors = vec![CsvRowError {
            row: 3,
            message: "bad".to_string(),
        }];
        let err =
            ensure_full_replace_importable(&["ok".to_string()], &errors, "保有銘柄").unwrap_err();
        let ApiError::Validation(msg) = err else {
            panic!("expected Validation");
        };
        assert!(msg.contains("保有銘柄"));
        assert!(msg.contains("3行目"));

        let err = ensure_full_replace_importable::<String>(&[], &[], "投資信託残高").unwrap_err();
        let ApiError::Validation(msg) = err else {
            panic!("expected Validation");
        };
        assert!(msg.contains("投資信託残高"));

        assert!(ensure_full_replace_importable(&["ok".to_string()], &[], "保有銘柄").is_ok());
    }

    /// 保存前ガードが Err を返すと bulk_create には到達しない
    /// （置換ドメインが部分取り込みで既存行を失わないための関門）
    #[tokio::test]
    async fn test_run_csv_upload_guard_rejects_before_bulk_create() {
        let bulk_invoked = std::cell::Cell::new(false);
        let result = run_csv_upload(
            b"name\nok\n",
            &PREVIEW_TEST_CONFIG,
            collect_names,
            |_: &[String], _: &[CsvRowError]| {
                Err(ApiError::Validation("guard rejected".to_string()))
            },
            |_items: Vec<String>| {
                bulk_invoked.set(true);
                async {
                    Ok(BulkCreateResponse {
                        inserted: 0,
                        skipped: 0,
                    })
                }
            },
        )
        .await;
        assert!(matches!(result, Err(ApiError::Validation(_))));
        assert!(
            !bulk_invoked.get(),
            "guard が拒否した場合 bulk_create は呼ばれない"
        );
    }

    #[test]
    fn test_build_preview_response() {
        let items = vec!["alpha", "beta"];
        let errors = vec![CsvRowError {
            row: 3,
            message: "error".to_string(),
        }];
        let response = build_preview_response(items, errors);
        assert_eq!(
            (
                response.total_rows,
                response.valid_rows,
                response.errors.len(),
                response.rows.len()
            ),
            (3, 2, 1, 2)
        );
        assert_eq!(response.errors[0].row, 3);

        let response = build_preview_response(Vec::<String>::new(), vec![]);
        assert_eq!((response.total_rows, response.valid_rows), (0, 0));
    }

    use crate::services::asset_balance::AssetBalanceDomain;
    use crate::services::dividend::DividendDomain;
    use crate::services::domestic_stock::DomesticStockDomain;
    use crate::services::mutualfund::MutualfundDomain;

    fn assert_valid_rows<D: CsvImport>(lines: &[&str], expected_valid_rows: usize) {
        let csv = lines.join("\n");
        assert_eq!(
            D::preview_csv(csv.as_bytes()).unwrap().valid_rows,
            expected_valid_rows
        );
    }
    #[test]
    fn test_domain_preview_csv_delegates() {
        assert_valid_rows::<DividendDomain>(
            &[
                csv_columns::DIVIDEND_HEADER,
                "\"2025/12/09\",\"国内株式\",\"特定・一般\",\"9908\",\"架空リース\",\"円\",\"90.00\",\"200\",\"18,000\",\"3,656\",\"14,344\"",
            ],
            1,
        );
        assert_valid_rows::<DomesticStockDomain>(
            &[
                csv_columns::DOMESTIC_STOCK_HEADER,
                "\"2026/02/09\",\"2026/02/12\",\"9902\",\"架空エネルギーホールディングス\",\"特定\",\"-\",\"売付\",\"100\",\"1,500.0\",\"150,000\",\"1,400.00\",\"10,000\"",
            ],
            1,
        );
        assert_valid_rows::<MutualfundDomain>(
            &[
                csv_columns::MUTUALFUND_HEADER,
                "\"2022/10/28\",\"2022/11/2\",\"架空インデックス 米国株式\",\"再投資型\",\"特定\",\"解約\",\"3,000,000\",\"-\",\"12,000\",\"3,600,000\",\"10,000.00\",\"600,000\"",
            ],
            1,
        );
        assert_valid_rows::<AssetBalanceDomain>(
            &[
                "■現在の評価額合計［円］,,\"7,600,000\"",
                "■評価損益合計,前日比［円］,\"150,000\"",
                ",前月比［円］,\"-120,000\"",
                ",評価損益［円］,\"2,200,000\"",
                "■特定口座",
                "",
                csv_columns::ASSET_BALANCE_HEADER,
                "\"9901\",\"架空資源開発\",\"200\",\"0\",\"200\",\"0\",\"2,000.00\",\"400,000\",\"3,000.0\",\"50.0\",\"600,000\",\"50.00\"",
                "\"9905\",\"架空ゲーム\",\"1,000\",\"0\",\"1,000\",\"0\",\"5,000.00\",\"5,000,000\",\"7,000.0\",\"100.0\",\"7,000,000\",\"40.00\"",
                ",,,,,,特定口座合計,\"5,400,000\",,,\"7,600,000\",\"40.74\"",
            ],
            2,
        );
    }
}
