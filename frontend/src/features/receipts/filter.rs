use crate::features::receipts::{ReceiptRow, ReceiptsTab};
use crate::support::list_search;
use crate::support::list_search::{DateMatch, SearchOption};
use crate::support::period::Period;
use crate::ui::labels;
use shared::normalize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchKey {
    Securities,
    Products,
    Accounts,
    Date,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SelectedQueries {
    pub securities: String,
    pub years: String,
    pub products: String,
    pub accounts: Vec<String>,
    pub period: Period,
}

impl SelectedQueries {
    pub(super) fn set(&mut self, key: SearchKey, value: String) {
        match key {
            SearchKey::Securities => self.securities = value,
            SearchKey::Products => self.products = value,
            SearchKey::Accounts => list_search::toggle_choice(&mut self.accounts, value),
            SearchKey::Date => self.period.set_date_query(value),
        }
    }

    pub const fn is_empty(&self) -> bool {
        self.securities.is_empty()
            && self.years.is_empty()
            && self.products.is_empty()
            && self.accounts.is_empty()
            && self.period.query.is_empty()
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
    [queries.securities.as_str(), queries.products.as_str()]
        .into_iter()
        .map(|value| value.trim_matches(list_search::is_js_whitespace))
        .filter(|value| !value.is_empty())
        .map(format_query_token)
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceiptSearch {
    pub query: String,
    pub selected_queries: SelectedQueries,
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
            selected_queries: SelectedQueries {
                period: Period::new(has_years),
                ..Default::default()
            },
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
        let should_toggle_off =
            key == SearchKey::Products && self.selected_queries.products == value;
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

    pub fn clear(&mut self, has_years: bool) {
        *self = Self::new(has_years);
    }

    pub fn clear_visible(&mut self, has_years: bool, keep_period: bool) {
        if keep_period {
            self.set_securities_query(String::new());
            self.clear_key(SearchKey::Accounts, has_years);
            self.clear_key(SearchKey::Products, has_years);
        } else {
            self.clear(has_years);
        }
    }

    pub fn clear_key(&mut self, key: SearchKey, has_years: bool) {
        if key == SearchKey::Date {
            self.selected_queries.period = Period::new(has_years);
        } else {
            self.selected_queries.set(key, String::new());
        }
        self.rebuild_query();
    }

    pub fn set_securities_query(&mut self, query: String) {
        self.selected_queries.set(SearchKey::Securities, query);
        self.rebuild_query();
    }

    pub(crate) fn rebuild_query(&mut self) {
        self.query = build_combined_query(&self.selected_queries);
    }

    pub(super) fn review_rows(&self, tab: ReceiptsTab, rows: &[ReceiptRow]) -> Vec<ReceiptRow> {
        let mut filters = self.clone();
        filters.selected_queries.period = Period::default();
        filters.selected_queries.years.clear();
        filters.filter_rows(tab, rows)
    }

    pub(crate) fn filter_rows(&self, tab: ReceiptsTab, rows: &[ReceiptRow]) -> Vec<ReceiptRow> {
        let selected = &self.selected_queries;
        let periods = [selected.period.query.as_str(), selected.years.as_str()];
        let product =
            normalize::normalize_display_name(selected.products.trim_matches('"')).to_lowercase();
        let mut filtered = filter_receipts(tab, rows, &self.query);
        filtered.retain(|row| {
            periods.iter().all(|period| {
                period.is_empty()
                    || DateMatch::ALL
                        .iter()
                        .any(|kind| kind.matches(row.date(), period))
            }) && list_search::account_matches(Some(row.account()), &selected.accounts)
                && (product.is_empty()
                    || normalize::normalize_display_name(row.product()).to_lowercase() == product)
        });
        filtered
    }
}

/// 並べ替え順。資産管理の SortOrder と同じ考え方で、
/// 新しい順が Desc、古い順が Asc に対応する
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
        labels::SortKind::Date.order_label(matches!(self, Self::Newest))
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
    pub products: Vec<SearchOption>,
    pub accounts: Vec<SearchOption>,
    pub years: Vec<SearchOption>,
    pub dates: bool,
}

pub fn filter_receipts(tab: ReceiptsTab, rows: &[ReceiptRow], query: &str) -> Vec<ReceiptRow> {
    list_search::filter_by_config_with(
        rows,
        query,
        &tab.filter_config(),
        ReceiptRow::fund_alias_matches,
    )
    .into_iter()
    .cloned()
    .collect()
}

pub fn search_categories(tab: ReceiptsTab, rows: &[ReceiptRow]) -> SearchCategories {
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
        products: if tab.product_category() {
            let mut sorted: Vec<_> = rows.iter().collect();
            sorted.sort_by_key(|row| std::cmp::Reverse(row.date()));
            to_options(list_search::get_unique_values(&sorted, |row| row.product()))
        } else {
            vec![]
        },
        accounts: if tab.account_category() {
            to_options(list_search::account_options(
                rows.iter().map(ReceiptRow::account),
            ))
        } else {
            vec![]
        },
        years: list_search::create_year_options(rows, ReceiptRow::date),
        dates: true,
    }
}

#[cfg(test)]
pub(crate) mod tests;
