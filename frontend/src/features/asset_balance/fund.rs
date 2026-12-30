//! 投資信託の保有残高。国内株式(資産残高)と同じ画面に乗せるため、
//! 行の読み出し・絞り込み・並べ替え・合計はここにまとめる

use super::model;
use super::portfolio;
use super::portfolio::{SortOrder, SortTarget};
use crate::api::dto::{FundBalance, FundPriceSource};
use crate::features::dividend_per_share::{self, DividendMaps};
use crate::support::csv_flow::CsvChunking;
use crate::ui::{format, labels};
use rust_decimal::Decimal;
use shared::value::Account;
use std::collections::{HashMap, HashSet};

pub const FUND_LIST_PATH: &str = "/api/v1/fund-balances";
pub const FUND_PREVIEW_PATH: &str = "/api/v1/fund-balance-import-validations";
pub const FUND_IMPORT_PATH: &str = "/api/v1/fund-balance-imports";

// 証券会社の前置き行数は口座種別で変わるため、見出し行で判定する。
// Replace 型なので import は単一リクエストのまま
pub const FUND_CSV_CHUNKING: CsvChunking = CsvChunking {
    header_lines: 6,
    import_chunked: false,
    preview_chunked: true,
    header_marker: Some(labels::FUND_KIND),
};

/// 資産管理で扱う保有の種別。一覧の切り替えと CSV の判別に使う
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AssetKind {
    #[default]
    All,
    Stock,
    Fund,
}

impl AssetKind {
    pub(crate) const ALL: [Self; 3] = [Self::All, Self::Stock, Self::Fund];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::All => labels::ALL,
            Self::Stock => labels::DOMESTIC_STOCK,
            Self::Fund => labels::MUTUAL_FUND,
        }
    }

    /// タブの testid など機械向けの値
    pub(crate) const fn value(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Stock => "stock",
            Self::Fund => "fund",
        }
    }

    /// タブの件数付き表示。件数が未確定(読み込み中・取得失敗)のときは件数を付けない
    pub(crate) fn tab_label(self, total: Option<usize>) -> String {
        total.map_or_else(
            || self.label().to_string(),
            |total| labels::tab_with_count(self.label(), total),
        )
    }

    /// 開いている URL の `?tab=` が有効なときだけタブを返す。
    /// 再読み込み・共有・戻る/進むで同じタブを開くために使う
    pub(crate) fn url_kind() -> Option<Self> {
        let values = Self::ALL.map(Self::value);
        crate::ui::underline_tabs::url_tab_index(&values).map(|index| Self::ALL[index])
    }
}

/// 一覧行
pub(crate) type FundBalanceRow = FundBalance;

pub(super) struct FundCourses {
    by_account: HashMap<(String, Account), HashSet<Option<String>>>,
    total_rows: usize,
}

impl FundCourses {
    pub(super) fn new(rows: &[FundBalanceRow]) -> Self {
        let mut courses = Self {
            by_account: HashMap::new(),
            total_rows: rows.len(),
        };
        for row in rows {
            if let Some(key) =
                dividend_per_share::fund_distribution_key(&row.fund_name, row.account.as_str())
            {
                courses
                    .by_account
                    .entry(key)
                    .or_default()
                    .insert(row.dividends_course.clone());
            }
        }
        courses
    }

    pub(super) fn view(&self, row: &FundBalanceRow) -> FundView {
        let mut view = self::fund_view(row);
        view.multiple_courses =
            dividend_per_share::fund_distribution_key(&view.name, &view.account)
                .and_then(|key| self.by_account.get(&key))
                .is_some_and(|courses| courses.len() > 1);
        view
    }

    pub(super) fn views(&self, rows: &[FundBalanceRow]) -> Vec<FundView> {
        rows.iter().map(|row| self.view(row)).collect()
    }

    pub(super) fn is_partial(&self, selected: &[FundBalanceRow]) -> bool {
        selected.len() < self.total_rows
            && Self::new(selected).by_account.iter().any(|(key, courses)| {
                self.by_account
                    .get(key)
                    .is_some_and(|all| courses.len() < all.len())
            })
    }

    pub(super) fn distributions(
        &self,
        selected: &[FundBalanceRow],
        maps: &DividendMaps,
    ) -> Option<Decimal> {
        if self.is_partial(selected) {
            return None;
        }
        dividend_per_share::filtered_fund_distributions(
            selected
                .iter()
                .map(|row| (row.fund_name.as_str(), row.account.as_str())),
            maps,
        )
    }
}

