use crate::models::csv_import::CsvRowError;
use encoding_rs::SHIFT_JIS;
use rust_decimal::Decimal;
use shared::normalize::normalize_security_name;
use shared::tax::{TaxBreakdown, compute_taxes};
use shared::value::{Account, SecurityCode};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::str::FromStr;
use thiserror::Error;
use time::Date;
use unicode_normalization::UnicodeNormalization;

/// CSV の行番号（ヘッダー除く、1始まり）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowNumber(usize);

impl RowNumber {
    pub const fn new(n: usize) -> Self {
        Self(n)
    }

    pub(crate) const fn get(self) -> usize {
        self.0
    }
}

impl std::fmt::Display for RowNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// CSV セルのパース失敗
#[derive(Debug, Clone, PartialEq, Error)]
pub enum CellError {
    #[error("必須列 '{0}' が空または存在しません")]
    MissingRequired(String),
    #[error("数値ではありません")]
    InvalidNumber,
    #[error("日付の形式が不正です")]
    InvalidDate,
}

const fn cell_error(row_num: RowNumber, message: String) -> CsvRowError {
    CsvRowError {
        row: row_num.get(),
        message,
    }
}

pub(crate) fn header_mismatch_error(row_num: RowNumber) -> CsvRowError {
    self::cell_error(
        row_num,
        "列名または列の順序が最初の見出しと異なります".to_string(),
    )
}

/// UTF-8 デコードを試み、失敗時は Shift-JIS にフォールバック
///
/// 正常な UTF-8 入力は借用のまま返し、アロケーションしない
pub fn decode_bytes(bytes: &[u8]) -> Cow<'_, str> {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(s.trim_prefix('\u{FEFF}'));
    }
    SHIFT_JIS.decode(bytes).0
}

/// 数値文字列をパース（カンマ区切り・括弧マイナス対応）
/// 例: "1,234" → 1234、"(500)" → -500、"-" → 0（値なし）
pub fn parse_number(s: &str) -> Result<Decimal, CellError> {
    let s = s.trim();
    if s.is_empty() || s == "-" {
        return Ok(Decimal::ZERO);
    }
    let (negative, s) = if s.starts_with('(') && s.ends_with(')') {
        (true, &s[1..s.len() - 1])
    } else {
        (false, s)
    };
    let s = s.replace(',', "");
    let value = Decimal::from_str(&s).map_err(|_| CellError::InvalidNumber)?;
    // trailing zero を除去して表記差（"1" vs "1.0"）がハッシュに影響しないよう正規化する
    Ok(if negative { -value } else { value }.normalize())
}

/// 日付文字列をパース（"YYYY/MM/DD" または "YYYY-MM-DD"）
pub fn parse_date(s: &str) -> Result<Date, CellError> {
    let s = s.trim();
    if let Ok(d) = Date::parse(
        s,
        time::macros::format_description!("[year]/[month padding:none]/[day padding:none]"),
    ) {
        return Ok(d);
    }
    if let Ok(d) = Date::parse(
        s,
        time::macros::format_description!("[year]-[month padding:none]-[day padding:none]"),
    ) {
        return Ok(d);
    }
    Err(CellError::InvalidDate)
}

/// ヘッダー名→列番号の共有索引。
/// 行ごとに HashMap<String, String> を複製しないため、パース時に1つだけ構築して全行で共有する。
/// 照合は NFKC 正規化して行う(証券会社CSVの新旧形式で全角/半角の括弧が違うため)
#[derive(Debug, Default)]
pub struct HeaderIndex {
    map: HashMap<String, usize>,
    names: Vec<String>,
    duplicates: HashSet<String>,
    min_width: usize,
}

fn normalize_header(header: &str) -> String {
    header.trim().nfkc().collect()
}

impl HeaderIndex {
    pub fn new<'a>(headers: impl IntoIterator<Item = &'a str>) -> Self {
        let mut index = Self::default();
        for header in headers {
            let name = self::normalize_header(header);
            if index.map.insert(name.clone(), index.names.len()).is_some() && !name.is_empty() {
                index.duplicates.insert(name.clone());
            }
            index.names.push(name);
            if !header.trim().is_empty() {
                index.min_width = index.names.len();
            }
        }
        // 楽天の残高CSVは最後の必須列より後の空欄が省かれることがある。
        for (header, last_required) in [
            (shared::csv_columns::ASSET_BALANCE_HEADER, "時価評価額[円]"),
            (
                crate::services::fund_balance::FUND_CSV_HEADER,
                "評価損益[円]",
            ),
        ] {
            if index.names[..index.min_width]
                .iter()
                .map(String::as_str)
                .eq(header.split(',').map(normalize_header))
                && let Some(position) = index.get(last_required)
            {
                index.min_width = position + 1;
                break;
            }
        }
        index
    }

    pub(super) fn is_duplicate(&self, name: &str) -> bool {
        !self.duplicates.is_empty() && self.duplicates.contains(&normalize_header(name))
    }

    fn get(&self, name: &str) -> Option<usize> {
        // キーは正規化済み。検索側が正規形ならアロケーションなしで引ける
        if let Some(index) = self.map.get(name) {
            return Some(*index);
        }
        self.map.get(normalize_header(name).as_str()).copied()
    }
}

