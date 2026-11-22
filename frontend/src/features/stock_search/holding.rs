use crate::features::asset_balance::{
    HoldingGroup, HoldingView, LoadedAssetBalances, ValuationInput, format_dividend_annual,
    format_dividend_per_share, format_dividend_yield, format_row_valuation_amount,
    format_signed_row_valuation_amount, format_signed_valuation_rate, group_holdings_by_code,
    holding_dividend, holding_valuation, is_negative_rate, is_negative_valuation, is_no_dividend,
    is_positive_rate, is_positive_valuation,
};
use crate::features::dividend_per_share::DividendMaps;
use crate::session::Generation;
use crate::ui::format;
use crate::ui::labels;

/// 検索結果・URL・入力から保有を探す銘柄コードを決める。銘柄マスタに無い
/// 保有銘柄も URL のコードから解決し、検索結果と独立して出す。
/// ただし別名の検索失敗に前の銘柄を流用しないよう、フォールバックは
/// 入力がそのコードのとき(コード検索・URL直開き)だけ使う
pub(crate) fn select_holding_code(
    search_code: Option<String>,
    url_code: String,
    input_code: &str,
) -> String {
    search_code
        .filter(|code| !code.is_empty())
        .unwrap_or_else(|| {
            if !url_code.is_empty() && input_code == url_code {
                url_code
            } else {
                String::new()
            }
        })
}

/// 保有一覧の表示用まとめから指定コードの銘柄を探す。空コードは探さない
pub(crate) fn find_holding_group(views: &[HoldingView], code: &str) -> Option<HoldingGroup> {
    if code.is_empty() {
        return None;
    }
    group_holdings_by_code(views)
        .into_iter()
        .find(|group| group.code == code)
}

/// 保有一覧の取得失敗は非保有と区別し、再試行できるようにする
pub(crate) fn balance_error_message(
    slot: Option<&(Generation, Result<LoadedAssetBalances, String>)>,
    generation: Generation,
) -> Option<String> {
    match slot {
        Some((cached, Err(message))) if *cached == generation => Some(message.clone()),
        _ => None,
    }
}

/// 結果カードの外部リンクを作る。表は表示側(`ui::stock_search`)に置き、
/// ここではコードの埋め込みだけする
pub(crate) fn stock_link_urls(code: &str) -> Vec<(&'static str, String)> {
    crate::ui::stock_search::STOCK_LINKS
        .iter()
        .map(|(name, template)| (*name, template.replace(&format!("{{{}}}", "code"), code)))
        .collect()
}

/// タイルに載せる文言の集まり。表示の組み立て(`HoldingTilesView`)と分けて
/// 挙動の単体テストができるようにする
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HoldingTilesData {
    pub(crate) market: String,
    pub(crate) pnl: String,
    pub(crate) pnl_rate: String,
    pub(crate) pnl_negative: bool,
    pub(crate) pnl_positive: bool,
    pub(crate) pnl_rate_negative: bool,
    pub(crate) pnl_rate_positive: bool,
    pub(crate) current_price: String,
    pub(crate) price_as_of: String,
    pub(crate) quantity: String,
    pub(crate) average_price: Option<String>,
    pub(crate) purchase: String,
    /// 無配のときだけ真。1株配当・年間予想配当(税引前)・取得額利回りの3項目を
    /// 「無配」の1項目にまとめる(値はどれも無配と出るため)
    pub(crate) no_dividend: bool,
    pub(crate) per_share: String,
    pub(crate) per_share_negative: bool,
    pub(crate) per_share_positive: bool,
    pub(crate) annual: String,
    pub(crate) annual_negative: bool,
    pub(crate) annual_positive: bool,
    pub(crate) yield_text: String,
    pub(crate) yield_negative: bool,
    pub(crate) yield_positive: bool,
    pub(crate) account: Option<String>,
    /// 銘柄共通の項目(現在値・株価・1株配当)を出すか。合計だけに出し、口座ごとには出さない
    pub(crate) show_common: bool,
}

