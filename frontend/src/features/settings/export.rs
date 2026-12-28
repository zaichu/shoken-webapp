//! 保存済み一覧の CSV エクスポート。証券会社のインポート形式ではなく、
//! 画面の見出しに揃えた列構成で生値(ISO 日付・桁区切りなしの数値)を出す。
//! メールアドレスや認証情報などの個人情報は含めない

#[cfg(test)]
mod tests;

use crate::api::ApiError;
use crate::api::dto::{AssetBalance, Dividend, DomesticStock, FundBalance, Mutualfund};
use crate::features::asset_balance;
use crate::features::asset_balance::ValuationInput;
use crate::features::receipts;
use crate::support::pagination;
use crate::support::pagination::ListPage;
use crate::ui::labels;
use rust_decimal::{Decimal, RoundingStrategy};

// 一覧表示のページ上限より大きく取り、保存上限の変更にも耐える。
// これを超えるデータ量は truncated としてエラーにする
const EXPORT_MAX_PAGES: usize = 1_000;

#[derive(Debug)]
pub(crate) enum ExportError {
    Api(ApiError),
    Truncated,
    Inconsistent,
}

impl ExportError {
    pub(crate) fn user_message(&self) -> String {
        match self {
            Self::Api(error) => error.user_message(),
            Self::Truncated => labels::EXPORT_TRUNCATED.to_string(),
            Self::Inconsistent => labels::EXPORT_INCONSISTENT.to_string(),
        }
    }
}

impl From<ApiError> for ExportError {
    fn from(error: ApiError) -> Self {
        match error {
            ApiError::InconsistentList => Self::Inconsistent,
            _ => Self::Api(error),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ExportKind {
    Dividend,
    AssetBalance,
    Transaction,
}

impl ExportKind {
    pub(crate) const ALL: [Self; 3] = [Self::Dividend, Self::AssetBalance, Self::Transaction];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Dividend => labels::DIVIDEND_AMOUNT,
            Self::AssetBalance => labels::EXPORT_ASSET_BALANCE,
            Self::Transaction => labels::EXPORT_TRANSACTIONS,
        }
    }

    const fn stem(self) -> &'static str {
        match self {
            Self::Dividend => "dividends",
            Self::AssetBalance => "asset-balances",
            Self::Transaction => "transactions",
        }
    }

    pub(crate) fn filename(self, date: &str) -> String {
        format!("{}_{date}.csv", self.stem())
    }
}

fn rows_of<T, S>(result: ListPage<T, S>) -> Result<Vec<T>, ExportError> {
    if result.truncated {
        return Err(ExportError::Truncated);
    }
    Ok(result.rows)
}

/// 一覧 API を全ページ取って CSV 化する。ファイル名の日付はローカル日付
pub(crate) async fn fetch_csv(
    kind: ExportKind,
    alive: impl Fn() -> bool,
) -> Result<(String, String), ExportError> {
    let mut fetch = std::pin::pin!(self::fetch_content(kind));
    // 各ページの応答や通信リトライの待機から再開するたびに、次の送信前に止める。
    let content = std::future::poll_fn(|cx| {
        if alive() {
            fetch.as_mut().poll(cx)
        } else {
            std::task::Poll::Ready(Err(ApiError::Cancelled.into()))
        }
    })
    .await?;
    Ok((kind.filename(&today()), content))
}

async fn fetch_rows<E: pagination::ListEndpoint>() -> Result<Vec<E::Row>, ExportError> {
    self::rows_of(pagination::fetch_all_pages_filtered::<E>(&[], EXPORT_MAX_PAGES, false).await?)
}

async fn fetch_balance_rows<E: pagination::ListEndpoint>() -> Result<Vec<E::Row>, ExportError> {
    let rows = self::fetch_rows::<E>().await?;
    // 全件置換では件数が変わらず、ページ間で ID が重複しない場合もある。
    if rows.len() > E::PER_PAGE {
        let first =
            pagination::fetch_data_vec::<E::Row>(E::PATH, &[("page", "1"), ("per_page", "1")])
                .await?;
        if first.first().map(E::ID) != rows.first().map(E::ID) {
            return Err(ExportError::Inconsistent);
        }
    }
    Ok(rows)
}