/// StringRecord と共有索引を組み合わせた1行ビュー。
/// セル値は複製せず参照で返す（空白トリムは従来の HashMap 行と同じ結果になるようここで行う）
#[derive(Clone, Copy)]
pub struct CsvRowView<'a> {
    record: &'a csv::StringRecord,
    index: &'a HeaderIndex,
}

impl<'a> CsvRowView<'a> {
    pub const fn new(record: &'a csv::StringRecord, index: &'a HeaderIndex) -> Self {
        Self { record, index }
    }

    pub(super) fn has_extra_values(&self) -> bool {
        self.values()
            .skip(self.index.names.len())
            .any(|s| !s.is_empty())
    }

    pub(crate) fn matches_header(&self) -> bool {
        let names = self
            .index
            .names
            .iter()
            .rev()
            .map(String::as_str)
            .skip_while(|name| name.is_empty());
        self.record
            .iter()
            .rev()
            .map(self::normalize_header)
            .skip_while(String::is_empty)
            .eq(names)
    }

    pub fn validate_width(&self, row_num: RowNumber) -> Result<(), CsvRowError> {
        if self.record.len() < self.index.min_width {
            return Err(cell_error(
                row_num,
                "見出しより列数が少ないため、区切りを確認してください".to_string(),
            ));
        }
        if self.has_extra_values() {
            return Err(cell_error(
                row_num,
                "見出しの列数を超える値があります".to_string(),
            ));
        }
        Ok(())
    }

    /// 列名でセル値を参照する（列が存在しない場合は空文字）
    pub fn cell(&self, name: &str) -> &'a str {
        self.index
            .get(name)
            .and_then(|i| self.record.get(i))
            .map_or("", str::trim)
    }

    /// 行の全セル値（トリム済み）を返す
    pub fn values(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.record.iter().map(str::trim)
    }

    /// 別名候補のうち実在する最初の列名を返す。どれも無ければ先頭の候補を返す
    /// (必須列パースに渡すと欠落時のエラーメッセージが正名になる)
    pub fn resolve_col<'n>(&self, names: &'n [&'n str]) -> &'n str {
        names
            .iter()
            .copied()
            .find(|name| self.index.get(name).is_some())
            .unwrap_or(names[0])
    }

    /// 列が存在するか(空セルと列なしを区別する)
    pub fn has_column(&self, name: &str) -> bool {
        self.index.get(name).is_some()
    }
}

/// オプション文字列フィールドを取得（空の場合は空文字列）
pub fn parse_optional_string(row: &CsvRowView<'_>, col: &str) -> String {
    row.cell(col).to_string()
}

fn missing_required(col: &str) -> String {
    CellError::MissingRequired(col.to_string()).to_string()
}

/// 必須文字列フィールドを取得（空の場合はエラー）
pub fn parse_required_string(
    row: &CsvRowView<'_>,
    col: &str,
    row_num: RowNumber,
) -> Result<String, CsvRowError> {
    let val = row.cell(col);
    if val.trim().is_empty() {
        return Err(cell_error(row_num, missing_required(col)));
    }
    Ok(val.to_string())
}

/// 必須文字列フィールドを newtype として取得（空・形式不正はエラー）
fn parse_required_typed<T, E>(s: &str, col: &str, row_num: RowNumber) -> Result<T, CsvRowError>
where
    T: FromStr<Err = E>,
    E: fmt::Display,
{
    s.parse()
        .map_err(|e| cell_error(row_num, format!("{col}: {e}")))
}

/// DB の列の長さを超える値を、一括登録の失敗ではなく行エラーにする
pub fn check_max_chars(
    value: String,
    col: &str,
    max: usize,
    row_num: RowNumber,
) -> Result<String, CsvRowError> {
    if value.chars().count() > max {
        return Err(cell_error(
            row_num,
            format!("{col}: {max}文字以内で指定してください"),
        ));
    }
    Ok(value)
}