impl HoldingTilesData {
    fn of(input: TileInput<'_>) -> Self {
        let valuation = holding_valuation(&ValuationInput {
            current_price: input.current_price,
            shares: input.shares,
            total_purchase_amount: input.purchase,
        });
        let dividend = holding_dividend(input.code, input.shares, input.average_basis, input.maps);
        Self {
            market: format_row_valuation_amount(valuation.market_value),
            pnl: format_signed_row_valuation_amount(valuation.profit_loss.amount),
            pnl_rate: format_signed_valuation_rate(valuation.profit_loss.rate, 1),
            pnl_negative: is_negative_valuation(valuation.profit_loss.amount),
            pnl_positive: is_positive_valuation(valuation.profit_loss.amount),
            pnl_rate_negative: is_negative_rate(valuation.profit_loss.rate),
            pnl_rate_positive: is_positive_rate(valuation.profit_loss.rate),
            current_price: format::format_currency(input.current_price),
            price_as_of: labels::stock_price_point_value(input.price_as_of.as_deref()),
            quantity: labels::stock_shares_label(&format::format_number_value(input.shares)),
            average_price: input.average_tile.map(format::format_currency),
            purchase: format::format_currency(input.purchase),
            no_dividend: is_no_dividend(&dividend),
            per_share: format_dividend_per_share(
                &dividend,
                format::unit_price_decimals(dividend.per_share.into_iter()),
            ),
            per_share_negative: dividend.per_share.is_some_and(|value| value < 0.0),
            per_share_positive: dividend.per_share.is_some_and(|value| value > 0.0),
            annual: format_dividend_annual(&dividend),
            annual_negative: dividend.annual.is_some_and(|value| value < 0.0),
            annual_positive: dividend.annual.is_some_and(|value| value > 0.0),
            yield_text: format_dividend_yield(&dividend),
            yield_negative: is_negative_rate(dividend.yield_value),
            yield_positive: is_positive_rate(dividend.yield_value),
            account: input.account,
            show_common: input.show_common,
        }
    }

    pub(crate) fn total(group: &HoldingGroup, maps: &DividendMaps) -> Self {
        let single = group.rows.len() == 1;
        let account = single
            .then(|| group.rows.first().and_then(|row| row.account.clone()))
            .flatten();
        Self::of(TileInput {
            code: &group.code,
            current_price: group.current_price,
            price_as_of: group.price_as_of.clone(),
            shares: group.total_shares,
            average_tile: single.then(|| group.average_price()),
            average_basis: group.average_price(),
            purchase: group.total_purchase,
            maps,
            account,
            show_common: true,
        })
    }

    pub(crate) fn account(row: &HoldingView, group: &HoldingGroup, maps: &DividendMaps) -> Self {
        Self::of(TileInput {
            code: &group.code,
            current_price: row.current_price,
            price_as_of: group.price_as_of.clone(),
            shares: row.shares,
            average_tile: Some(row.average_price),
            average_basis: row.average_price,
            purchase: row.purchase,
            maps,
            account: row.account.clone(),
            show_common: false,
        })
    }
}

/// `HoldingTilesData::of` への入力。引数が増えすぎないよう1つにまとめる
struct TileInput<'a> {
    code: &'a str,
    current_price: f64,
    price_as_of: Option<String>,
    shares: f64,
    /// 取得単価のタイルに出す値。合計では出さないため None
    average_tile: Option<f64>,
    /// 配当利回りの分母。合計では加重平均を使う
    average_basis: f64,
    purchase: f64,
    maps: &'a DividendMaps,
    account: Option<String>,
    /// 銘柄共通の項目(現在値・株価・1株配当)を出すか
    show_common: bool,
}

/// 詳細が奇数項目だと末尾が1つ残るため利回りだけ全幅にする。
/// 無配で畳んだ分(合計は2項目・口座ごとは1項目)も引いて数える
pub(crate) fn detail_item_count(
    show_common: bool,
    has_average: bool,
    has_account: bool,
    collapsed: bool,
) -> usize {
    let count = 4
        + usize::from(show_common) * 3
        + usize::from(has_average)
        + usize::from(show_common && has_account);
    count - usize::from(collapsed) * if show_common { 2 } else { 1 }
}

/// 末尾が1つだけ残る段を作らないよう、利回り/無配の項目を全幅にする条件。
/// 2列(スマホ)は奇数、4列(PC)は4で割って1余るとき。戻り値は(スマホ, PC)
pub(crate) const fn dividend_tile_spans(count: usize) -> (bool, bool) {
    (count % 2 == 1, count % 4 == 1)
}

#[cfg(test)]
mod tests;
