mod config;
pub(crate) mod grouping;

use config::{RECEIPT_KINDS, ReceiptKind};

use rust_decimal::Decimal;
use shared::normalize::normalize_display_name;
use shared::summary::{self, DomesticDailyRow};
use shared::value::RecordId;

use crate::api::ApiError;
use crate::api::dto::{
    Dividend, DividendSummary, DomesticStock, DomesticStockSummary, Mutualfund, MutualfundSummary,
};

use crate::features::receipts::{
    ReceiptCell, ReceiptItem, ReceiptSummary, ReceiptTabData, ReceiptsTab,
};
use crate::support::list_search::{DateMatch, FilterConfig};
use crate::support::pagination;
use crate::support::pagination::ListEndpoint;
use crate::ui::format;
use crate::ui::labels;
use shared::format::{format_number, format_row_amount};

/// 取引明細の一覧行。保存済み(DB の行)を包む。
pub type ReceiptRow = ReceiptItem;

pub(super) fn renamed_funds(rows: &[ReceiptRow]) -> impl Fn(&ReceiptRow) -> bool + '_ {
    // 旧名だけが登録されていると、現名称の行には追加項目がない。
    let names: std::collections::HashSet<_> = rows
        .iter()
        .filter_map(ReceiptRow::current_fund_name)
        .collect();
    move |row| {
        row.current_fund_name().is_some()
            || (row.product().trim() == labels::MUTUAL_FUND && names.contains(row.name()))
    }
}

impl ReceiptItem {
    pub(crate) fn date(&self) -> &str {
        ReceiptRowData::date(self)
    }
    pub(crate) fn code(&self) -> &str {
        ReceiptRowData::code(self)
    }
    pub(crate) fn name(&self) -> &str {
        ReceiptRowData::name(self)
    }
    fn current_fund_name(&self) -> Option<&str> {
        match self {
            Self::Dividend(row) => row.current_fund_name.as_deref(),
            Self::MutualFund(row) => row.current_fund_name.as_deref(),
            Self::DomesticStock(_) => None,
        }
    }
    pub(crate) fn account(&self) -> &str {
        ReceiptRowData::account(self)
    }
    pub(crate) fn product(&self) -> &str {
        ReceiptRowData::product(self)
    }
    #[cfg(test)]
    pub(crate) fn cells(&self) -> Vec<ReceiptCell> {
        ReceiptRowData::cells(self)
    }
    pub(crate) fn search_amount(&self, index: usize) -> Decimal {
        ReceiptRowData::search_amount(self, index)
    }
    pub(crate) fn summary_amounts(&self) -> (Decimal, Decimal, Decimal) {
        ReceiptRowData::summary_amounts(self)
    }
}

/// 明細行(保存済み)に共通の表示・検索・集計アクセサ。
/// 各型は `view` で商品ごとの値に展開し、表示規則は `RowView` 側に集約する。
pub(crate) trait ReceiptRowData {
    fn view(&self) -> RowView<'_>;

    fn date(&self) -> &str {
        self.view().date()
    }
    fn code(&self) -> &str {
        self.view().code()
    }
    fn name(&self) -> &str {
        self.view().name()
    }
    fn account(&self) -> &str {
        self.view().account()
    }
    fn product(&self) -> &str {
        self.view().product()
    }
    fn cells(&self) -> Vec<ReceiptCell> {
        self.view().cells()
    }
    /// 検索用の金額フィールド。`ReceiptKind::search_amounts` の列番号に対応する。
    fn search_amount(&self, index: usize) -> Decimal {
        self.view().search_amount(index)
    }
    /// グループ・ヘッダー集計用の金額 3 つ組。(対象金額, 税額, 税引後)
    fn summary_amounts(&self) -> (Decimal, Decimal, Decimal) {
        self.view().summary_amounts()
    }
}

