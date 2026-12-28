use crate::api::dto::{Stock, StockCandidates};
use crate::features::asset_balance;
use crate::features::asset_balance::{HoldingGroup, HoldingView, ValuationInput};
use crate::features::dividend_per_share::DividendMaps;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::stock_search::StockPrice;
use crate::ui::summary::SummaryTone;
use rust_decimal::Decimal;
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

/// 表は表示側(`ui::stock_search`)に置き、ここではコードの埋め込みだけする
pub(crate) fn stock_link_urls(code: &str) -> Vec<crate::ui::stock_search::StockLinkGroup> {
    crate::ui::stock_search::STOCK_LINKS
        .into_iter()
        .map(|(title, templates)| {
            let links = templates
                .iter()
                .map(|(name, template)| (*name, template.replace(&format!("{{{}}}", "code"), code)))
                .collect();
            (title, links)
        })
        .collect()
}

/// 銘柄の表示名。全角英数字を半角にそろえる
pub(crate) fn stock_display_name(stock: &Stock) -> String {
    normalize::normalize_display_name(&stock.name)
}

pub(crate) fn stock_price_display(stock: &Stock) -> Option<StockPrice> {
    let current = stock
        .price_as_of
        .as_ref()
        .and(stock.current_price)
        .and_then(shared::price::available)?;
    let day_change = stock.prev_close.map(|prev| current - prev);
    Some(StockPrice {
        current: shared::format::format_currency(current),
        day_change: asset_balance::format_signed_row_valuation_amount(day_change),
        day_tone: asset_balance::valuation_tone(day_change),
        as_of: labels::stock_price_short_value(stock.price_as_of.as_deref()),
    })
}

pub(crate) fn stock_meta(stock: &Stock) -> String {
    [
        Some(stock.market_category.as_str()),
        stock.industry_category_33.as_deref(),
        stock.size_category.as_deref(),
    ]
    .into_iter()
    .flatten()
    .map(str::trim)
    .filter(|value| !value.is_empty())
    .collect::<Vec<_>>()
    .join(labels::STOCK_META_SEPARATOR)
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
    pub(crate) pnl_tone: SummaryTone,
    pub(crate) pnl_rate_tone: SummaryTone,
    pub(crate) current_price: String,
    pub(crate) price_as_of: String,
    pub(crate) quantity: String,
    pub(crate) average_price: Option<String>,
    pub(crate) purchase: String,
    /// 無配のときだけ真。1株配当・年間予想配当(税引前)・取得額利回りの3項目を
    /// 「無配」の1項目にまとめる(値はどれも無配と出るため)
    pub(crate) no_dividend: bool,
    pub(crate) per_share: String,
    pub(crate) annual: String,
    pub(crate) yield_text: String,
    pub(crate) account: Option<String>,
    /// 銘柄共通の項目(現在値・1株配当)を出すか。合計だけに出し、口座ごとには出さない
    pub(crate) show_common: bool,
}

