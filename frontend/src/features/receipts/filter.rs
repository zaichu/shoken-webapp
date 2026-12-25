use crate::features::receipts::{ReceiptRow, ReceiptsTab};
use crate::support::list_search;
use crate::support::list_search::support;
use crate::support::list_search::{DateMatch, SearchOption};
use crate::ui::badge;
use crate::ui::labels;
use shared::normalize;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchKey {
    Securities,
    Years,
    Products,
    Accounts,
    Date,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectedQueries {
    pub securities: String,
    pub years: String,
    pub products: String,
    pub accounts: String,
    pub date: String,
}

impl SelectedQueries {
    pub fn get(&self, key: SearchKey) -> &str {
        match key {
            SearchKey::Securities => &self.securities,
            SearchKey::Years => &self.years,
            SearchKey::Products => &self.products,
            SearchKey::Accounts => &self.accounts,
            SearchKey::Date => &self.date,
        }
    }

    fn set(&mut self, key: SearchKey, value: String) {
        match key {
            SearchKey::Securities => self.securities = value,
            SearchKey::Years => self.years = value,
            SearchKey::Products => self.products = value,
            SearchKey::Accounts => self.accounts = value,
            SearchKey::Date => self.date = value,
        }
    }

    pub const fn is_empty(&self) -> bool {
        self.securities.is_empty()
            && self.years.is_empty()
            && self.products.is_empty()
            && self.accounts.is_empty()
            && self.date.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateSegment {
    Year,
    Month,
    Date,
    Range,
}

impl DateSegment {
    pub const fn value(self) -> &'static str {
        match self {
            Self::Year => labels::PERIOD_YEAR,
            Self::Month => labels::PERIOD_YEAR_MONTH,
            Self::Date => labels::PERIOD_DAY,
            Self::Range => labels::PERIOD_RANGE,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DateInputs {
    pub year_value: String,
    pub month_value: String,
    pub date_value: String,
    pub range_start: String,
    pub range_end: String,
}

fn build_range_query(start: &str, end: &str) -> String {
    if start.is_empty() && end.is_empty() {
        String::new()
    } else {
        format!("{start}..{end}")
    }
}

fn format_query_token(value: &str) -> String {
    let trimmed = value.trim_matches(list_search::is_js_whitespace);
    if trimmed.chars().any(list_search::is_js_whitespace) {
        format!("\"{}\"", trimmed.replace('"', "\\\""))
    } else {
        trimmed.to_string()
    }
}

fn build_combined_query(queries: &SelectedQueries) -> String {
    [
        SearchKey::Securities,
        SearchKey::Products,
        SearchKey::Accounts,
    ]
    .into_iter()
    .map(|key| queries.get(key).trim_matches(list_search::is_js_whitespace))
    .filter(|value| !value.is_empty())
    .map(format_query_token)
    .collect::<Vec<_>>()
    .join(" ")
}

const fn initial_date_segment(has_years: bool) -> DateSegment {
    if has_years {
        DateSegment::Year
    } else {
        DateSegment::Month
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceiptSearch {
    pub query: String,
    pub selected_queries: SelectedQueries,
    pub date_segment: DateSegment,
    pub date_inputs: DateInputs,
    /// 期間なしで絞り込む「すべて」の状態。date_segment には最後に使った種別を残し、
    /// 「すべて」と「年」のどちらを選んだかを一意に保つ
    pub date_all: bool,
}

impl Default for ReceiptSearch {
    fn default() -> Self {
        Self::new(true)
    }
}

impl ReceiptSearch {
    pub fn new(has_years: bool) -> Self {
        Self {
            query: String::new(),
            selected_queries: SelectedQueries::default(),
            date_segment: initial_date_segment(has_years),
            date_inputs: DateInputs::default(),
            date_all: true,
        }
    }

    #[cfg(test)]
    pub const fn is_default(&self) -> bool {
        self.query.is_empty() && self.selected_queries.is_empty()
    }

    pub const fn has_any_filter(&self) -> bool {
        !self.query.is_empty() || !self.selected_queries.is_empty()
    }

    pub fn select_quick(&mut self, key: SearchKey, value: String) {
        let should_toggle_off = matches!(key, SearchKey::Products | SearchKey::Accounts)
            && self.selected_queries.get(key) == value;
        self.selected_queries.set(
            key,
            if value.is_empty() || should_toggle_off {
                String::new()
            } else {
                value
            },
        );
        self.rebuild_query();
    }

    pub fn change_date_segment(&mut self, segment: DateSegment) {
        self.date_all = false;
        if self.date_segment == segment {
            return;
        }
        self.date_segment = segment;
        self.date_inputs = DateInputs::default();
        self.selected_queries.date.clear();
    }

    pub fn select_year(&mut self, value: String) {
        self.date_all = false;
        self.date_inputs.year_value.clone_from(&value);
        // 年月ピッカーでは選択中の月を保ったまま年だけ差し替える。
        // 年未選択なら月だけでは期間を作れないので日付条件は空にする
        let month = self.date_inputs.month_value.clone();
        if self.date_segment == DateSegment::Month && !value.is_empty() && !month.is_empty() {
            self.set_date_query(format!("{value}-{month}"));
        } else {
            self.set_date_query(value);
        }
    }

    pub fn clear(&mut self, has_years: bool) {
        *self = Self::new(has_years);
    }

    pub fn clear_key(&mut self, key: SearchKey, has_years: bool) {
        self.selected_queries.set(key, String::new());
        if key == SearchKey::Date {
            self.date_segment = initial_date_segment(has_years);
            self.date_inputs = DateInputs::default();
            self.date_all = true;
        }
        self.rebuild_query();
    }

    pub fn set_securities_query(&mut self, query: String) {
        self.selected_queries.set(SearchKey::Securities, query);
        self.rebuild_query();
    }

    pub fn set_date_query(&mut self, value: String) {
        self.date_all = false;
        self.selected_queries.date = value;
    }

    pub fn update_range_query(&mut self) {
        self.date_all = false;
        self.selected_queries.date =
            build_range_query(&self.date_inputs.range_start, &self.date_inputs.range_end);
    }

    pub(crate) fn rebuild_query(&mut self) {
        self.query = build_combined_query(&self.selected_queries);
    }

    pub(crate) fn filter_rows(&self, tab: ReceiptsTab, rows: &[ReceiptRow]) -> Vec<ReceiptRow> {
        let selected = &self.selected_queries;
        let periods = [
            selected.get(SearchKey::Date),
            selected.get(SearchKey::Years),
        ];
        let account =
            normalize::normalize_display_name(selected.accounts.trim_matches('"')).to_lowercase();
        let product =
            normalize::normalize_display_name(selected.products.trim_matches('"')).to_lowercase();
        let mut filtered = filter_receipts(tab, rows, &self.query);
        filtered.retain(|row| {
            periods.iter().all(|period| {
                period.is_empty()
                    || DateMatch::ALL
                        .iter()
                        .any(|kind| kind.matches(row.date(), period))
            }) && (account.is_empty()
                || normalize::normalize_display_name(row.account()).to_lowercase() == account)
                && (product.is_empty()
                    || normalize::normalize_display_name(row.product()).to_lowercase() == product)
        });
        filtered
    }
}

/// 並べ替え順。資産管理の SortOrder と同じ考え方で、
/// 新しい順が Desc、古い順が Asc に対応する
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReceiptSortOrder {
    #[default]
    Newest,
    Oldest,
}

impl ReceiptSortOrder {
    pub(crate) const fn reversed(self) -> Self {
        match self {
            Self::Newest => Self::Oldest,
            Self::Oldest => Self::Newest,
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Newest => labels::SORT_NEWEST_FIRST,
            Self::Oldest => labels::SORT_OLDEST_FIRST,
        }
    }

    pub(crate) const fn value(self) -> &'static str {
        match self {
            Self::Newest => "newest",
            Self::Oldest => "oldest",
        }
    }

    pub(crate) fn from_value(value: &str) -> Option<Self> {
        match value {
            "newest" => Some(Self::Newest),
            "oldest" => Some(Self::Oldest),
            _ => None,
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SearchCategories {
    pub securities: Vec<SearchOption>,
    pub products: Vec<SearchOption>,
    pub accounts: Vec<SearchOption>,
    pub years: Vec<SearchOption>,
    pub dates: bool,
}

pub fn filter_receipts(tab: ReceiptsTab, rows: &[ReceiptRow], query: &str) -> Vec<ReceiptRow> {
    list_search::filter_by_config(rows, query, &tab.filter_config())
        .into_iter()
        .cloned()
        .collect()
}

pub fn search_categories(tab: ReceiptsTab, rows: &[ReceiptRow]) -> SearchCategories {
    let mut sorted = rows.to_vec();
    sorted.sort_by(|a, b| b.date().cmp(a.date()));
    let to_options = |values: Vec<String>| {
        values
            .into_iter()
            .map(|value| SearchOption {
                label: value.clone(),
                value,
            })
            .collect()
    };
    SearchCategories {
        securities: {
            let mut seen = HashSet::new();
            support::create_search_options(
                &sorted,
                ReceiptRow::code,
                ReceiptRow::name,
                true,
                Some(ReceiptRow::date),
            )
            .into_iter()
            .map(|mut option| {
                option.label = normalize::normalize_display_name(&option.label);
                option.value = normalize::normalize_display_name(&option.value);
                option
            })
            // 全角・半角だけ違う名前は同じ選択肢にまとめる(絞り込み・グループ化も正規化後の値で一致する)
            .filter(|option| seen.insert(option.value.clone()))
            .collect()
        },
        products: if tab.product_category() {
            to_options(list_search::get_unique_values(&sorted, ReceiptRow::product))
        } else {
            vec![]
        },
        accounts: if tab.account_category() {
            list_search::get_unique_values(&sorted, ReceiptRow::account)
                .into_iter()
                .map(|value| SearchOption {
                    label: badge::account_display_name(&value).to_string(),
                    value,
                })
                .collect()
        } else {
            vec![]
        },
        years: list_search::create_year_options(&sorted, ReceiptRow::date),
        dates: true,
    }
}

pub fn column_order(tab: ReceiptsTab, rows: &[ReceiptRow], query: &str) -> Vec<usize> {
    let base: Vec<_> = (0..tab.columns().len()).collect();
    support::reorder_columns_by_search(&base, rows, query, tab.reorder_rules(), tab.reorder_fixed())
}

/// 検索に一致して前に出す列。column_order と同じ規則で最初に一致したもの
/// 検索で前に出した列は狭い画面でも隠さないため Core 扱いにする
pub fn promoted_column(tab: ReceiptsTab, rows: &[ReceiptRow], query: &str) -> Option<usize> {
    if query.is_empty() {
        return None;
    }
    let query = normalize::normalize_display_name(query).to_lowercase();
    tab.reorder_rules()
        .iter()
        .find(|rule| rows.iter().any(|row| (rule.matches)(row, &query)))
        .map(|rule| rule.column_key)
}

#[cfg(test)]
pub(crate) mod tests;