/// 保存済み・CSV 行どちらからも同じ形で取り出せる商品ごとの値。
/// 文字列は行からの借用で、金額はフィールドのコピー。
pub(crate) enum RowView<'a> {
    Dividend(DividendView<'a>),
    DomesticStock(DomesticStockView<'a>),
    MutualFund(MutualfundView<'a>),
}

impl<'a> RowView<'a> {
    const fn date(&self) -> &'a str {
        match self {
            Self::Dividend(row) => row.date,
            Self::DomesticStock(row) => row.date,
            Self::MutualFund(row) => row.date,
        }
    }

    const fn code(&self) -> &'a str {
        match self {
            Self::Dividend(row) => row.code,
            Self::DomesticStock(row) => row.code,
            Self::MutualFund(_) => "",
        }
    }

    const fn name(&self) -> &'a str {
        match self {
            Self::Dividend(row) => row.name,
            Self::DomesticStock(row) => row.name,
            Self::MutualFund(row) => row.name,
        }
    }

    const fn account(&self) -> &'a str {
        match self {
            Self::Dividend(row) => row.account,
            Self::DomesticStock(row) => row.account,
            Self::MutualFund(row) => row.account,
        }
    }

    const fn product(&self) -> &'a str {
        match self {
            Self::Dividend(row) => row.product,
            _ => "",
        }
    }

    fn cells(&self) -> Vec<ReceiptCell> {
        match self {
            Self::Dividend(row) => row.cells(),
            Self::DomesticStock(row) => row.cells(),
            Self::MutualFund(row) => row.cells(),
        }
    }

    const fn search_amount(&self, index: usize) -> Decimal {
        match self {
            Self::Dividend(row) => row.search_amount(index),
            Self::DomesticStock(row) => row.search_amount(index),
            Self::MutualFund(_) => Decimal::ZERO,
        }
    }

    const fn summary_amounts(&self) -> (Decimal, Decimal, Decimal) {
        match self {
            Self::Dividend(row) => row.summary_amounts(),
            Self::DomesticStock(row) => row.summary_amounts(),
            Self::MutualFund(row) => row.summary_amounts(),
        }
    }
}

const fn pick_search_amount(index: usize, amounts: [Decimal; 5]) -> Decimal {
    match index {
        0 => amounts[0],
        1 => amounts[1],
        2 => amounts[2],
        3 => amounts[3],
        _ => amounts[4],
    }
}

const fn summary_triple(
    first: Decimal,
    taxes: Decimal,
    after_tax: Decimal,
) -> (Decimal, Decimal, Decimal) {
    (first, taxes, after_tax)
}

pub(crate) struct DividendView<'a> {
    date: &'a str,
    product: &'a str,
    account: &'a str,
    code: &'a str,
    name: &'a str,
    unit_price: Decimal,
    shares: Decimal,
    dividends_before_tax: Decimal,
    taxes: Decimal,
    net_amount_received: Decimal,
}

impl DividendView<'_> {
    fn cells(&self) -> Vec<ReceiptCell> {
        vec![
            ReceiptCell::Text(format::format_iso_date(self.date)),
            ReceiptCell::SecurityCode(self.code.to_string()),
            ReceiptCell::InstrumentName {
                name: normalize_display_name(self.name),
                code: Some(self.code.to_string()),
            },
            ReceiptCell::Text(format::account_or_unassigned(Some(self.account)).to_owned()),
            ReceiptCell::Text(self.product.to_string()),
            super::dividend_unit_price(self.unit_price, self.dividends_before_tax).map_or_else(
                || ReceiptCell::Text(labels::MISSING.to_owned()),
                |value| ReceiptCell::Money(format::format_single_price(value), value),
            ),
            ReceiptCell::Text(format_number(self.shares, 2)),
            // 明細の行は1円単位。表示単位は合計欄だけに使う
            ReceiptCell::Money(
                format_row_amount(self.dividends_before_tax),
                self.dividends_before_tax,
            ),
            ReceiptCell::Money(format_row_amount(self.taxes), self.taxes),
            ReceiptCell::Money(
                format_row_amount(self.net_amount_received),
                self.net_amount_received,
            ),
        ]
    }

    const fn search_amount(&self, index: usize) -> Decimal {
        pick_search_amount(
            index,
            [
                self.unit_price,
                self.shares,
                self.dividends_before_tax,
                self.taxes,
                self.net_amount_received,
            ],
        )
    }

    const fn summary_amounts(&self) -> (Decimal, Decimal, Decimal) {
        summary_triple(
            self.dividends_before_tax,
            self.taxes,
            self.net_amount_received,
        )
    }
}

