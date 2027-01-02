pub(crate) mod group_key;
pub(crate) mod support;

use crate::ui::labels;
use rust_decimal::Decimal;
use shared::normalize::normalize_display_name;
use std::collections::{BTreeSet, HashSet};

type StringFieldFn<T> = fn(&T) -> &str;
type AmountFieldFn<T> = fn(&T) -> Decimal;

/// 日付欄の検索で受け付ける書き方
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateMatch {
    Year,
    YearMonth,
    Date,
    Range,
}

impl DateMatch {
    pub const ALL: [Self; 4] = [Self::Year, Self::YearMonth, Self::Date, Self::Range];

    pub(crate) fn matches(self, date: &str, query: &str) -> bool {
        match self {
            Self::Year => matches_year(date, query),
            Self::YearMonth => matches_year_month(date, query),
            Self::Date => matches_date(date, query),
            Self::Range => matches_date_range(date, query),
        }
    }
}

pub struct FilterConfig<T> {
    pub string_fields: Option<Vec<StringFieldFn<T>>>,
    pub partial_string_fields: Option<Vec<StringFieldFn<T>>>,
    pub date_field: Option<StringFieldFn<T>>,
    pub date_matches: Vec<DateMatch>,
    pub amount_fields: Option<Vec<AmountFieldFn<T>>>,
}

/// 検索クエリとして受理する銘柄コードの条件。空・記号（`.` を除く）・全角は不可
pub(crate) fn is_searchable_code(code: &str) -> bool {
    !code.is_empty()
        && code
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '.')
}

/// 単数APIで直接引くのは完全なコードらしい入力だけにする。
/// 英字を含む断片や4桁未満の数字は候補検索に回す(単数APIは完全一致のみのため)
pub(crate) fn is_single_stock_query(query: &str) -> bool {
    if !is_searchable_code(query) {
        return false;
    }
    if query.contains('.') {
        return true;
    }
    if query.chars().any(|c| c.is_ascii_alphabetic()) {
        return query.len() == 4;
    }
    query.chars().all(|c| c.is_ascii_digit()) && query.len() >= 4
}

pub(crate) const fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'
            ..='\u{000D}'
                | '\u{0020}'
                | '\u{00A0}'
                | '\u{1680}'
                | '\u{2000}'..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

const fn is_js_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// 先頭が空白に当たるまでを1トークンとして切り出す
fn unquoted_token(query: &str, start: usize) -> (String, usize) {
    let mut end = start;
    while let Some(c) = query[end..].chars().next() {
        if is_js_whitespace(c) {
            break;
        }
        end += c.len_utf8();
    }
    (query[start..end].to_string(), end)
}

fn parse_quoted_token(query: &str, mut index: usize) -> Option<(String, usize)> {
    let mut token = String::new();

    while index < query.len() {
        let current = query[index..].chars().next()?;
        if current == '"' {
            return Some((token, index + current.len_utf8()));
        }
        if current == '\\' {
            let escaped_index = index + current.len_utf8();
            let escaped = query[escaped_index..].chars().next()?;
            if is_js_line_terminator(escaped) {
                return None;
            }
            token.push(current);
            token.push(escaped);
            index = escaped_index + escaped.len_utf8();
            continue;
        }
        token.push(current);
        index += current.len_utf8();
    }

    None
}

fn normalize_search_token(raw_token: &str) -> Option<String> {
    // 表示名は半角化して出すので、入力側も揃えてから比較する
    let token = normalize_display_name(raw_token)
        .replace(r#"\""#, "\"")
        .trim_matches(is_js_whitespace)
        .to_lowercase();
    if token.is_empty() {
        return None;
    }

    let label = token.strip_suffix(':').or_else(|| token.strip_suffix('：'));
    if let Some(code) = label.filter(|code| {
        !code.is_empty()
            && code
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte.is_ascii_lowercase())
    }) {
        return Some(code.to_string());
    }

    Some(token)
}

pub fn parse_search_tokens(query: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut index = 0;

    while index < query.len() {
        while let Some(current) = query[index..].chars().next() {
            if !is_js_whitespace(current) {
                break;
            }
            index += current.len_utf8();
        }
        if index == query.len() {
            break;
        }

        let start = index;
        let Some(current) = query[index..].chars().next() else {
            break;
        };
        let (raw_token, next_index) = if current == '"' {
            parse_quoted_token(query, index + current.len_utf8())
                .unwrap_or_else(|| unquoted_token(query, start))
        } else {
            unquoted_token(query, start)
        };
        index = next_index;

        let Some(token) = normalize_search_token(&raw_token) else {
            continue;
        };
        tokens.push(token);
    }

    tokens
}

pub(crate) fn is_valid_iso_date(value: &str) -> bool {
    shared::format::is_valid_iso_date(value)
}

fn matches_year(date: &str, query: &str) -> bool {
    if date.len() < 4 {
        return false;
    }
    &date[..4] == query
}