/// 一覧・詳細に渡す1行分の表示用データ
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FundView {
    pub id: Option<String>,
    pub name: String,
    pub account: String,
    pub course: Option<String>,
    pub multiple_courses: bool,
    pub shares: Decimal,
    pub average_purchase_price: Decimal,
    pub purchase: Decimal,
    pub base_price: Option<Decimal>,
    pub base_price_day_change: Option<Decimal>,
    pub base_price_month_change: Option<Decimal>,
    pub market_value: Option<Decimal>,
    pub profit_loss: Option<Decimal>,
    pub profit_loss_rate: Option<f64>,
    pub total_return: Option<Decimal>,
    pub price_as_of: Option<String>,
    pub price_source: FundPriceSource,
    pub is_nav_latest: bool,
    pub expected_nav_date: Option<String>,
}

impl FundView {
    pub(super) fn distribution(&self, maps: &DividendMaps) -> Result<f64, labels::UnavailableKind> {
        let amount = (!self.multiple_courses)
            .then(|| dividend_per_share::fund_distribution_for(&self.name, &self.account, maps))
            .flatten();
        format::distribution_value(amount, maps.responded)
    }

    pub(crate) fn month_pending(&self) -> bool {
        self.nav_pending() && self.price_source == FundPriceSource::Csv
    }

    pub(crate) fn view_month_change(&self) -> Option<Decimal> {
        self.base_price_month_change
            .filter(|_| !self.month_pending())
    }

    pub(crate) fn month_change_text(&self) -> String {
        if self.month_pending() {
            labels::PENDING_UPDATE.to_owned()
        } else {
            super::format::format_signed_row_valuation_amount(self.view_month_change())
        }
    }

    pub(crate) fn day_change_text(&self) -> String {
        if self.nav_pending() {
            labels::PENDING_UPDATE.to_owned()
        } else {
            super::format::format_signed_row_valuation_amount(self.view_day_change())
        }
    }

    pub(crate) fn price_date_text(&self) -> String {
        self.price_as_of
            .as_deref()
            .map_or_else(|| labels::MISSING.to_owned(), format::format_iso_date)
    }

    /// 「更新待ち」の行。前日比は最新の基準価額の日の変動でないため出さない
    pub(crate) const fn nav_pending(&self) -> bool {
        self.base_price.is_some() && !self.is_nav_latest
    }

    /// 表の「前日比」セルに出す値。更新待ちの行は古い日の前日比を見せない
    pub(crate) const fn view_day_change(&self) -> Option<Decimal> {
        if self.is_nav_latest {
            self.base_price_day_change
        } else {
            None
        }
    }

    /// 前日比セルの title。出どころと日付を示し、「更新待ち」は理由を添える
    pub(crate) fn day_change_title(&self) -> Option<String> {
        self.base_price?;
        let as_of = self.price_as_of.as_deref().map(format::format_iso_date);
        let source = match self.price_source {
            FundPriceSource::Api => labels::FUND_PRICE_SOURCE_AUTO,
            FundPriceSource::Csv => labels::FUND_PRICE_SOURCE_CSV,
        };
        if self.is_nav_latest {
            as_of.map(|d| labels::fund_day_change_title(source, &d))
        } else {
            let expected = self
                .expected_nav_date
                .as_deref()
                .map(format::format_iso_date);
            match (expected, as_of) {
                (Some(e), Some(a)) => Some(labels::fund_pending_detail(&e, source, &a)),
                _ => Some(labels::PENDING_UPDATE.to_string()),
            }
        }
    }
}

pub(crate) fn fund_view(row: &FundBalanceRow) -> FundView {
    // 前月比とトータルリターンは CSV にしか無く、共有の基準価額とは時点が合わない
    let from_csv = row.price_source == FundPriceSource::Csv;
    let base_price = shared::price::available(row.base_price);
    FundView {
        id: Some(row.id.to_string()),
        name: row.fund_name.clone(),
        account: row.account.as_str().to_string(),
        course: row.dividends_course.clone(),
        multiple_courses: false,
        shares: row.shares,
        average_purchase_price: row.average_purchase_price,
        purchase: row.total_purchase_amount,
        base_price,
        base_price_day_change: base_price.and(row.base_price_day_change),
        base_price_month_change: row.base_price_month_change.filter(|_| from_csv),
        market_value: base_price.map(|_| row.market_value),
        profit_loss: base_price.map(|_| row.profit_loss),
        profit_loss_rate: base_price
            .and_then(|_| model::profit_rate(row.profit_loss, row.total_purchase_amount)),
        total_return: row.total_return.filter(|_| from_csv),
        price_as_of: row.price_date().cloned(),
        price_source: row.price_source,
        is_nav_latest: row.nav_is_latest,
        expected_nav_date: row.expected_nav_date.clone(),
    }
}

/// 資産管理と損益の絞り込み条件。文字のほかは複数選択
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct AssetSearch {
    pub text: String,
    pub accounts: Vec<String>,
    pub courses: Vec<String>,
    /// 保有中・売却済みなどの状況。損益だけが使う
    pub statuses: Vec<String>,
    #[serde(default)]
    pub period: crate::support::period::Period,
}