async fn fetch_content(kind: ExportKind) -> Result<String, ExportError> {
    Ok(match kind {
        ExportKind::Dividend => self::dividends_csv(&self::fetch_rows::<Dividend>().await?),
        ExportKind::AssetBalance => self::asset_balances_csv(
            &self::fetch_balance_rows::<AssetBalance>().await?,
            &self::fetch_balance_rows::<FundBalance>().await?,
        ),
        ExportKind::Transaction => self::transactions_csv(
            &self::fetch_rows::<DomesticStock>().await?,
            &self::fetch_rows::<Mutualfund>().await?,
        ),
    })
}

#[cfg(target_arch = "wasm32")]
fn today() -> String {
    let date = js_sys::Date::new_0();
    format!(
        "{:04}-{:02}-{:02}",
        date.get_full_year(),
        date.get_month() + 1,
        date.get_date()
    )
}

// 単体テストでは呼ばれない
#[cfg(not(target_arch = "wasm32"))]
const fn today() -> String {
    String::new()
}

fn csv_cell(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// ユーザー由来の文字列は式実行を防ぐため `= + - @`・タブ・改行始まりに `'` を付ける(数値は対象外)
fn csv_text(text: &str) -> String {
    match text.chars().next() {
        Some('=' | '+' | '-' | '@' | '\t' | '\r' | '\n') => format!("'{text}"),
        _ => text.to_string(),
    }
}

fn csv_line(fields: &[String]) -> String {
    fields
        .iter()
        .map(|f| csv_cell(f))
        .collect::<Vec<_>>()
        .join(",")
}

fn header(fields: &[&str]) -> String {
    csv_line(
        &fields
            .iter()
            .map(std::string::ToString::to_string)
            .collect::<Vec<_>>(),
    )
}

fn num(value: Decimal) -> String {
    value.normalize().to_string()
}

/// 計算値(評価額・評価損益)は画面と同じ円単位の整数に丸める。算出不能は空欄
fn derived_num(value: Option<Decimal>) -> String {
    value.map_or_default(|value| {
        num(value.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero))
    })
}

fn dividends_csv(rows: &[Dividend]) -> String {
    let mut sorted: Vec<&Dividend> = rows.iter().collect();
    // 一覧の既定と同じく新しい入金日から。同日は銘柄コード順で安定させる
    sorted.sort_by(|a, b| {
        b.settlement_date
            .cmp(&a.settlement_date)
            .then_with(|| a.security_code.cmp(&b.security_code))
    });
    let mut lines = vec![header(&[
        labels::PAYMENT_DATE,
        labels::PRODUCT,
        labels::ACCOUNT,
        labels::SECURITY_CODE,
        labels::SECURITY_NAME,
        labels::DIVIDEND_UNIT_PRICE,
        labels::QUANTITY,
        labels::DIVIDEND_AMOUNT,
        labels::TAX,
        labels::AFTER_TAX,
    ])];
    for row in sorted {
        lines.push(csv_line(&[
            row.settlement_date.clone(),
            csv_text(&row.product),
            csv_text(row.account.as_str()),
            csv_text(&row.security_code),
            csv_text(&row.security_name),
            receipts::dividend_unit_price(row.unit_price, row.dividends_before_tax)
                .map_or_default(num),
            num(row.shares),
            num(row.dividends_before_tax),
            num(row.taxes),
            num(row.net_amount_received),
        ]));
    }
    lines.join("\n")
}