impl ReceiptRowData for Dividend {
    fn view(&self) -> RowView<'_> {
        RowView::Dividend(DividendView {
            date: &self.settlement_date,
            product: &self.product,
            account: self.account.as_str(),
            code: &self.security_code,
            name: &self.security_name,
            unit_price: self.unit_price,
            shares: self.shares,
            dividends_before_tax: self.dividends_before_tax,
            taxes: self.taxes,
            net_amount_received: self.net_amount_received,
        })
    }
}

pub(crate) struct DomesticStockView<'a> {
    date: &'a str,
    code: &'a str,
    name: &'a str,
    account: &'a str,
    shares: Decimal,
    asked_price: Decimal,
    proceeds: Decimal,
    purchase_price: Decimal,
    realized_profit_and_loss: Decimal,
    taxes: Decimal,
    realized_profit_and_loss_after_tax: Decimal,
}

impl DomesticStockView<'_> {
    fn cells(&self) -> Vec<ReceiptCell> {
        vec![
            ReceiptCell::Text(format::format_iso_date(self.date)),
            ReceiptCell::SecurityCode(self.code.to_string()),
            ReceiptCell::InstrumentName {
                name: normalize_display_name(self.name),
                code: Some(self.code.to_string()),
            },
            ReceiptCell::Text(format::account_or_unassigned(Some(self.account)).to_owned()),
            ReceiptCell::Text(labels::stock_shares_label(&format_number(self.shares, 2))),
            ReceiptCell::Money(
                format::format_single_price(self.asked_price),
                self.asked_price,
            ),
            ReceiptCell::Money(format_row_amount(self.proceeds), self.proceeds),
            ReceiptCell::Money(
                format::format_single_price(self.purchase_price),
                self.purchase_price,
            ),
            ReceiptCell::Money(
                format_row_amount(self.realized_profit_and_loss),
                self.realized_profit_and_loss,
            ),
            ReceiptCell::Money(format_row_amount(self.taxes), self.taxes),
            ReceiptCell::Money(
                format_row_amount(self.realized_profit_and_loss_after_tax),
                self.realized_profit_and_loss_after_tax,
            ),
        ]
    }

    const fn search_amount(&self, index: usize) -> Decimal {
        pick_search_amount(
            index,
            [
                self.shares,
                self.asked_price,
                self.proceeds,
                self.purchase_price,
                self.realized_profit_and_loss,
            ],
        )
    }

    const fn summary_amounts(&self) -> (Decimal, Decimal, Decimal) {
        summary_triple(
            self.realized_profit_and_loss,
            self.taxes,
            self.realized_profit_and_loss_after_tax,
        )
    }
}

impl ReceiptRowData for DomesticStock {
    fn view(&self) -> RowView<'_> {
        RowView::DomesticStock(DomesticStockView {
            date: &self.trade_date,
            code: self.security_code.as_str(),
            name: &self.security_name,
            account: self.account.as_str(),
            shares: self.shares,
            asked_price: self.asked_price,
            proceeds: self.proceeds,
            purchase_price: self.purchase_price,
            realized_profit_and_loss: self.realized_profit_and_loss,
            taxes: self.taxes,
            realized_profit_and_loss_after_tax: self.realized_profit_and_loss_after_tax,
        })
    }
}

pub(crate) struct MutualfundView<'a> {
    date: &'a str,
    name: &'a str,
    account: &'a str,
    shares: Decimal,
    cancellation_unit_price_yen: Decimal,
    cancellation_amount_yen: Decimal,
    average_acquisition_price_yen: Decimal,
    realized_profit_and_loss: Decimal,
    taxes: Decimal,
    realized_profit_and_loss_after_tax: Decimal,
}