impl AssetSearch {
    pub(crate) fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
            && self.accounts.is_empty()
            && self.courses.is_empty()
            && self.statuses.is_empty()
            && self.period.query.is_empty()
    }
}

/// テキストだけの検索条件。口座・コースの選択肢はタブごとに語彙が違うため、
/// タブ切替の直後はテキストのみ引き継ぐ
pub(crate) fn text_only_search(search: &AssetSearch) -> AssetSearch {
    AssetSearch {
        text: search.text.clone(),
        ..Default::default()
    }
}

/// タブの件数(すべて/国内株式/投資信託の順)。片方でも未確定なら全体は未確定にする
pub(crate) const fn tab_totals(stock: Option<usize>, fund: Option<usize>) -> [Option<usize>; 3] {
    let all = match (stock, fund) {
        (Some(stock), Some(fund)) => Some(stock + fund),
        _ => None,
    };
    [all, stock, fund]
}

/// ファンド名・口座の部分一致と、口座・分配金コースの選択条件で絞る
pub(crate) fn filter_fund_rows<'a>(
    rows: &'a [FundBalanceRow],
    search: &AssetSearch,
) -> Vec<&'a FundBalanceRow> {
    let query = search.text.trim().to_lowercase();
    rows.iter()
        .filter(|row| {
            if !query.is_empty() {
                let name = row.fund_name.to_lowercase();
                let account = row.account.as_str().to_lowercase();
                if !(name.contains(&query) || account.contains(&query)) {
                    return false;
                }
            }
            if !search.accounts.is_empty()
                && !search.accounts.iter().any(|a| a == row.account.as_str())
            {
                return false;
            }
            if !search.courses.is_empty()
                && !search
                    .courses
                    .iter()
                    .any(|c| Some(c.as_str()) == row.dividends_course.as_deref())
            {
                return false;
            }
            true
        })
        .collect()
}

/// 行に出ている口座・分配金コースの選択肢(重複なし・出現順)
pub(crate) fn fund_accounts(rows: &[FundBalanceRow]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for row in rows {
        let account = row.account.as_str();
        if !account.is_empty() && !out.iter().any(|a| a == account) {
            out.push(account.to_string());
        }
    }
    out
}

pub(crate) fn fund_courses(rows: &[FundBalanceRow]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for row in rows {
        if let Some(course) = row.dividends_course.as_deref()
            && !course.is_empty()
            && !out.iter().any(|c| c == course)
        {
            out.push(course.to_string());
        }
    }
    out
}

/// ファンド一覧の並べ替えキー
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FundSortKey {
    MarketValue,
    ProfitLoss,
    Shares,
    BasePrice,
}

impl FundSortKey {
    /// 投資信託タブの選択肢
    pub(crate) const ALL: [Self; 4] = [
        Self::MarketValue,
        Self::ProfitLoss,
        Self::Shares,
        Self::BasePrice,
    ];

    /// 「すべて」タブでは両種別に共通する指標だけを出す
    pub(crate) const MERGED: [Self; 2] = [Self::MarketValue, Self::ProfitLoss];
}

impl SortTarget for FundSortKey {
    fn label(self) -> &'static str {
        match self {
            Self::MarketValue => labels::MARKET_VALUE,
            Self::ProfitLoss => labels::VALUATION_PROFIT_LOSS,
            Self::Shares => labels::FUND_SHARES,
            Self::BasePrice => labels::BASE_PRICE_SHORT,
        }
    }

    fn value(self) -> &'static str {
        match self {
            Self::MarketValue => "market_value",
            Self::ProfitLoss => "profit_loss",
            Self::Shares => "shares",
            Self::BasePrice => "base_price",
        }
    }
}

/// 行から取り出す並べ替え値
const fn sort_key_value(view: &FundView, key: FundSortKey) -> Option<Decimal> {
    match key {
        FundSortKey::MarketValue => view.market_value,
        FundSortKey::ProfitLoss => view.profit_loss,
        FundSortKey::Shares => Some(view.shares),
        FundSortKey::BasePrice => view.base_price,
    }
}

/// インデックスの並べ替え。同値はファンド名順
pub(crate) fn sort_fund_views(
    views: &[FundView],
    key: FundSortKey,
    order: SortOrder,
) -> Vec<usize> {
    let mut indexed: Vec<usize> = (0..views.len()).collect();
    indexed.sort_by(|&a, &b| {
        portfolio::compare_sort_values(
            sort_key_value(&views[a], key),
            sort_key_value(&views[b], key),
            Decimal::cmp,
            order,
            views[a].name.cmp(&views[b].name),
        )
    });
    indexed
}

#[cfg(test)]
mod tests;