/// 必須口座フィールドを取得
pub fn parse_required_account(
    row: &CsvRowView<'_>,
    col: &str,
    row_num: RowNumber,
) -> Result<Account, CsvRowError> {
    let value = parse_required_string(row, col, row_num)?;
    parse_required_typed(&value, col, row_num)
}

/// 必須銘柄コードフィールドを取得
pub fn parse_required_security_code(
    row: &CsvRowView<'_>,
    col: &str,
    row_num: RowNumber,
) -> Result<SecurityCode, CsvRowError> {
    let value = parse_required_string(row, col, row_num)?;
    parse_required_typed(&value, col, row_num)
}

/// 必須数値フィールドを取得（空またはパース失敗でエラー）
pub fn parse_required_number(
    row: &CsvRowView<'_>,
    col: &str,
    row_num: RowNumber,
) -> Result<Decimal, CsvRowError> {
    let raw = row.cell(col);
    if raw.trim().is_empty() {
        return Err(cell_error(row_num, missing_required(col)));
    }
    parse_number(raw).map_err(|e| cell_error(row_num, format!("{col}: {e}")))
}

/// 必須の正数フィールドを取得（0以下は行エラー）
/// DB の CHECK 制約違反を一括登録全体の失敗にせず、原因の行番号を行エラーで返す
pub fn parse_required_positive_number(
    row: &CsvRowView<'_>,
    col: &str,
    row_num: RowNumber,
) -> Result<Decimal, CsvRowError> {
    let value = parse_required_number(row, col, row_num)?;
    if value <= Decimal::ZERO {
        return Err(cell_error(
            row_num,
            format!("{col}: 0より大きい値を指定してください"),
        ));
    }
    Ok(value)
}

/// 任意の数値フィールドを取得（列なし・空・"-" は 0、パース失敗はエラー）
pub fn parse_optional_number(
    row: &CsvRowView<'_>,
    col: &str,
    row_num: RowNumber,
) -> Result<Decimal, CsvRowError> {
    parse_number(row.cell(col)).map_err(|e| cell_error(row_num, format!("{col}: {e}")))
}

pub const BALANCE_DATES: &[&str] = &["保有基準日", "残高基準日"];

pub fn optional_date(
    row: &CsvRowView<'_>,
    names: &[&str],
    row_num: RowNumber,
) -> Result<Option<Date>, CsvRowError> {
    let col = row.resolve_col(names);
    match row.cell(col) {
        "" | "-" => Ok(None),
        _ => parse_required_date(row, col, row_num).map(Some),
    }
}

/// 必須日付フィールドを取得（パース失敗でエラー）
pub fn parse_required_date(
    row: &CsvRowView<'_>,
    col: &str,
    row_num: RowNumber,
) -> Result<Date, CsvRowError> {
    let raw = row.cell(col);
    parse_date(raw).map_err(|e| cell_error(row_num, format!("{col}: {e}")))
}

pub fn parse_required_strict_number(
    row: &CsvRowView<'_>,
    col: &str,
    row_num: RowNumber,
) -> Result<Decimal, CsvRowError> {
    let trimmed = row.cell(col);
    if trimmed.is_empty() || trimmed == "-" {
        return Err(cell_error(
            row_num,
            format!("必須列 '{col}' が空または値なし"),
        ));
    }
    parse_number(trimmed).map_err(|e| cell_error(row_num, format!("{col}: {e}")))
}

pub fn parse_optional_dash_number(
    row: &CsvRowView<'_>,
    col: &str,
    row_num: RowNumber,
) -> Result<Option<Decimal>, CsvRowError> {
    let trimmed = row.cell(col);
    if trimmed.is_empty() || trimmed == "-" {
        return Ok(None);
    }
    parse_number(trimmed)
        .map(Some)
        .map_err(|e| cell_error(row_num, format!("{col}: {e}")))
}

pub fn parse_optional_dash_string(row: &CsvRowView<'_>, col: &str) -> String {
    let trimmed = row.cell(col);
    if trimmed.is_empty() || trimmed == "-" {
        String::new()
    } else {
        trimmed.to_string()
    }
}

pub fn parse_required_normalized_string(
    row: &CsvRowView<'_>,
    col: &str,
    max: usize,
    row_num: RowNumber,
) -> Result<String, CsvRowError> {
    check_max_chars(
        normalize_security_name(&parse_required_string(row, col, row_num)?),
        col,
        max,
        row_num,
    )
}

pub fn parse_optional_normalized_string(
    row: &CsvRowView<'_>,
    col: &str,
    max: usize,
    row_num: RowNumber,
) -> Result<String, CsvRowError> {
    check_max_chars(
        normalize_security_name(&parse_optional_string(row, col)),
        col,
        max,
        row_num,
    )
}