impl MutualfundView<'_> {
    fn cells(&self) -> Vec<ReceiptCell> {
        vec![
            ReceiptCell::Text(format::format_iso_date(self.date)),
            ReceiptCell::InstrumentName {
                name: normalize_display_name(self.name),
                code: None,
            },
            ReceiptCell::Text(format::account_or_unassigned(Some(self.account)).to_owned()),
            ReceiptCell::Text(labels::fund_units_label(&format_number(self.shares, 2))),
            ReceiptCell::Money(
                format::format_single_price(self.cancellation_unit_price_yen),
                self.cancellation_unit_price_yen,
            ),
            ReceiptCell::Money(
                format_row_amount(self.cancellation_amount_yen),
                self.cancellation_amount_yen,
            ),
            ReceiptCell::Money(
                format::format_single_price(self.average_acquisition_price_yen),
                self.average_acquisition_price_yen,
            ),
            ReceiptCell::Money(
                format_row_amount(self.realized_profit_and_loss),
                self.realized_profit_and_loss,
            ),
            ReceiptCell::Money(format_row_amount(self.taxes), self.taxes),
            ReceiptCell::Money(
                format_row_amount(self.realized_profit_and_loss_after_tax),
                self.realized_profit_and_loss_after_tax,
            ),
        ]
    }

    const fn summary_amounts(&self) -> (Decimal, Decimal, Decimal) {
        summary_triple(
            self.realized_profit_and_loss,
            self.taxes,
            self.realized_profit_and_loss_after_tax,
        )
    }
}

impl ReceiptRowData for Mutualfund {
    fn view(&self) -> RowView<'_> {
        RowView::MutualFund(MutualfundView {
            date: &self.trade_date,
            name: &self.fund_name,
            account: self.account.as_str(),
            shares: self.shares,
            cancellation_unit_price_yen: self.cancellation_unit_price_yen,
            cancellation_amount_yen: self.cancellation_amount_yen,
            average_acquisition_price_yen: self.average_acquisition_price_yen,
            realized_profit_and_loss: self.realized_profit_and_loss,
            taxes: self.taxes,
            realized_profit_and_loss_after_tax: self.realized_profit_and_loss_after_tax,
        })
    }
}

impl ReceiptRowData for ReceiptItem {
    fn view(&self) -> RowView<'_> {
        match self {
            Self::Dividend(row) => row.view(),
            Self::DomesticStock(row) => row.view(),
            Self::MutualFund(row) => row.view(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(crate) enum ColumnTier {
    Core,
    /// xl から出す
    Wide,
}

impl ColumnTier {
    pub(crate) const fn class(self) -> &'static str {
        match self {
            Self::Core => "",
            Self::Wide => " receipt-tier-wide",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ColumnAlign {
    Left,
    Right,
}

impl ColumnAlign {
    /// 見出しとセルで同じクラスを使う。位置は CSS 側の列の種別クラスが決める
    pub(crate) const fn class(self) -> &'static str {
        match self {
            Self::Left => "col-text",
            Self::Right => "col-num",
        }
    }
}

/// モバイルカードでの列の役割。None が本文の明細行、
/// Name・Date・Account・Code は見出し
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardRole {
    None,
    Name,
    Date,
    Account,
    Code,
}

/// 1列分の表示属性。列の追加・並び替えはこの組で編集する
pub(crate) struct ColumnSpec {
    pub(crate) header: &'static str,
    pub(crate) align: ColumnAlign,
    pub(crate) card_role: CardRole,
}

#[derive(Clone, Copy)]
pub(crate) struct CardFields {
    pub(crate) name: usize,
    pub(crate) date: usize,
    pub(crate) account: usize,
    pub(crate) code: Option<usize>,
}

#[cfg(test)]
pub(crate) use grouping::group_label;
pub(crate) use grouping::{TableGroup, TableRow, dividend_totals};

/// 保存済み行を `shared::summary` の日次集計にそのまま渡せるようにする。
impl DomesticDailyRow for ReceiptItem {
    fn daily_key(&self) -> String {
        self.date().to_string()
    }

    fn daily_amounts(&self) -> (Decimal, Decimal) {
        let (profit, taxes, _) = self.summary_amounts();
        (profit, taxes)
    }
}

impl ListEndpoint for Dividend {
    type Row = Self;
    type Summary = DividendSummary;
    const ID: fn(&Self) -> &RecordId = |row| &row.id;
    const PATH: &'static str = RECEIPT_KINDS[ReceiptsTab::Dividend as usize].list_path;
}

impl ListEndpoint for DomesticStock {
    type Row = Self;
    type Summary = DomesticStockSummary;
    const ID: fn(&Self) -> &RecordId = |row| &row.id;
    const PATH: &'static str = RECEIPT_KINDS[ReceiptsTab::DomesticStock as usize].list_path;
}

impl ListEndpoint for Mutualfund {
    type Row = Self;
    type Summary = MutualfundSummary;
    const ID: fn(&Self) -> &RecordId = |row| &row.id;
    const PATH: &'static str = RECEIPT_KINDS[ReceiptsTab::MutualFund as usize].list_path;
}

impl ReceiptsTab {
    const fn kind(self) -> &'static ReceiptKind {
        &RECEIPT_KINDS[self as usize]
    }

    pub const fn label(self) -> &'static str {
        self.kind().label
    }

    pub(crate) fn tab_label(self, total: Option<usize>) -> String {
        total.map_or_else(
            || self.label().to_string(),
            |total| labels::tab_with_count(self.label(), total),
        )
    }

    pub(crate) const fn slug(self) -> &'static str {
        self.kind().slug
    }

    pub(crate) const fn list_path(self) -> &'static str {
        self.kind().list_path
    }

