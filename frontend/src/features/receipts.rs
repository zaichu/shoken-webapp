mod csv;
mod dividend_info;
mod dividend_review;
mod filter;
mod kind;
mod model;
mod review;
mod store;
mod view;

pub use view::ReceiptsPage;

use rust_decimal::Decimal;
use shared::format::format_number;

use crate::ui::labels;

pub use kind::ReceiptRow;
pub(crate) use store::reset_search;
pub use store::{ReceiptsStore, use_receipts_data};

// CSV 最新取得(自動取り込み)がタブごとの取り込み設定を使う
pub(crate) use csv::chunking_for;

pub(crate) const fn dividend_unit_price(
    unit_price: Decimal,
    dividends_before_tax: Decimal,
) -> Option<Decimal> {
    // 取込時に「-」も0になるため、税引前金額がある行だけ単価の欠測とみなす。
    if unit_price.is_zero() && !dividends_before_tax.is_zero() {
        None
    } else {
        Some(unit_price)
    }
}

pub(crate) fn dividend_unit_price_text(
    unit_price: Decimal,
    dividends_before_tax: Decimal,
) -> String {
    dividend_unit_price(unit_price, dividends_before_tax).map_or_else(
        || labels::MISSING.to_string(),
        |price| shared::format::format_currency_with_options(price, "¥", 0, 2),
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReceiptsTab {
    Dividend,
    DomesticStock,
    MutualFund,
}

impl ReceiptsTab {
    pub const ALL: [Self; 3] = [Self::Dividend, Self::DomesticStock, Self::MutualFund];

    /// 取引明細の種別値(タブの初期値・設定の選択肢で使う)
    pub const fn kind_param(self) -> &'static str {
        match self {
            Self::Dividend => "dividend",
            Self::DomesticStock => "stock",
            Self::MutualFund => "fund",
        }
    }

    /// 開いている URL の `?tab=` が有効なときだけタブを返す。
    /// 再読み込み・共有・戻る/進むで同じタブを開くために使う
    pub(crate) fn url_tab() -> Option<Self> {
        let values = Self::ALL.map(Self::kind_param);
        crate::ui::underline_tabs::url_tab_index(&values).map(|index| Self::ALL[index])
    }

    pub(crate) fn href(self, review: bool) -> String {
        let mut url = crate::urls::receipts_tab_href(self.kind_param());
        if self != Self::MutualFund && review {
            url.push_str("&view=review");
        }
        url
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ReceiptItem {
    Dividend(crate::api::dto::Dividend),
    DomesticStock(crate::api::dto::DomesticStock),
    MutualFund(crate::api::dto::Mutualfund),
}

/// テーブル1セルの内容。銘柄コードは `/search` へのリンク、
/// 銘柄名・ファンド名はコピーボタンを出すため、表示文字列とは別に種別を持つ。
#[derive(Clone, Debug, PartialEq)]
pub enum ReceiptCell {
    Text(String),
    Money(String, Decimal),
    SecurityCode(String),
    InstrumentName { name: String, code: Option<String> },
}

impl ReceiptCell {
    pub const fn yen(&self) -> Option<Decimal> {
        match self {
            Self::Money(_, yen) => Some(*yen),
            _ => None,
        }
    }

    pub fn text(&self) -> &str {
        match self {
            Self::Text(value) | Self::Money(value, _) | Self::SecurityCode(value) => value,
            Self::InstrumentName { name, .. } => name,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ReceiptSummary {
    Dividend(crate::api::dto::DividendSummary),
    DomesticStock(crate::api::dto::DomesticStockSummary),
    MutualFund(crate::api::dto::MutualfundSummary),
}

impl From<crate::api::dto::Dividend> for ReceiptItem {
    fn from(row: crate::api::dto::Dividend) -> Self {
        Self::Dividend(row)
    }
}

impl From<crate::api::dto::DomesticStock> for ReceiptItem {
    fn from(row: crate::api::dto::DomesticStock) -> Self {
        Self::DomesticStock(row)
    }
}

impl From<crate::api::dto::Mutualfund> for ReceiptItem {
    fn from(row: crate::api::dto::Mutualfund) -> Self {
        Self::MutualFund(row)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReceiptTabData {
    pub rows: Vec<ReceiptRow>,
    // API の total。取得上限で行が欠けても削除件数は保存済み全件数を示すため rows.len とは別に持つ
    pub total: Option<usize>,
    pub summary: Option<ReceiptSummary>,
    pub truncated: bool,
}

pub fn select_header_summary<T>(
    api_summary: Option<T>,
    filtering: bool,
    client_summary: impl FnOnce() -> T,
) -> T {
    api_summary
        .filter(|_| !filtering)
        .unwrap_or_else(client_summary)
}

pub fn truncated_list_warning() -> String {
    labels::receipt_truncated_warning(&format_number(
        Decimal::from(
            crate::support::pagination::LIST_PER_PAGE * crate::support::pagination::LIST_MAX_PAGES,
        ),
        0,
    ))
}

#[derive(Clone, Debug, PartialEq)]
pub enum TabState {
    Loading,
    Ready(ReceiptTabData),
    Failed(String),
}

#[cfg(test)]
#[path = "receipts/tests/suite.rs"]
mod tests;