impl HoldingTilesData {
    fn of(input: TileInput<'_>) -> Self {
        let valuation = input.valuation;
        let dividend = asset_balance::holding_dividend(
            input.code,
            asset_balance::dec_to_f64(&input.shares),
            asset_balance::dec_to_f64(&input.average_basis),
            input.maps,
        );
        Self {
            market: asset_balance::format_row_valuation_amount(valuation.market_value),
            pnl: asset_balance::format_signed_row_valuation_amount(valuation.profit_loss.amount),
            pnl_rate: asset_balance::format_signed_valuation_rate(valuation.profit_loss.rate, 1),
            pnl_tone: asset_balance::valuation_tone(valuation.profit_loss.amount),
            pnl_rate_tone: asset_balance::rate_tone(valuation.profit_loss.rate),
            current_price: format::format_current_price(input.current_price),
            price_as_of: labels::stock_price_short_value(input.price_as_of.as_deref()),
            quantity: labels::stock_shares_label(&shared::format::format_number(input.shares, 2)),
            average_price: input.average_tile.map(average_price_text),
            purchase: shared::format::format_currency(input.purchase),
            no_dividend: asset_balance::is_no_dividend(&dividend),
            per_share: asset_balance::format_dividend_per_share(
                &dividend,
                format::unit_price_decimals(dividend.per_share.into_iter()),
            ),
            annual: asset_balance::format_dividend_annual(&dividend),
            yield_text: asset_balance::format_dividend_yield(&dividend),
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
            valuation: group.valuation(),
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
            valuation: asset_balance::holding_valuation(&ValuationInput::from(row)),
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
    valuation: asset_balance::HoldingValuation,
    current_price: Decimal,
    price_as_of: Option<String>,
    shares: Decimal,
    /// 取得単価のタイルに出す値。合計では出さないため None
    average_tile: Option<Decimal>,
    /// 配当利回りの分母。合計では加重平均を使う
    average_basis: Decimal,
    purchase: Decimal,
    maps: &'a DividendMaps,
    account: Option<String>,
    /// 銘柄共通の項目(現在値・1株配当)を出すか
    show_common: bool,
}

/// 保有情報の1行。資産管理のスマホの集計の帯と同じく左にラベル・右に値で並べ、
/// 格子の2列見せはやめる。色は評価損益だけに付け、配当・利回り・単価は付けない
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HoldingRow {
    pub(crate) label: String,
    pub(crate) label_note: String,
    pub(crate) value: String,
    pub(crate) rate: String,
    pub(crate) tone: SummaryTone,
    pub(crate) rate_tone: SummaryTone,
}

const fn plain_row(label: String, value: String) -> HoldingRow {
    HoldingRow {
        label,
        label_note: String::new(),
        value,
        rate: String::new(),
        tone: SummaryTone::Neutral,
        rate_tone: SummaryTone::Neutral,
    }
}

fn average_price_text(price: Decimal) -> String {
    format::format_price(price, format::price_decimals(std::iter::once(price)))
}

pub(crate) fn holding_columns(
    data: &HoldingTilesData,
    group: &HoldingGroup,
    show_price: bool,
) -> [(&'static str, Vec<HoldingRow>); 3] {
    let account = if group.rows.len() > 1 {
        labels::STOCK_HOLDING_TOTAL
    } else {
        data.account.as_deref().unwrap_or(labels::MISSING)
    };
    let acquisition = vec![
        plain_row(labels::ACCOUNT.to_string(), account.to_string()),
        plain_row(
            labels::AVERAGE_PRICE.to_string(),
            average_price_text(group.average_price()),
        ),
        plain_row(labels::TOTAL_ACQUISITION.to_string(), data.purchase.clone()),
    ];
    let mut valuation = valuation_rows(data, show_price);
    valuation.insert(
        0,
        plain_row(labels::QUANTITY.to_string(), data.quantity.clone()),
    );
    [
        (labels::STOCK_ACQUISITION, acquisition),
        (labels::STOCK_VALUATION, valuation),
        (labels::STOCK_DIVIDEND, dividend_rows(data)),
    ]
}

fn valuation_rows(data: &HoldingTilesData, show_price: bool) -> Vec<HoldingRow> {
    let mut rows = vec![
        plain_row(labels::MARKET_VALUE.to_string(), data.market.clone()),
        HoldingRow {
            label: labels::VALUATION_PROFIT_LOSS.to_string(),
            label_note: String::new(),
            value: data.pnl.clone(),
            rate: data.pnl_rate.clone(),
            tone: data.pnl_tone,
            rate_tone: data.pnl_rate_tone,
        },
    ];
    if show_price {
        rows.push(HoldingRow {
            label: labels::CURRENT_PRICE.to_string(),
            label_note: data.price_as_of.clone(),
            value: data.current_price.clone(),
            rate: String::new(),
            tone: SummaryTone::Neutral,
            rate_tone: SummaryTone::Neutral,
        });
    }
    rows
}

pub(crate) fn holding_rows(data: &HoldingTilesData, show_price: bool) -> Vec<HoldingRow> {
    let mut rows = valuation_rows(data, show_price);
    rows.push(plain_row(
        labels::QUANTITY.to_string(),
        data.quantity.clone(),
    ));
    if let Some(average) = data.average_price.clone() {
        rows.push(plain_row(labels::AVERAGE_PRICE.to_string(), average));
    }
    rows.push(plain_row(
        labels::TOTAL_ACQUISITION.to_string(),
        data.purchase.clone(),
    ));
    if let Some(account) = data.show_common.then(|| data.account.clone()).flatten() {
        rows.push(plain_row(labels::ACCOUNT.to_string(), account));
    }
    rows.extend(dividend_rows(data));
    rows
}

fn dividend_rows(data: &HoldingTilesData) -> Vec<HoldingRow> {
    let mut rows = Vec::new();
    if !data.no_dividend && data.show_common {
        rows.push(plain_row(
            labels::PER_SHARE_DIVIDEND.to_string(),
            data.per_share.clone(),
        ));
    }
    rows.push(plain_row(
        labels::ANNUAL_EXPECTED_DIVIDEND.to_string(),
        data.annual.clone(),
    ));
    if !data.no_dividend {
        rows.push(plain_row(
            labels::ACQUISITION_YIELD.to_string(),
            data.yield_text.clone(),
        ));
    }
    rows
}

/// 入力中の逐次検索を始める文字数。資産管理・取引明細の即時反映と同じ操作感にする
pub(crate) const LIVE_SEARCH_MIN_CHARS: usize = 2;

/// 候補の1回の表示件数。続きは「さらに表示」で足す
pub(crate) const CANDIDATE_PAGE_SIZE: u16 = 20;

/// 候補の表示上限。バックエンドの候補APIの上限に合わせる
pub(crate) const CANDIDATE_LIMIT_MAX: u16 = 100;

/// 「さらに表示」で続きを取れるか。上限まで出したら、残りは検索語を足して探す
pub(crate) fn has_more_candidates(candidates: &StockCandidates) -> bool {
    candidates.truncated && candidates.items.len() < usize::from(self::CANDIDATE_LIMIT_MAX)
}

/// 入力中の逐次検索の対象になるか。2文字から打つのを止めて少し待ってから出す
pub(crate) fn is_live_searchable(query: &str) -> bool {
    query.trim().chars().count() >= LIVE_SEARCH_MIN_CHARS
}

/// 入力に合う部分を太字にするための区切り。元の表記を保ったまま一致だけ印を付ける
pub(crate) fn highlight_parts(text: &str, query: &str) -> Vec<(String, bool)> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return vec![(text.to_string(), false)];
    }
    let normalized_text: Vec<char> = shared::normalize::normalize_display_name(text)
        .to_lowercase()
        .chars()
        .collect();
    let normalized_query: Vec<char> = shared::normalize::normalize_display_name(trimmed)
        .to_lowercase()
        .chars()
        .collect();
    if normalized_query.is_empty()
        || normalized_text.len() != text.chars().count()
        || normalized_query.len() > normalized_text.len()
    {
        return vec![(text.to_string(), false)];
    }
    let mut ranges = Vec::new();
    let mut start = 0;
    while start + normalized_query.len() <= normalized_text.len() {
        if normalized_text[start..start + normalized_query.len()] == normalized_query[..] {
            ranges.push((start, start + normalized_query.len()));
            start += normalized_query.len();
        } else {
            start += 1;
        }
    }
    if ranges.is_empty() {
        return vec![(text.to_string(), false)];
    }
    let chars: Vec<char> = text.chars().collect();
    let mut parts = Vec::new();
    let mut cursor = 0;
    for (range_start, range_end) in ranges {
        if cursor < range_start {
            parts.push((chars[cursor..range_start].iter().collect(), false));
        }
        parts.push((chars[range_start..range_end].iter().collect(), true));
        cursor = range_end;
    }
    if cursor < chars.len() {
        parts.push((chars[cursor..].iter().collect(), false));
    }
    parts
}

/// 保有銘柄を評価額の大きい順に並べる。入力の前はこの順で同じ表の形で出す
pub(crate) fn held_groups_by_market_value(views: &[HoldingView]) -> Vec<HoldingGroup> {
    let mut groups = asset_balance::group_holdings_by_code(views);
    groups.sort_by(|left, right| {
        right
            .market_value()
            .cmp(&left.market_value())
            .then_with(|| left.code.cmp(&right.code))
    });
    groups
}

/// 候補の現在値・前日比に使う保有の価格。口座が複数あっても単価は同じため先頭を使う
pub(crate) fn price_for_code(
    views: &[HoldingView],
    code: &str,
) -> Option<(Decimal, Option<Decimal>)> {
    views
        .iter()
        .find(|view| view.code == code)
        .map(|view| (view.current_price, view.day_change))
}

/// 候補の表の1行。保有があれば現在値・前日比と保有の印を付け、無ければ「—」にする
pub(crate) fn candidate_table_rows(
    candidates: &[Stock],
    views: &[HoldingView],
    query: &str,
) -> Vec<crate::ui::stock_search::CandidateTableRow> {
    candidates
        .iter()
        .map(|stock| {
            let name = stock_display_name(stock);
            let held_price = price_for_code(views, &stock.code);
            let (price_text, day_change_text, tone) = held_price.map_or_else(
                || {
                    (
                        labels::MISSING.to_string(),
                        labels::MISSING.to_string(),
                        SummaryTone::Neutral,
                    )
                },
                |(price, change)| {
                    (
                        format::format_current_price(price),
                        asset_balance::format_signed_row_valuation_amount(change),
                        asset_balance::valuation_tone(change),
                    )
                },
            );
            let row = crate::ui::stock_search::CandidateRow {
                code: stock.code.clone(),
                name: name.clone(),
                price_text,
                day_change_text,
                day_change_tone: tone,
                held: held_price.is_some(),
            };
            crate::ui::stock_search::CandidateTableRow {
                row,
                name_parts: highlight_parts(&name, query),
                code_parts: highlight_parts(&stock.code, query),
            }
        })
        .collect()
}

pub(crate) fn side_candidate_rows(
    candidates: &[Stock],
    views: &[HoldingView],
) -> Vec<crate::ui::stock_search::CandidateTableRow> {
    let mut rows = candidate_table_rows(candidates, views, "");
    for (item, stock) in rows.iter_mut().zip(candidates) {
        if let Some(price) = stock_price_display(stock) {
            item.row.price_text = price.current;
            item.row.day_change_text = price.day_change;
            item.row.day_change_tone = price.day_tone;
        }
    }
    rows
}

/// 入力の前に出す保有の表の行。評価額の大きい順
pub(crate) fn held_table_rows(
    groups: &[HoldingGroup],
) -> Vec<crate::ui::stock_search::CandidateTableRow> {
    groups
        .iter()
        .map(|group| {
            let change = group.rows.first().and_then(|row| row.day_change);
            let row = crate::ui::stock_search::CandidateRow {
                code: group.code.clone(),
                name: group.name.clone(),
                price_text: format::format_current_price(group.current_price),
                day_change_text: asset_balance::format_signed_row_valuation_amount(change),
                day_change_tone: asset_balance::valuation_tone(change),
                held: true,
            };
            crate::ui::stock_search::CandidateTableRow {
                row,
                name_parts: vec![(group.name.clone(), false)],
                code_parts: vec![(group.code.clone(), false)],
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
