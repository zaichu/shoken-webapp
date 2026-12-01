use crate::api::dto::Stock;
use crate::features::asset_balance;
use crate::features::asset_balance::{
    HoldingGroup, HoldingView, LoadedAssetBalances, ValuationInput,
};
use crate::features::dividend_per_share::DividendMaps;
use crate::session::Generation;
use crate::ui::format;
use crate::ui::labels;
use shared::normalize;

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

pub(crate) fn find_holding_group(views: &[HoldingView], code: &str) -> Option<HoldingGroup> {
    if code.is_empty() {
        return None;
    }
    asset_balance::group_holdings_by_code(views)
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

/// 表は表示側(`ui::stock_search`)に置き、ここではコードの埋め込みだけする
pub(crate) fn stock_link_urls(code: &str) -> Vec<(&'static str, String)> {
    crate::ui::stock_search::STOCK_LINKS
        .iter()
        .map(|(name, template)| (*name, template.replace(&format!("{{{}}}", "code"), code)))
        .collect()
}

/// 空表示の見出しに対応する説明。器(`ui::stock_search::EmptySearch`)へ渡す文言の対応表
pub(crate) fn empty_search_description(title: &str) -> &'static str {
    if title == labels::STOCK_SEARCH_INITIAL_TITLE {
        labels::STOCK_SEARCH_INITIAL_HINT
    } else {
        labels::STOCK_SEARCH_NO_RESULT_HINT
    }
}

/// 銘柄カードの表示名。全角英数字を半角にそろえる
pub(crate) fn stock_display_name(stock: &Stock) -> String {
    normalize::normalize_display_name(&stock.name)
}

/// 結果の見出しに出す株価。資産管理と同じ書式(現在値・前日比・株価の日付)で作る。
/// 値がないときは MISSING・取得不能で出し、呼び出し側は有無で分けずそのまま出す
pub(crate) struct StockPriceDisplay {
    pub(crate) current: String,
    pub(crate) day_change: String,
    pub(crate) day_negative: bool,
    pub(crate) day_positive: bool,
    pub(crate) as_of: String,
}

pub(crate) fn stock_price_display(stock: &Stock) -> StockPriceDisplay {
    let current_value = stock
        .price_as_of
        .as_ref()
        .and(stock.current_price.as_ref())
        .map(asset_balance::dec_to_f64);
    let day_value = if stock.price_as_of.is_some() && stock.prev_close.is_none() {
        None
    } else {
        match (&stock.current_price, &stock.prev_close) {
            (Some(current), Some(prev)) => {
                Some(asset_balance::dec_to_f64(current) - asset_balance::dec_to_f64(prev))
            }
            _ => None,
        }
    };
    StockPriceDisplay {
        current: current_value.map_or_else(
            || labels::MISSING.to_string(),
            crate::ui::format::format_currency,
        ),
        day_change: asset_balance::format_signed_row_valuation_amount(day_value),
        day_negative: asset_balance::is_negative_valuation(day_value),
        day_positive: asset_balance::is_positive_valuation(day_value),
        as_of: labels::stock_price_point_value(stock.price_as_of.as_deref()),
    }
}

/// 銘柄カードの4項目(市場・業種33・業種17・規模)。器(`ui::stock_search::StockInfoCard`)へ渡す
pub(crate) fn stock_meta(stock: &Stock) -> [(&'static str, String); 4] {
    [
        (
            labels::STOCK_SEARCH_META_MARKET,
            stock.market_category.clone(),
        ),
        (
            labels::STOCK_SEARCH_META_INDUSTRY_33,
            stock.industry_category_33.clone().unwrap_or_default(),
        ),
        (
            labels::STOCK_SEARCH_META_INDUSTRY_17,
            stock.industry_category_17.clone().unwrap_or_default(),
        ),
        (
            labels::STOCK_SEARCH_META_SIZE,
            stock.size_category.clone().unwrap_or_default(),
        ),
    ]
}

/// 保有情報の組み立てに要るもの。合計と口座ごとのタイル文言、複数口座かの別れ。
/// 器(`ui::stock_search`)へ渡す形に整え、表示の組み立て(view)は持たない
pub(crate) struct HoldingSectionData {
    pub(crate) multi: bool,
    pub(crate) total: HoldingTilesData,
    pub(crate) accounts: Vec<(Option<String>, HoldingTilesData)>,
}

pub(crate) fn holding_section_data(
    group: &HoldingGroup,
    maps: &DividendMaps,
) -> HoldingSectionData {
    HoldingSectionData {
        multi: group.rows.len() > 1,
        total: HoldingTilesData::total(group, maps),
        accounts: group
            .rows
            .iter()
            .map(|row| {
                (
                    row.account.clone(),
                    HoldingTilesData::account(row, group, maps),
                )
            })
            .collect(),
    }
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
        let valuation = asset_balance::holding_valuation(&ValuationInput {
            current_price: input.current_price,
            shares: input.shares,
            total_purchase_amount: input.purchase,
        });
        let dividend = asset_balance::holding_dividend(
            input.code,
            input.shares,
            input.average_basis,
            input.maps,
        );
        Self {
            market: asset_balance::format_row_valuation_amount(valuation.market_value),
            pnl: asset_balance::format_signed_row_valuation_amount(valuation.profit_loss.amount),
            pnl_rate: asset_balance::format_signed_valuation_rate(valuation.profit_loss.rate, 1),
            pnl_negative: asset_balance::is_negative_valuation(valuation.profit_loss.amount),
            pnl_positive: asset_balance::is_positive_valuation(valuation.profit_loss.amount),
            pnl_rate_negative: asset_balance::is_negative_rate(valuation.profit_loss.rate),
            pnl_rate_positive: asset_balance::is_positive_rate(valuation.profit_loss.rate),
            current_price: format::format_currency(input.current_price),
            price_as_of: labels::stock_price_point_value(input.price_as_of.as_deref()),
            quantity: labels::stock_shares_label(&format::format_number_value(input.shares)),
            average_price: input.average_tile.map(format::format_currency),
            purchase: format::format_currency(input.purchase),
            no_dividend: asset_balance::is_no_dividend(&dividend),
            per_share: asset_balance::format_dividend_per_share(
                &dividend,
                format::unit_price_decimals(dividend.per_share.into_iter()),
            ),
            per_share_negative: dividend.per_share.is_some_and(|value| value < 0.0),
            per_share_positive: dividend.per_share.is_some_and(|value| value > 0.0),
            annual: asset_balance::format_dividend_annual(&dividend),
            annual_negative: dividend.annual.is_some_and(|value| value < 0.0),
            annual_positive: dividend.annual.is_some_and(|value| value > 0.0),
            yield_text: asset_balance::format_dividend_yield(&dividend),
            yield_negative: asset_balance::is_negative_rate(dividend.yield_value),
            yield_positive: asset_balance::is_positive_rate(dividend.yield_value),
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