fn matches_year_month(date: &str, query: &str) -> bool {
    if date.len() < 7 {
        return false;
    }
    &date[..7] == query
}

fn matches_date(date: &str, query: &str) -> bool {
    date == query
}

fn matches_date_range(date: &str, query: &str) -> bool {
    let Some(sep_idx) = query.find("..") else {
        return false;
    };
    let start = &query[..sep_idx];
    let end = &query[sep_idx + 2..];
    if !start.is_empty() && !is_valid_iso_date(start) {
        return false;
    }
    if !end.is_empty() && !is_valid_iso_date(end) {
        return false;
    }
    if start.is_empty() && end.is_empty() {
        return false;
    }
    if !start.is_empty() && !end.is_empty() && start > end {
        return false;
    }
    if !start.is_empty() && !end.is_empty() {
        date >= start && date <= end
    } else if !start.is_empty() {
        date >= start
    } else {
        date <= end
    }
}

fn matches_token<T>(item: &T, token: &str, config: &FilterConfig<T>) -> bool {
    if let Some(string_fields) = &config.string_fields {
        for getter in string_fields {
            if normalize_display_name(getter(item)).to_lowercase() == token {
                return true;
            }
        }
    }

    if let Some(partial_string_fields) = &config.partial_string_fields {
        for getter in partial_string_fields {
            if normalize_display_name(getter(item))
                .to_lowercase()
                .contains(token)
            {
                return true;
            }
        }
    }

    if let Some(date_field) = config.date_field {
        let date = date_field(item);
        if config
            .date_matches
            .iter()
            .any(|date_match| date_match.matches(date, token))
        {
            return true;
        }
    }

    if let Some(amount_fields) = &config.amount_fields {
        for getter in amount_fields {
            if getter(item).to_string().contains(token) {
                return true;
            }
        }
    }

    false
}

pub fn filter_by_config<'a, T>(data: &'a [T], query: &str, config: &FilterConfig<T>) -> Vec<&'a T> {
    filter_by_config_with(data, query, config, |_, _| false)
}

pub(crate) fn filter_by_config_with<'a, T>(
    data: &'a [T],
    query: &str,
    config: &FilterConfig<T>,
    matches_alias: impl Fn(&T, &str) -> bool,
) -> Vec<&'a T> {
    let trimmed = query.trim_matches(is_js_whitespace);
    if trimmed.is_empty() {
        return data.iter().collect();
    }

    let tokens = parse_search_tokens(trimmed);
    if tokens.is_empty() {
        return data.iter().collect();
    }

    data.iter()
        .filter(|item| {
            tokens
                .iter()
                .all(|token| matches_token(*item, token, config) || matches_alias(*item, token))
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchOption {
    pub value: String,
    pub label: String,
}

pub(crate) fn account_name(account: Option<&str>) -> &str {
    crate::ui::badge::account_display_name(crate::ui::format::account_or_unassigned(account))
}

pub(crate) fn account_options<'a>(accounts: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut values: Vec<_> = accounts
        .into_iter()
        .map(|value| account_name(Some(value)))
        .collect();
    values.sort_unstable_by_key(|&value| {
        let rank = match value {
            labels::ACCOUNT_SPECIFIC => 0,
            labels::ACCOUNT_GENERAL => 1,
            labels::ACCOUNT_SPECIFIC_GENERAL => 2,
            crate::csv_input::ACCOUNT_NISA_SHORT => 3,
            labels::ACCOUNT_NISA_GROWTH => 4,
            labels::ACCOUNT_NISA_TSUMITATE => 5,
            labels::ACCOUNT_OLD_NISA => 6,
            labels::ACCOUNT_UNDECIDED | labels::ACCOUNT_UNASSIGNED => 8,
            _ => 7,
        };
        (rank, value)
    });
    values.dedup();
    values.into_iter().map(str::to_owned).collect()
}

pub(crate) fn account_matches(account: Option<&str>, selected: &[String]) -> bool {
    selected.is_empty() || selected.iter().any(|item| item == account_name(account))
}

pub(crate) fn toggle_choice(list: &mut Vec<String>, value: String) {
    if value.is_empty() {
        list.clear();
    } else if let Some(index) = list.iter().position(|item| *item == value) {
        list.remove(index);
    } else {
        list.push(value);
    }
}

pub fn create_year_options<T>(data: &[T], date_getter: impl Fn(&T) -> &str) -> Vec<SearchOption> {
    data.iter()
        .filter_map(|item| date_getter(item).get(..4))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .rev()
        .map(|year| SearchOption {
            value: year.to_string(),
            label: labels::receipt_year_label(year),
        })
        .collect()
}

pub fn get_unique_values<T>(data: &[T], getter: impl Fn(&T) -> &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();

    for item in data {
        let value = getter(item);
        let trimmed = value.trim_matches(is_js_whitespace);
        if !trimmed.is_empty() && seen.insert(value) {
            result.push(value.to_string());
        }
    }

    result
}

#[cfg(test)]
mod tests;
