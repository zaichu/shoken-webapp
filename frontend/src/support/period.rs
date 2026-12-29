use crate::support::list_search::SearchOption;
use crate::ui::labels;
use serde::{Deserialize, Serialize};
use shared::normalize::normalize_display_name;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Period {
    #[serde(default)]
    pub follows_current_year: bool,
    pub query: String,
    pub date_segment: DateSegment,
    pub date_inputs: DateInputs,
    pub date_all: bool,
}

impl Default for Period {
    fn default() -> Self {
        Self::new(true)
    }
}

impl Period {
    pub fn current_year(year: i32) -> Self {
        let mut period = Self::default();
        period.select_year(year.to_string());
        period.follows_current_year = true;
        period
    }

    pub fn query_for_year(&self, year: i32) -> String {
        if self.follows_current_year {
            year.to_string()
        } else {
            self.query.clone()
        }
    }

    pub fn new(has_years: bool) -> Self {
        Self {
            follows_current_year: false,
            query: String::new(),
            date_segment: if has_years {
                DateSegment::Year
            } else {
                DateSegment::Month
            },
            date_inputs: DateInputs::default(),
            date_all: true,
        }
    }

    pub fn change_date_segment(&mut self, segment: DateSegment) {
        self.follows_current_year = false;
        self.date_all = false;
        if self.date_segment == segment {
            return;
        }
        let previous = self.date_segment;
        self.date_segment = segment;
        if matches!(
            (previous, segment),
            (DateSegment::Year, DateSegment::Month) | (DateSegment::Month, DateSegment::Year)
        ) {
            self.date_inputs.month_value.clear();
            self.query.clone_from(&self.date_inputs.year_value);
        } else {
            self.date_inputs = DateInputs::default();
            self.query.clear();
        }
    }

    pub fn select_year(&mut self, value: String) {
        self.date_inputs.year_value = value;
        self.update_year_query();
    }

    pub fn select_month(&mut self, value: String, years: &[SearchOption]) {
        self.date_inputs.month_value = value;
        self.update_month_query(years);
    }

    fn update_month_query(&mut self, years: &[SearchOption]) {
        if !self.date_inputs.month_value.is_empty() && self.date_inputs.year_value.is_empty() {
            let Some(latest) = years.first() else {
                *self = Self::new(false);
                return;
            };
            self.date_inputs.year_value.clone_from(&latest.value);
        }
        self.update_year_query();
    }

    fn update_year_query(&mut self) {
        self.follows_current_year = false;
        let year = &self.date_inputs.year_value;
        let month = &self.date_inputs.month_value;
        self.date_all = false;
        self.query =
            if self.date_segment == DateSegment::Month && !year.is_empty() && !month.is_empty() {
                format!("{year}-{month}")
            } else {
                year.clone()
            };
    }

    pub fn set_date_query(&mut self, value: String) {
        self.follows_current_year = false;
        self.date_all = false;
        self.query = value;
        self.normalize_range();
    }

    pub fn normalize_for_apply(&mut self, years: &[SearchOption]) {
        if self.date_all {
            return;
        }
        match self.date_segment {
            DateSegment::Month => self.update_month_query(years),
            DateSegment::Range => self.normalize_range(),
            DateSegment::Year | DateSegment::Date => {}
        }
    }

    pub fn normalize_range(&mut self) {
        let Some((start, end)) = self.query.split_once("..") else {
            return;
        };
        self.date_segment = DateSegment::Range;
        let (start, end) = if !start.is_empty() && !end.is_empty() && start > end {
            (end, start)
        } else {
            (start, end)
        };
        start.clone_into(&mut self.date_inputs.range_start);
        end.clone_into(&mut self.date_inputs.range_end);
        self.update_range_query();
    }

    pub fn update_range_query(&mut self) {
        self.follows_current_year = false;
        self.date_all = false;
        self.query = build_range_query(&self.date_inputs.range_start, &self.date_inputs.range_end);
    }
}
pub(crate) fn date_tag_text(value: &str) -> String {
    if let Some((start, end)) = value.split_once("..") {
        let (start, end) = (date_part_text(start), date_part_text(end));
        return match (start.is_empty(), end.is_empty()) {
            (true, _) => labels::receipt_range_until(&end),
            (_, true) => labels::receipt_range_from(&start),
            (false, false) => labels::receipt_range_between(&start, &end),
        };
    }
    date_part_text(value)
}

fn date_part_text(value: &str) -> String {
    if value.len() == 4 {
        labels::receipt_year_label(value)
    } else {
        group_label(value)
    }
}

// 検索語が銘柄名・口座などに一致したグループはキーが日付形にならない
pub(crate) fn is_date_group_key(key: &str) -> bool {
    (key.len() == 7 || key.len() == 10)
        && key.bytes().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

pub(crate) fn group_label(key: &str) -> String {
    if !is_date_group_key(key) {
        return normalize_display_name(key);
    }
    let parts: Vec<_> = key.split('-').collect();
    match parts.as_slice() {
        [year, month, day] => labels::receipt_year_month_day_label(
            year,
            month.parse::<u32>().unwrap_or(0),
            day.parse::<u32>().unwrap_or(0),
        ),
        [year, month] => labels::receipt_year_month_label(year, month.parse::<u32>().unwrap_or(0)),
        _ => key.to_string(),
    }
}

#[cfg(test)]
mod tests;