    pub(crate) const fn preview_path(self) -> &'static str {
        self.kind().preview_path
    }

    pub(crate) const fn import_path(self) -> &'static str {
        self.kind().import_path
    }

    pub(crate) const fn columns(self) -> &'static [ColumnSpec] {
        self.kind().columns
    }

    pub(crate) fn card_fields(self) -> CardFields {
        let find = |role| {
            self.columns()
                .iter()
                .position(|column| column.card_role == role)
        };
        CardFields {
            #[expect(
                clippy::expect_used,
                reason = "Each ReceiptsTab column definition includes a name heading"
            )]
            name: find(CardRole::Name).expect("カード見出しの列が設定に存在する"),
            #[expect(
                clippy::expect_used,
                reason = "Each ReceiptsTab column definition includes a date heading"
            )]
            date: find(CardRole::Date).expect("カード見出しの列が設定に存在する"),
            #[expect(
                clippy::expect_used,
                reason = "Each ReceiptsTab column definition includes an account heading"
            )]
            account: find(CardRole::Account).expect("カード見出しの列が設定に存在する"),
            code: find(CardRole::Code),
        }
    }

    pub(crate) const fn summary_labels(self) -> [&'static str; 3] {
        self.kind().summary_labels
    }

    pub(crate) const fn date_label(self) -> &'static str {
        self.kind().date_label
    }

    pub(crate) const fn amount_label(self) -> Option<&'static str> {
        self.kind().amount_label
    }

    pub(crate) const fn summary_primary_label(self) -> &'static str {
        self.kind().summary_primary_label
    }

    /// 表の見出し。金額の列は、税引前か税引後かを添える
    pub(crate) fn heading(self, header: &'static str) -> &'static str {
        match (header, self) {
            (labels::DIVIDEND_AMOUNT, _) => labels::DIVIDEND_AND_DISTRIBUTION_BEFORE_TAX,
            (labels::REALIZED_PROFIT_LOSS, _) => labels::REALIZED_BEFORE_TAX,
            (labels::AFTER_TAX, Self::Dividend) => labels::DIVIDEND_AND_DISTRIBUTION_AFTER_TAX,
            (labels::AFTER_TAX, _) => labels::REALIZED_AFTER_TAX,
            (labels::SECURITY_CODE, _) => labels::CODE_COLUMN,
            _ => header,
        }
    }

    pub(crate) const fn compact_headers(self) -> &'static [&'static str] {
        self.kind().compact_headers
    }

    pub(crate) const fn csv_header_marker(self) -> Option<&'static str> {
        self.kind().csv_header_marker
    }

    pub(crate) const fn product_category(self) -> bool {
        self.kind().product_category
    }

    pub(crate) const fn account_category(self) -> bool {
        self.kind().account_category
    }

    pub(crate) fn filter_config(self) -> FilterConfig<ReceiptRow> {
        let kind = self.kind();
        FilterConfig {
            string_fields: Some(kind.string_fields.to_vec()),
            partial_string_fields: Some(vec![ReceiptRow::code, ReceiptRow::name, |row| {
                row.current_fund_name().unwrap_or_default()
            }]),
            date_field: Some(ReceiptRow::date),
            date_matches: DateMatch::ALL.to_vec(),
            amount_fields: (!kind.search_amounts.is_empty()).then(|| kind.search_amounts.to_vec()),
        }
    }

    pub(crate) fn table_groups(
        self,
        rows: &[ReceiptRow],
        all_rows: &[ReceiptRow],
        query: &str,
        order: crate::features::receipts::filter::ReceiptSortOrder,
    ) -> Vec<TableGroup> {
        match self {
            Self::Dividend => grouping::dividend_table_groups(rows, all_rows, query, order),
            Self::DomesticStock => grouping::domestic_table_groups(rows, order),
            Self::MutualFund => grouping::mutual_fund_table_groups(rows, query, order),
        }
    }

    /// API の集計行をヘッダー表示用の 3 値に変換する。タブの組が違う集計は None。
    pub(crate) const fn api_summary_triple(self, summary: &ReceiptSummary) -> Option<[Decimal; 3]> {
        match (self, summary) {
            (Self::Dividend, ReceiptSummary::Dividend(summary)) => Some([
                summary.total_dividends_before_tax,
                summary.total_taxes,
                summary.total_net_amount_received,
            ]),
            (Self::DomesticStock, ReceiptSummary::DomesticStock(summary))
            | (Self::MutualFund, ReceiptSummary::MutualFund(summary)) => Some([
                summary.total_realized_profit_and_loss,
                summary.total_taxes,
                summary.total_realized_profit_and_loss_after_tax,
            ]),
            _ => None,
        }
    }

    /// 検索中に使う画面側合計をヘッダー表示用の 3 値にする。
    pub(crate) fn client_summary_triple(self, rows: &[ReceiptRow]) -> [Decimal; 3] {
        match self {
            Self::DomesticStock => {
                let summary = summary::domestic_total(rows);
                [
                    summary.total_realized_profit_and_loss,
                    summary.total_taxes,
                    summary.total_realized_profit_and_loss_after_tax,
                ]
            }
            Self::Dividend | Self::MutualFund => {
                grouping::totals_from_amounts(rows, |(a, b, c)| [a, b, c])
            }
        }
    }

    pub(crate) async fn fetch_list(self) -> Result<ReceiptTabData, ApiError> {
        match self {
            // MutualfundSummary は DomesticStockSummary の別名なので
            // Into ではバリアントを選べず、集計側だけコンストラクタを渡す
            Self::Dividend => load_tab::<Dividend>(ReceiptSummary::Dividend).await,
            Self::DomesticStock => load_tab::<DomesticStock>(ReceiptSummary::DomesticStock).await,
            Self::MutualFund => load_tab::<Mutualfund>(ReceiptSummary::MutualFund).await,
        }
    }
}

async fn load_tab<E: ListEndpoint>(
    wrap_summary: fn(E::Summary) -> ReceiptSummary,
) -> Result<ReceiptTabData, ApiError>
where
    E::Row: Into<ReceiptItem>,
{
    let page = pagination::fetch_all_pages::<E>().await?;
    Ok(ReceiptTabData {
        total: page.total,
        rows: page.rows.into_iter().map(Into::into).collect(),
        summary: page.summary.map(wrap_summary),
        truncated: page.truncated,
    })
}

#[cfg(test)]
mod tests;