pub fn parse_account_pnl_with_taxes(
    row: &CsvRowView<'_>,
    account_col: &str,
    pnl_col: &str,
    row_num: RowNumber,
) -> Result<(Account, Decimal, TaxBreakdown), CsvRowError> {
    let account = parse_required_account(row, account_col, row_num)?;
    let realized_pnl = parse_required_number(row, pnl_col, row_num)?;
    let tax = compute_taxes(&account, realized_pnl);
    Ok((account, realized_pnl, tax))
}

pub fn parse_tax_total_or_parts(
    row: &CsvRowView<'_>,
    total_col: &str,
    foreign_col: &str,
    domestic_col: &str,
    row_num: RowNumber,
) -> Result<Decimal, CsvRowError> {
    if row.has_column(total_col) {
        return parse_required_number(row, total_col, row_num);
    }
    if !row.has_column(foreign_col) && !row.has_column(domestic_col) {
        return Err(cell_error(
            row_num,
            CellError::MissingRequired(total_col.to_string()).to_string(),
        ));
    }
    Ok(parse_optional_number(row, foreign_col, row_num)?
        + parse_optional_number(row, domestic_col, row_num)?)
}
#[cfg(test)]
mod tests {
    use shared::{csv_columns, normalize, tax};
    use std::fmt::Write;
    use {super::*, rust_decimal_macros::dec};
    fn time_n(label: &str, n: usize, mut f: impl FnMut()) {
        let start = std::time::Instant::now();
        for _ in 0..n {
            f();
        }
        println!(
            "[timing] {} × {}回: {:.2}ms",
            label,
            n,
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
    fn make_index(cols: &[&str]) -> HeaderIndex {
        HeaderIndex::new(cols.iter().copied())
    }

    #[test]
    fn repeated_header_compares_all_normalized_columns_in_order() {
        let index = HeaderIndex::new([" 銘柄コード ", "保有数量［株］", "備考", "備考"]);
        let matches = |columns: &[&str]| {
            let record = csv::StringRecord::from_iter(columns);
            CsvRowView::new(&record, &index).matches_header()
        };
        assert!(matches(&["銘柄コード", " 保有数量[株] ", "備考", "備考"]));
        assert!(!matches(&["銘柄コード", "保有数量[株]", "摘要", "備考"]));
        assert!(!matches(&["銘柄コード", "保有数量[株]", "備考"]));
        assert!(!matches(&[
            "銘柄コード",
            "保有数量[株]",
            "備考",
            "備考",
            "追加"
        ]));
    }

    #[test]
    fn repeated_header_ignores_only_trailing_empty_columns() {
        let index = HeaderIndex::new(["銘柄コード", "", "保有数量[株]", " "]);
        let matches = |columns: &[&str]| {
            let record = csv::StringRecord::from_iter(columns);
            CsvRowView::new(&record, &index).matches_header()
        };
        assert!(matches(&["銘柄コード", "", "保有数量[株]"]));
        assert!(matches(&["銘柄コード", "", "保有数量[株]", "", "　"]));
        assert!(!matches(&["銘柄コード", "", "保有数量[株]", "", "備考"]));
        assert!(!matches(&["銘柄コード", "保有数量[株]", "", ""]));
    }

    #[test]
    fn cell_errors_keep_the_reason_without_echoing_the_input() {
        let input = "架空の入力値";
        for (error, reason) in [
            (parse_number(input).unwrap_err(), "数値"),
            (parse_date(input).unwrap_err(), "日付"),
        ] {
            assert!(error.to_string().contains(reason));
            assert!(!error.to_string().contains(input));
            assert!(!format!("{error:?}").contains(input));
        }
        let missing = CellError::MissingRequired(csv_columns::SECURITY_CODE.to_string());
        assert!(missing.to_string().contains(csv_columns::SECURITY_CODE));
    }

    #[test]
    fn parse_number_normalizes_and_rejects_unbalanced_parens() {
        for (input, expected) in [
            ("1,234", dec!(1234)),
            ("500", dec!(500)),
            ("100.0", dec!(100)),
            // 末尾ゼロは正規化で消える。スケールが残るとハッシュが変わる
            ("100.00", dec!(100)),
            ("(500)", dec!(-500)),
            ("", Decimal::ZERO),
            ("-", Decimal::ZERO),
        ] {
            assert_eq!(parse_number(input).unwrap(), expected);
        }
        assert_eq!(parse_number("100.0").unwrap().scale(), 0);
        for input in ["(123", "123)", "(", ")"] {
            assert!(parse_number(input).is_err());
        }
    }

    #[test]
    fn parse_optional_string_treats_missing_column_as_empty() {
        let index = make_index(&["empty", "filled"]);
        let record = csv::StringRecord::from(vec!["", "value"]);
        let cells = CsvRowView::new(&record, &index);
        for (col, expected) in [("empty", ""), ("filled", "value"), ("missing", "")] {
            assert_eq!(parse_optional_string(&cells, col), expected);
        }
    }

    #[test]
    fn parse_date_accepts_slash_hyphen_and_unpadded() {
        let expected_date =
            Date::from_calendar_date(2024, time::Month::try_from(1).unwrap(), 15).unwrap();
        for input in ["2024/01/15", "2024-01-15"] {
            assert_eq!(parse_date(input).unwrap(), expected_date);
        }
        for input in ["2024-1-5", "2024-01-5", "2024-1-05"] {
            assert_eq!(
                parse_date(input).unwrap(),
                Date::from_calendar_date(2024, time::Month::January, 5).unwrap()
            );
        }
    }

    #[test]
    fn compute_taxes_only_on_specific_account_profit() {
        for (account, realized_pnl, expected_taxes, expected_after) in [
            ("特定", dec!(10000), dec!(2031), dec!(7969)),
            ("特定", dec!(-5000), Decimal::ZERO, dec!(-5000)),
        ] {
            assert_eq!(
                tax::compute_taxes(&account.parse().unwrap(), realized_pnl),
                shared::tax::TaxBreakdown {
                    taxes: expected_taxes,
                    realized_profit_and_loss_after_tax: expected_after,
                }
            );
        }
    }

    #[test]
    fn cell_returns_empty_for_missing_column() {
        let index = make_index(&["present"]);
        let record = csv::StringRecord::from(vec!["value"]);
        let cells = CsvRowView::new(&record, &index);
        assert_eq!(cells.cell("present"), "value");
        assert_eq!(cells.cell("missing"), "");
    }

    #[test]
    fn normalize_security_name_trims_surrounding_spaces() {
        assert_eq!(normalize::normalize_security_name("  ABCD  "), "ABCD");
        assert_eq!(
            normalize::normalize_security_name("  架空ゲーム  "),
            "架空ゲーム"
        );
    }

    #[test]
    fn parse_required_string_reports_row_and_column() {
        let index = make_index(&["col_a", "col_b"]);
        let record = csv::StringRecord::from(vec!["", "value"]);
        let cells = CsvRowView::new(&record, &index);
        let err = parse_required_string(&cells, "col_a", RowNumber::new(3)).unwrap_err();
        assert_eq!((err.row, err.message.contains("col_a")), (3, true));
        assert_eq!(
            parse_required_string(&cells, "col_b", RowNumber::new(1)).unwrap(),
            "value"
        );
    }

    #[test]
    fn parse_required_number_reports_row_and_column() {
        let index = make_index(&["invalid", "valid", "empty"]);
        let record = csv::StringRecord::from(vec!["abc", "1,234", ""]);
        let cells = CsvRowView::new(&record, &index);
        assert_eq!(
            parse_required_number(&cells, "invalid", RowNumber::new(5))
                .unwrap_err()
                .row,
            5
        );
        assert_eq!(
            parse_required_number(&cells, "valid", RowNumber::new(1)).unwrap(),
            dec!(1234)
        );
        let err = parse_required_number(&cells, "empty", RowNumber::new(7)).unwrap_err();
        assert_eq!((err.row, err.message.contains("empty")), (7, true));
    }

    #[test]
    fn parse_required_date_reports_row_and_column() {
        let index = make_index(&["invalid", "valid", "out_of_range"]);
        let record = csv::StringRecord::from(vec!["not-a-date", "2024/03/01", "2024/13/40"]);
        let cells = CsvRowView::new(&record, &index);
        assert_eq!(
            parse_required_date(&cells, "invalid", RowNumber::new(2))
                .unwrap_err()
                .row,
            2
        );
        assert_eq!(
            parse_required_date(&cells, "valid", RowNumber::new(1)).unwrap(),
            Date::from_calendar_date(2024, time::Month::try_from(3).unwrap(), 1).unwrap()
        );
        let err = parse_required_date(&cells, "out_of_range", RowNumber::new(9)).unwrap_err();
        assert_eq!((err.row, err.message.contains("out_of_range")), (9, true));
    }

    fn make_row<'a>(pairs: &[(&'a str, &'a str)]) -> (csv::StringRecord, HeaderIndex) {
        let record = csv::StringRecord::from_iter(pairs.iter().map(|(_, value)| *value));
        let index = HeaderIndex::new(pairs.iter().map(|(key, _)| *key));
        (record, index)
    }

    #[test]
    fn test_decode_bytes() {
        use encoding_rs::SHIFT_JIS;
        // UTF-8 バイト列はそのまま返る
        assert_eq!(decode_bytes("テスト".as_bytes()), "テスト");
        // BOM 付き UTF-8 は BOM が除去される
        assert_eq!(
            decode_bytes(b"\xEF\xBB\xBF\xE3\x83\x86\xE3\x82\xB9\xE3\x83\x88"),
            "テスト"
        );
        // Shift-JIS バイト列は UTF-8 文字列に変換される
        let (bytes, _, _) = SHIFT_JIS.encode("テスト");
        assert_eq!(decode_bytes(&bytes), "テスト");
    }

    #[test]
    fn test_parse_optional_string_row() {
        let (record, index) = make_row(&[("名前", "テスト")]);
        let row = CsvRowView::new(&record, &index);
        // 存在するカラムは値を返す
        assert_eq!(parse_optional_string(&row, "名前"), "テスト");
        // 存在しないカラムは空文字を返す
        assert_eq!(parse_optional_string(&row, "missing"), "");
    }

    #[test]
    fn test_parse_required_string_row() {
        let (record, index) = make_row(&[("名前", "テスト"), ("空欄", "")]);
        let row = CsvRowView::new(&record, &index);
        // 存在するカラムで値あり → Ok(値)
        assert_eq!(
            parse_required_string(&row, "名前", RowNumber::new(1)).unwrap(),
            "テスト"
        );
        // 空のカラム → Err(CsvRowError)
        let err = parse_required_string(&row, "空欄", RowNumber::new(2)).unwrap_err();
        assert_eq!((err.row, err.message.contains("空欄")), (2, true));
        // 存在しないカラム → Err(CsvRowError)
        let err = parse_required_string(&row, "missing", RowNumber::new(3)).unwrap_err();
        assert_eq!((err.row, err.message.contains("missing")), (3, true));
    }

    #[test]
    fn test_parse_required_number_row() {
        let (record, index) = make_row(&[("数値", "1,234"), ("空欄", ""), ("不正", "abc")]);
        let row = CsvRowView::new(&record, &index);
        // 有効な数値 "1,234" → Ok(dec!(1234))
        assert_eq!(
            parse_required_number(&row, "数値", RowNumber::new(1)).unwrap(),
            dec!(1234)
        );
        // 空文字 → Err
        let err = parse_required_number(&row, "空欄", RowNumber::new(2)).unwrap_err();
        assert_eq!((err.row, err.message.contains("空欄")), (2, true));
        // 不正な文字列 "abc" → Err
        assert_eq!(
            parse_required_number(&row, "不正", RowNumber::new(3))
                .unwrap_err()
                .row,
            3
        );
    }

    #[test]
    fn test_parse_tax_total_or_parts() {
        let total = |pairs: &[(&str, &str)]| {
            let (record, index) = make_row(pairs);
            let row = CsvRowView::new(&record, &index);
            parse_tax_total_or_parts(&row, "税額合計", "外国税", "国内税", RowNumber::new(1))
        };
        assert_eq!(
            total(&[
                ("税額合計", "3,656"),
                ("外国税", "500"),
                ("国内税", "2,031")
            ]),
            Ok(dec!(3656))
        );
        assert_eq!(
            total(&[("外国税", "500"), ("国内税", "2,031")]),
            Ok(dec!(2531))
        );
        assert_eq!(total(&[("外国税", "500")]), Ok(dec!(500)));
        assert_eq!(total(&[("国内税", "2,031")]), Ok(dec!(2031)));
        let err = total(&[("数量", "100")]).unwrap_err();
        assert_eq!((err.row, err.message.contains("税額合計")), (1, true));
    }

    #[test]
    fn test_header_index_matches_nfkc_equivalent_names() {
        // 全角/半角の括弧が違う新旧の見出しを同一視する
        let (record, index) = make_row(&[("金額（税引前）[円]", "100"), ("数量", "3")]);
        let row = CsvRowView::new(&record, &index);
        assert_eq!(row.cell("金額(税引前)[円]"), "100");
        assert_eq!(row.cell("金額（税引前）[円]"), "100");
        assert!(row.has_column("金額(税引前)[円]"));
        assert!(!row.has_column("存在しない列"));
    }

    #[test]
    fn test_resolve_col_picks_first_existing_alias() {
        let (record, index) = make_row(&[("別名B", "v")]);
        let row = CsvRowView::new(&record, &index);
        assert_eq!(row.resolve_col(&["正名", "別名B", "別名C"]), "別名B");
        // どれも無ければ先頭(欠落エラーの表示名)に倒す
        assert_eq!(row.resolve_col(&["正名", "別名C"]), "正名");
    }

    #[test]
    fn test_parse_optional_number_row() {
        let (record, index) = make_row(&[("数値", "1,234"), ("空欄", ""), ("ハイフン", "-")]);
        let row = CsvRowView::new(&record, &index);
        assert_eq!(
            parse_optional_number(&row, "数値", RowNumber::new(1)).unwrap(),
            dec!(1234)
        );
        // 空・"-"・列なしは 0
        for col in ["空欄", "ハイフン", "存在しない列"] {
            assert_eq!(
                parse_optional_number(&row, col, RowNumber::new(1)).unwrap(),
                Decimal::ZERO
            );
        }
    }

    #[test]
    fn test_parse_required_date_row() {
        let (record, index) = make_row(&[("日付", "2024/01/15"), ("不正", "not-a-date")]);
        let row = CsvRowView::new(&record, &index);
        // 有効な日付 "2024/01/15" → Ok
        assert_eq!(
            parse_required_date(&row, "日付", RowNumber::new(1)).unwrap(),
            Date::from_calendar_date(2024, time::Month::try_from(1).unwrap(), 15).unwrap()
        );
        // 不正な文字列 "not-a-date" → Err
        let err = parse_required_date(&row, "不正", RowNumber::new(2)).unwrap_err();
        assert_eq!((err.row, err.message.contains("不正")), (2, true));
    }

    #[test]
    #[ignore = "タイミング計測専用。cargo test --lib -- timing_csv_util --ignored --nocapture で実行"]
    fn timing_csv_util() {
        use encoding_rs::SHIFT_JIS;
        const ROWS: usize = 1_000;
        let csv_utf8: String = {
            let mut s = String::from("日付,銘柄コード,金額\n");
            for i in 0..ROWS {
                writeln!(
                    s,
                    "2024/{:02}/{:02},9931,{}",
                    (i % 12) + 1,
                    (i % 28) + 1,
                    i * 100
                )
                .unwrap();
            }
            s
        };
        let bytes_utf8 = csv_utf8.as_bytes();
        let (bytes_sjis_cow, _, _) = SHIFT_JIS.encode(&csv_utf8);
        let bytes_sjis = bytes_sjis_cow.into_owned();
        time_n(&format!("decode_bytes (UTF-8, {ROWS}行)"), 10, || {
            std::hint::black_box(decode_bytes(std::hint::black_box(bytes_utf8)));
        });
        time_n(
            &format!("decode_bytes (Shift-JIS フォールバック, {ROWS}行)"),
            10,
            || {
                std::hint::black_box(decode_bytes(std::hint::black_box(bytes_sjis.as_slice())));
            },
        );
        let samples = ["1,234,567", "0", "(1,000)", "3.14159", "-"];
        time_n("parse_number", 10_000, || {
            for s in &samples {
                let _ = std::hint::black_box(parse_number(std::hint::black_box(s)));
            }
        });
        let date_samples = ["2024/03/01", "2024-12-31", "2023/01/01"];
        time_n("parse_date", 10_000, || {
            for s in &date_samples {
                let _ = std::hint::black_box(parse_date(std::hint::black_box(s)));
            }
        });
    }

    #[test]
    fn test_compute_taxes() {
        let taxed =
            |account: &str| tax::compute_taxes(&account.parse().unwrap(), dec!(10000)).taxes;
        assert_eq!(taxed("NISA口座"), dec!(0));
        assert_eq!(taxed("一般口座"), dec!(0));

        assert_eq!(
            tax::compute_taxes(&"特定口座".parse().unwrap(), dec!(-500)),
            shared::tax::TaxBreakdown {
                taxes: dec!(0),
                realized_profit_and_loss_after_tax: dec!(-500),
            }
        );
    }

    fn add_thousands_separators(unsigned: &str) -> String {
        let (integer, fraction) = unsigned
            .split_once('.')
            .map_or((unsigned, None), |(i, f)| (i, Some(f)));
        let mut grouped = String::new();
        for (index, c) in integer.chars().enumerate() {
            if index > 0 && (integer.len() - index).is_multiple_of(3) {
                grouped.push(',');
            }
            grouped.push(c);
        }
        match fraction {
            Some(fraction) => format!("{grouped}.{fraction}"),
            None => grouped,
        }
    }

    proptest::proptest! {
        #[test]
        fn prop_parse_number_roundtrips_formatted_values(
            mantissa in -9_999_999_999_999i64..9_999_999_999_999i64,
            scale in 0u32..=4u32,
            with_commas in proptest::bool::ANY,
            with_parens in proptest::bool::ANY,
        ) {
            let value = Decimal::new(mantissa, scale);
            let plain = value.to_string();
            let negative = plain.starts_with('-');
            let unsigned = plain.trim_prefix('-');
            let body = if with_commas {
                add_thousands_separators(unsigned)
            } else {
                unsigned.to_string()
            };
            let input = match (negative, with_parens) {
                (_, true) => format!("({body})"),
                (true, false) => format!("-{body}"),
                (false, false) => body,
            };
            let expected = match (negative, with_parens) {
                (true, _) | (false, true) => -value.abs(),
                _ => value,
            };
            proptest::prop_assert_eq!(
                parse_number(&input).unwrap(),
                expected.normalize(),
                "input={}",
                input
            );
        }

        #[test]
        fn prop_parse_number_matches_naive_model_or_errors(input in ".*") {
            let naive = {
                let trimmed = input.trim();
                let inner = trimmed.strip_circumfix('(', ')');
                let (negative, body) = inner.map_or((false, trimmed), |s| (true, s));
                let sanitized = body.replace(',', "");
                sanitized
                    .parse::<Decimal>()
                    .ok()
                    .map(|v| if negative { -v } else { v })
            };
            let result = parse_number(&input);
            match (result, naive) {
                (Ok(actual), Some(expected)) => {
                    proptest::prop_assert_eq!(actual, expected.normalize(), "input={}", input);
                }
                // "-" と空文字だけは実装が 0 を返すが素朴モデルは失敗する
                (Ok(actual), None) => {
                    let trimmed = input.trim();
                    proptest::prop_assert!(
                        trimmed.is_empty() || trimmed == "-",
                        "input={} が Ok なのに素朴モデルは失敗した: actual={}",
                        input,
                        actual
                    );
                }
                (Err(_), Some(_)) => {
                    // Decimal::from_str の受理域は .parse::<Decimal>() と同一のはず
                    panic!("input={input} が Err なのに素朴モデルは成功した");
                }
                (Err(_), None) => {}
            }
        }

        #[test]
        fn prop_compute_taxes_invariants(
            account in "[特定一般NISA口座 ]{1,12}",
            mantissa in -9_999_999_999_999i64..9_999_999_999_999i64,
            scale in 0u32..=3u32,
        ) {
            let account: Account = account.parse().unwrap();
            let pnl = Decimal::new(mantissa, scale);
            let breakdown = tax::compute_taxes(&account, pnl);
            proptest::prop_assert!(breakdown.taxes >= Decimal::ZERO);
            proptest::prop_assert_eq!(
                breakdown.taxes + breakdown.realized_profit_and_loss_after_tax,
                pnl
            );
            if !account.is_specific() || pnl <= Decimal::ZERO {
                proptest::prop_assert_eq!(breakdown.taxes, Decimal::ZERO);
            } else {
                proptest::prop_assert_eq!(breakdown.taxes, (pnl * dec!(0.20315)).floor());
            }
        }

        #[test]
        fn prop_parse_date_accepts_valid_and_rejects_invalid(
            year in 1970i32..2100i32,
            month in 1u32..=12u32,
            day in 1u32..=31u32,
            slash in proptest::bool::ANY,
        ) {
            let separator = if slash { "/" } else { "-" };
            let input = format!("{year:04}{separator}{month:02}{separator}{day:02}");
            let days_in_month = match month {
                1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                4 | 6 | 9 | 11 => 30,
                2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
                2 => 28,
                _ => unreachable!(),
            };
            if day <= days_in_month {
                proptest::prop_assert_eq!(
                    parse_date(&input).unwrap(),
                    Date::from_calendar_date(year, time::Month::try_from(u8::try_from(month).unwrap()).unwrap(), u8::try_from(day).unwrap()).unwrap(),
                    "input={}",
                    input
                );
            } else {
                proptest::prop_assert!(parse_date(&input).is_err(), "input={}", input);
            }
        }

        #[test]
        fn prop_decode_bytes_utf8_roundtrip(input in ".*") {
            let expected = input.trim_prefix('\u{FEFF}').to_string();
            proptest::prop_assert_eq!(decode_bytes(input.as_bytes()), expected);
            let with_bom = format!("\u{FEFF}{input}");
            proptest::prop_assert_eq!(decode_bytes(with_bom.as_bytes()), input);
        }
    }
}