fn asset_balances_csv(stocks: &[AssetBalance], funds: &[FundBalance]) -> String {
    let mut lines = vec![self::header(&[
        labels::SECURITY_CODE,
        labels::SECURITY_NAME,
        labels::HOLDING_COUNT,
        labels::AVERAGE_UNIT_PRICE,
        labels::ACQUISITION_AMOUNT,
        labels::CURRENT_PRICE,
        labels::PRICE_AS_OF,
        labels::MARKET_VALUE,
        labels::VALUATION_PROFIT_LOSS,
        labels::KIND,
        labels::ACCOUNT_TYPE,
    ])];
    let mut entries = Vec::with_capacity(stocks.len() + funds.len());
    for row in stocks {
        let valuation = asset_balance::holding_valuation(&ValuationInput {
            current_price: row.current_price,
            shares: row.shares,
            total_purchase_amount: row.total_purchase_amount,
        });
        let line = self::csv_line(&[
            self::csv_text(row.security_code.as_str()),
            self::csv_text(&row.security_name),
            self::num(row.shares),
            self::num(row.average_purchase_price),
            self::num(row.total_purchase_amount),
            shared::price::available(row.current_price).map_or_default(self::num),
            row.price_as_of
                .as_ref()
                .map_or_default(std::string::ToString::to_string),
            self::derived_num(valuation.market_value),
            self::derived_num(valuation.profit_loss.amount),
            labels::DOMESTIC_STOCK.to_string(),
            row.account
                .as_ref()
                .map_or_default(|account| self::csv_text(account.as_str())),
        ]);
        entries.push((valuation.market_value, row.security_code.as_str(), line));
    }
    for row in funds {
        let price = shared::price::available(row.base_price);
        let market = price.map(|_| row.market_value);
        let line = self::csv_line(&[
            String::new(),
            self::csv_text(&row.fund_name),
            String::new(),
            String::new(),
            self::num(row.total_purchase_amount),
            String::new(),
            row.price_date().cloned().unwrap_or_default(),
            market.map_or_default(self::num),
            price.map_or_default(|_| self::num(row.profit_loss)),
            labels::MUTUAL_FUND.to_string(),
            self::csv_text(row.account.as_str()),
        ]);
        entries.push((market, "", line));
    }
    entries.sort_by_key(|&(market, code, _)| (std::cmp::Reverse(market), code));
    lines.extend(entries.into_iter().map(|(_, _, line)| line));
    lines.join("\n")
}

/// 国内株式と投資信託を1つの売買履歴にする。種別で区別し、投資信託の銘柄コードは空欄
fn transactions_csv(stocks: &[DomesticStock], funds: &[Mutualfund]) -> String {
    // (約定日, 種別, CSV 行)。日付の降順で並べるためタプルの先頭を日付にする
    let mut entries: Vec<(String, &str, Vec<String>)> = Vec::new();
    for row in stocks {
        entries.push((
            row.trade_date.clone(),
            labels::DOMESTIC_STOCK,
            vec![
                csv_text(row.security_code.as_str()),
                csv_text(&row.security_name),
                csv_text(row.account.as_str()),
                num(row.shares),
                num(row.asked_price),
                num(row.proceeds),
                num(row.purchase_price),
                num(row.realized_profit_and_loss),
                num(row.taxes),
                num(row.realized_profit_and_loss_after_tax),
            ],
        ));
    }
    for row in funds {
        entries.push((
            row.trade_date.clone(),
            labels::MUTUAL_FUND,
            vec![
                String::new(),
                csv_text(&row.fund_name),
                csv_text(row.account.as_str()),
                num(row.shares),
                num(row.cancellation_unit_price_yen),
                num(row.cancellation_amount_yen),
                num(row.average_acquisition_price_yen),
                num(row.realized_profit_and_loss),
                num(row.taxes),
                num(row.realized_profit_and_loss_after_tax),
            ],
        ));
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    let mut lines = vec![header(&[
        labels::KIND,
        labels::TRADE_DATE,
        labels::SECURITY_CODE,
        labels::SECURITY_NAME,
        labels::ACCOUNT,
        labels::QUANTITY,
        labels::UNIT_PRICE,
        labels::SELLING_OR_REDEMPTION_AMOUNT,
        labels::ACQUISITION_PRICE,
        labels::REALIZED_PROFIT_LOSS,
        labels::TAX,
        labels::AFTER_TAX,
    ])];
    for (date, kind, fields) in entries {
        let mut line = vec![kind.to_string(), date];
        line.extend(fields);
        lines.push(csv_line(&line));
    }
    lines.join("\n")
}

/// Blob + a[download] で保存ダイアログに渡す。保存まで進めたら true
#[cfg(target_arch = "wasm32")]
pub(crate) fn download_csv(filename: &str, content: &str) -> bool {
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else {
        return false;
    };
    let Some(document) = window.document() else {
        return false;
    };
    let Ok(blob) = web_sys::Blob::new_with_str_sequence(
        &js_sys::Array::of1(&wasm_bindgen::JsValue::from_str(content)).into(),
    ) else {
        return false;
    };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else {
        return false;
    };
    let saved = document
        .create_element("a")
        .ok()
        .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
        .is_some_and(|anchor| {
            anchor.set_attribute("href", &url).is_ok()
                && anchor.set_attribute("download", filename).is_ok()
                && {
                    anchor.click();
                    true
                }
        });
    let _ = web_sys::Url::revoke_object_url(&url);
    saved
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) const fn download_csv(_filename: &str, _content: &str) -> bool {
    true
}
