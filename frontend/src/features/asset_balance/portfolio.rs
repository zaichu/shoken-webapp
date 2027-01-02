//! 資産管理の構成比一覧と並べ替えの純粋ロジック。

pub mod donut;

use crate::features::asset_balance::AssetKind;
use crate::features::asset_balance::fund::FundView;
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::holdings::{HoldingDividend, HoldingView};
use crate::features::asset_balance::model;
use crate::features::asset_balance::model::ValuationInput;
use crate::ui::badge;
use crate::ui::labels;
use crate::ui::labels::UnavailableKind;
use crate::urls;
use rust_decimal::Decimal;
use std::cmp::Ordering;
use std::collections::HashMap;

/// 一覧の並べ替え対象。`label` は画面の表示、`value` は選択欄と保存に使う
pub(crate) trait SortTarget: Copy + PartialEq + Send + Sync + 'static {
    fn label(self) -> &'static str;
    /// タブで呼び名が変わる列は、その表の見出しと同じ名前を返す
    fn label_in(self, _tab: AssetKind, _period: bool) -> &'static str {
        self.label()
    }
    fn sort_kind(self) -> labels::SortKind {
        labels::SortKind::Number
    }
    fn initial_order(self) -> SortOrder {
        if self.sort_kind().initial_descending() {
            SortOrder::Desc
        } else {
            SortOrder::Asc
        }
    }
    fn value(self) -> &'static str;
}

/// 並べ替えの指標。
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SortKey {
    MarketValue,
    ProfitLoss,
    Dividend,
    Yield,
}

impl SortKey {
    /// 絞り込み行の選択肢
    pub(crate) const ALL: [Self; 4] = [
        Self::MarketValue,
        Self::ProfitLoss,
        Self::Dividend,
        Self::Yield,
    ];

    pub(crate) fn from_value(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|key| key.value() == value)
    }
}

impl SortTarget for SortKey {
    fn label(self) -> &'static str {
        match self {
            Self::MarketValue => labels::MARKET_VALUE,
            Self::ProfitLoss => labels::VALUATION_PROFIT_LOSS,
            Self::Dividend => labels::ANNUAL_EXPECTED_DIVIDEND,
            Self::Yield => labels::ACQUISITION_YIELD,
        }
    }

    fn value(self) -> &'static str {
        match self {
            Self::MarketValue => "market_value",
            Self::ProfitLoss => "profit_loss",
            Self::Dividend => "dividend",
            Self::Yield => "yield",
        }
    }
}

/// 並べ替えの方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SortOrder {
    Desc,
    Asc,
}

impl SortOrder {
    pub(crate) fn label(self, target: impl SortTarget) -> &'static str {
        target.sort_kind().order_label(self == Self::Desc)
    }

    /// localStorage への保存値
    pub(crate) const fn value(self) -> &'static str {
        match self {
            Self::Desc => "desc",
            Self::Asc => "asc",
        }
    }

    pub(crate) fn from_value(value: &str) -> Option<Self> {
        match value {
            "desc" => Some(Self::Desc),
            "asc" => Some(Self::Asc),
            _ => None,
        }
    }
}

/// 並べ替えの入力1件。
#[derive(Clone)]
pub struct SortInput<'a> {
    pub code: &'a str,
    pub valuation: ValuationInput,
    pub dividend: &'a HoldingDividend,
}

/// 並べ替えの方向に従って比較する。
/// 算出不能値は昇降どちらでも末尾。同値はコード順。
fn compare_sort(a: &SortInput<'_>, b: &SortInput<'_>, key: SortKey, order: SortOrder) -> Ordering {
    let tie = a.code.cmp(b.code);
    let valuation = |input: &SortInput<'_>| model::holding_valuation(&input.valuation);
    match key {
        SortKey::MarketValue => compare_sort_values(
            valuation(a).market_value,
            valuation(b).market_value,
            Decimal::cmp,
            order,
            tie,
        ),
        SortKey::ProfitLoss => compare_sort_values(
            valuation(a).profit_loss.amount,
            valuation(b).profit_loss.amount,
            Decimal::cmp,
            order,
            tie,
        ),
        SortKey::Dividend => compare_sort_values(
            a.dividend.annual,
            b.dividend.annual,
            f64::total_cmp,
            order,
            tie,
        ),
        SortKey::Yield => compare_sort_values(
            a.dividend.yield_value,
            b.dividend.yield_value,
            f64::total_cmp,
            order,
            tie,
        ),
    }
}

pub(crate) fn compare_sort_values<T>(
    a: Option<T>,
    b: Option<T>,
    compare: fn(&T, &T) -> Ordering,
    order: SortOrder,
    tie: Ordering,
) -> Ordering {
    let ordering = match (a, b) {
        (Some(a), Some(b)) => match order {
            SortOrder::Desc => compare(&b, &a),
            SortOrder::Asc => compare(&a, &b),
        },
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
    };
    if ordering == Ordering::Equal {
        tie
    } else {
        ordering
    }
}

/// 保有銘柄を並べ替える。検索後の全対象を並べてから件数制限する。
pub fn sort_holdings<'a, I>(inputs: I, key: SortKey, order: SortOrder) -> Vec<usize>
where
    I: IntoIterator<Item = SortInput<'a>>,
{
    let mut indexed: Vec<(usize, SortInput<'_>)> = inputs.into_iter().enumerate().collect();
    indexed.sort_by(|(a_index, a), (b_index, b)| {
        let ordering = compare_sort(a, b, key, order);
        if ordering == Ordering::Equal {
            a_index.cmp(b_index)
        } else {
            ordering
        }
    });
    indexed.into_iter().map(|(index, _)| index).collect()
}

#[cfg(test)]
mod tests;

/// 構成比の区分切り替え(銘柄別/商品別/口座別)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompositionGroup {
    Holding,
    Product,
    Account,
}

impl CompositionGroup {
    pub(crate) const ALL: [Self; 3] = [Self::Holding, Self::Product, Self::Account];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Holding => labels::COMPOSITION_GROUP_HOLDING,
            Self::Product => labels::COMPOSITION_GROUP_PRODUCT,
            Self::Account => labels::COMPOSITION_GROUP_ACCOUNT,
        }
    }

    pub(crate) const fn value(self) -> &'static str {
        match self {
            Self::Holding => "holding",
            Self::Product => "product",
            Self::Account => "account",
        }
    }
}

/// 構成比の基準切り替え(評価額/年間配当)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompositionBasis {
    MarketValue,
    Dividend,
}

impl CompositionBasis {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::MarketValue => labels::MARKET_VALUE,
            Self::Dividend => labels::ANNUAL_EXPECTED_DIVIDEND,
        }
    }

    pub(crate) const fn value(self) -> &'static str {
        match self {
            Self::MarketValue => "market_value",
            Self::Dividend => "dividend",
        }
    }
}

/// 構成比の商品種別。商品別の区分名になる
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompositionProduct {
    Stock,
    Fund,
}

impl CompositionProduct {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Stock => labels::DOMESTIC_STOCK,
            Self::Fund => labels::MUTUAL_FUND,
        }
    }
}

/// 構成比の入力1行(国内株式・投資信託共通)。`basis` と並べて渡す
#[derive(Clone, Debug, PartialEq)]
pub struct CompositionSource {
    pub name: String,
    pub sub: String,
    pub account: Option<String>,
    pub product: CompositionProduct,
    pub href: Option<String>,
}

/// 国内株式と投資信託の保有行を構成比の入力にそろえる。
/// 投資信託の sub は分配金コース(銘柄名だけでは区別できない行があるため)
pub fn composition_sources(views: &[HoldingView], funds: &[FundView]) -> Vec<CompositionSource> {
    views
        .iter()
        .map(|view| CompositionSource {
            name: view.name.clone(),
            sub: view.code.clone(),
            account: view.account.clone(),
            product: CompositionProduct::Stock,
            href: Some(holdings::holding_stock_href(&view.code)),
        })
        .chain(funds.iter().map(|view| CompositionSource {
            name: view.name.clone(),
            sub: crate::ui::format::text_or_missing(view.course.as_deref()).to_owned(),
            account: Some(view.account.clone()),
            product: CompositionProduct::Fund,
            href: view.id.as_ref().map(urls::fund_holding_href),
        }))
        .collect()
}

pub(super) fn dividend_funds(funds: &[FundView]) -> Vec<FundView> {
    let mut sorted: Vec<_> = funds
        .iter()
        .map(|view| {
            (
                shared::normalize::normalize_display_name(shared::fund_name::current(
                    view.name.trim(),
                )),
                crate::features::dividend_per_share::account_name(&view.account),
                view,
            )
        })
        .collect();
    sorted.sort_by(|a, b| (&a.0, &a.1, &a.2.name).cmp(&(&b.0, &b.1, &b.2.name)));
    let mut result = Vec::new();
    for fund in sorted.chunk_by(|a, b| a.0 == b.0) {
        let first = fund[0].2;
        for account in fund.chunk_by(|a, b| a.1 == b.1) {
            let mut view = account[0].2.clone();
            shared::fund_name::current(&first.name).clone_into(&mut view.name);
            if account.iter().any(|(_, _, row)| row.course != view.course) {
                view.course = Some(labels::FUND_COURSE_TOTAL.to_string());
                view.id = None;
            }
            result.push(view);
        }
    }
    result
}

#[derive(Clone, Debug, PartialEq)]
pub struct FundAccount {
    pub account: String,
    pub href: Option<String>,
    pub value: Option<f64>,
    pub missing: Option<UnavailableKind>,
}

/// 構成比の区分1行。`value` は基準の金額で、算出不可は `None`(一覧の末尾に置く)。
/// `missing` は算出不可の理由。値がある行は `None`
#[derive(Clone, Debug, PartialEq)]
pub struct CompositionEntry {
    pub color_key: String,
    pub name: String,
    pub sub: String,
    pub value: Option<f64>,
    pub missing: Option<UnavailableKind>,
    pub holdings: usize,
    pub href: Option<String>,
    pub fund_accounts: Vec<FundAccount>,
    display_percentage: f64,
}

/// 算出不可の区分が混ざるときの理由のまとめ方。対象外だけの集まりは
/// 対象外、取得中が1行でもあれば取得中、無配だけなら無配、それ以外は欠測
pub fn combine_missing_causes(causes: &[UnavailableKind]) -> UnavailableKind {
    if causes
        .iter()
        .all(|cause| *cause == UnavailableKind::OutOfScope)
    {
        UnavailableKind::OutOfScope
    } else if causes.contains(&UnavailableKind::Pending) {
        UnavailableKind::Pending
    } else if causes.contains(&UnavailableKind::Missing) {
        UnavailableKind::Missing
    } else if causes
        .iter()
        .all(|cause| *cause == UnavailableKind::NoDividend)
    {
        UnavailableKind::NoDividend
    } else {
        UnavailableKind::Unavailable
    }
}

/// 区分を金額の降順に並べる。算出不可は末尾、同値は入力順を保つ
fn sort_composition_entries(entries: &mut [CompositionEntry]) {
    entries.sort_by(|a, b| match (b.value, a.value) {
        (Some(rhs), Some(lhs)) => rhs.total_cmp(&lhs),
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
    });
}

/// 保有行を区分にまとめる。テスト用の旧入口。表示は
/// `composition_entries_with_causes` を使う
#[cfg(test)]
pub fn composition_entries(
    sources: &[CompositionSource],
    group: CompositionGroup,
    basis: &[Option<f64>],
) -> Vec<CompositionEntry> {
    composition_entries_with_causes(sources, group, basis, &vec![None; basis.len()])
}

/// `composition_entries` に行ごとの算出不可の理由を添える版。区分の理由は
/// 行の理由を `combine_missing_causes` でまとめる。取得中の区分は部分合計を出さない
pub fn composition_entries_with_causes(
    sources: &[CompositionSource],
    group: CompositionGroup,
    basis: &[Option<f64>],
    causes: &[Option<UnavailableKind>],
) -> Vec<CompositionEntry> {
    let mut entries: Vec<CompositionEntry> = Vec::new();
    let mut positions: HashMap<(String, String), usize> = HashMap::new();
    let mut member_causes: Vec<Vec<UnavailableKind>> = Vec::new();
    for ((source, value), cause) in sources
        .iter()
        .zip(basis.iter().copied())
        .zip(causes.iter().copied().chain(std::iter::repeat(None)))
    {
        let account_label = || {
            source.account.as_deref().map_or_else(
                || labels::unavailable_text(UnavailableKind::Unassigned).to_string(),
                |account| badge::account_display_name(account).to_string(),
            )
        };
        let color_key = match group {
            CompositionGroup::Holding => match source.product {
                CompositionProduct::Stock => source.sub.clone(),
                CompositionProduct::Fund => source.name.clone(),
            },
            CompositionGroup::Product => source.product.label().to_string(),
            CompositionGroup::Account => account_label(),
        };
        let (key, name, sub) = match group {
            CompositionGroup::Holding => (
                (color_key.clone(), source.sub.clone()),
                source.name.clone(),
                source.sub.clone(),
            ),
            CompositionGroup::Product => (
                (color_key.clone(), String::new()),
                color_key.clone(),
                String::new(),
            ),
            CompositionGroup::Account => (
                (source.account.clone().unwrap_or_default(), String::new()),
                color_key.clone(),
                String::new(),
            ),
        };
        let position = *positions.entry(key).or_insert(entries.len());
        if position == entries.len() {
            entries.push(CompositionEntry {
                color_key,
                name,
                sub,
                value: None,
                missing: None,
                holdings: 0,
                href: source.href.clone(),
                fund_accounts: Vec::new(),
                display_percentage: 0.0,
            });
            member_causes.push(Vec::new());
        }
        let entry = &mut entries[position];
        if group == CompositionGroup::Holding && source.product == CompositionProduct::Fund {
            entry.fund_accounts.push(FundAccount {
                account: account_label(),
                href: source.href.clone(),
                value,
                missing: cause,
            });
        }
        if entry.holdings == 0 {
            entry.value = value;
        } else if let Some(value) = value {
            entry.value = Some(entry.value.unwrap_or(0.0) + value);
        }
        if let Some(cause) = cause {
            member_causes[position].push(cause);
        }
        entry.holdings += 1;
        if entry.holdings > 1 && (group != CompositionGroup::Holding || entry.href != source.href) {
            entry.href = None;
        }
    }
    for (entry, causes) in entries.iter_mut().zip(member_causes.iter()) {
        if causes.contains(&UnavailableKind::Pending) {
            entry.value = None;
        }
        if entry.value.is_none() && !causes.is_empty() {
            entry.missing = Some(combine_missing_causes(causes));
        } else if group == CompositionGroup::Holding
            && entry.value == Some(0.0)
            && causes.contains(&UnavailableKind::NoDividend)
        {
            entry.missing = Some(UnavailableKind::NoDividend);
        }
    }
    sort_composition_entries(&mut entries);
    // コースをまとめた後に端数を配り直すと、無関係な銘柄の表示も0.1ポイント動く。
    let amounts: Vec<_> = entries
        .iter()
        .map(|entry| entry.value.unwrap_or_default())
        .collect();
    let rounded = model::largest_remainder_percents(&amounts, 1);
    for (entry, percentage) in entries.iter_mut().zip(rounded) {
        entry.display_percentage = percentage;
    }
    entries
}

pub(super) fn merge_dividend_courses(entries: Vec<CompositionEntry>) -> Vec<CompositionEntry> {
    let mut merged: Vec<CompositionEntry> = Vec::new();
    let mut positions = HashMap::new();
    for entry in entries {
        if entry.fund_accounts.is_empty() {
            merged.push(entry);
            continue;
        }
        let index = *positions.entry(entry.name.clone()).or_insert(merged.len());
        if index == merged.len() {
            merged.push(entry);
            continue;
        }
        let fund = &mut merged[index];
        fund.sub = labels::FUND_COURSE_TOTAL.to_string();
        fund.href = None;
        if let Some(value) = entry.value {
            fund.value = Some(fund.value.unwrap_or_default() + value);
            fund.missing = None;
        }
        fund.display_percentage += entry.display_percentage;
        fund.holdings += entry.holdings;
        fund.fund_accounts.extend(entry.fund_accounts);
        fund.fund_accounts.sort_by(|a, b| a.account.cmp(&b.account));
    }
    sort_composition_entries(&mut merged);
    merged
}

pub fn composition_percentages(values: &[Option<f64>]) -> (f64, Vec<Option<f64>>) {
    let raw: Vec<f64> = values.iter().map(|value| value.unwrap_or(0.0)).collect();
    let total: f64 = raw.iter().map(|value| value.abs()).sum();
    if total <= 0.0 {
        return (total, vec![None; values.len()]);
    }
    let percentages = model::chart_percentages(&raw)
        .into_iter()
        .zip(values)
        .map(|(percentage, value)| value.and(percentage))
        .collect();
    (total, percentages)
}

/// ドーナツ横の凡例に出す上位の件数。比率の大きい順に必ずここまで出し、
/// 残りは「ほか N 件」にまとめる
pub const COMPOSITION_LEGEND_MAX: usize = 5;

const COMPOSITION_REST_COLOR: usize = 6;
const COMPOSITION_REST_ALT_COLOR: usize = 7;

/// 商品と口座の色。ホームと同じ色になるよう名前に固定する
const FALLBACK_CHART_COLORS: [usize; 5] = [0, 1, 2, 4, 5];
pub fn composition_color(key: &str) -> usize {
    match key {
        labels::DOMESTIC_STOCK | labels::ACCOUNT_SPECIFIC => 0,
        labels::MUTUAL_FUND | labels::ACCOUNT_NISA_GROWTH => 1,
        labels::ACCOUNT_OLD_NISA => 2,
        labels::ACCOUNT_SPECIFIC_GENERAL => 3,
        labels::ACCOUNT_NISA_TSUMITATE => 4,
        labels::ACCOUNT_GENERAL => 5,
        _ => {
            let index = key.bytes().fold(2_166_136_261_u32, |hash, byte| {
                (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
            }) as usize
                % FALLBACK_CHART_COLORS.len();
            FALLBACK_CHART_COLORS[index]
        }
    }
}

pub const fn composition_fill_class(color: usize) -> &'static str {
    match color {
        0 => "bg-chart-1",
        1 => "bg-chart-2",
        2 => "bg-chart-3",
        3 => "bg-chart-4",
        4 => "bg-chart-5",
        5 => "bg-chart-6",
        _ => "bg-chart-rest",
    }
}

pub const fn composition_slice_class(color: usize) -> &'static str {
    match color {
        0 => "comp-slice-0",
        1 => "comp-slice-1",
        2 => "comp-slice-2",
        3 => "comp-slice-3",
        4 => "comp-slice-4",
        5 => "comp-slice-5",
        COMPOSITION_REST_COLOR => "comp-slice-rest",
        _ => "comp-slice-rest-alt",
    }
}

/// 構成比の表示1行。割合は未丸めで、算出不可の行は `computable` が false
#[derive(Clone, Debug, PartialEq)]
pub struct CompositionRow {
    pub name: String,
    pub sub: String,
    pub value: Option<f64>,
    pub missing: Option<UnavailableKind>,
    pub percentage: f64,
    /// 小数1桁に丸め、全行の合計が 100% になるようにした割合
    pub display_percentage: f64,
    pub computable: bool,
    pub color: usize,
    pub holdings: usize,
    pub href: Option<String>,
}

/// 区分をドーナツと一覧に出す行に分ける。全区分を1行ずつ出し、
/// 「その他」にはまとめない。並びは entries のまま(比率の降順)。
/// 銘柄は色の数より多いため、凡例に出す上位だけに順に色を付け、残りは灰色にする。
/// 1%未満の切れには区切り線が無いので、隣どうしが分かるよう濃淡を交互にする
pub fn composition_rows(
    group: CompositionGroup,
    entries: &[CompositionEntry],
    percentages: &[Option<f64>],
) -> Vec<CompositionRow> {
    entries
        .iter()
        .zip(percentages.iter().copied())
        .enumerate()
        .map(|(index, (entry, percentage))| CompositionRow {
            name: entry.name.clone(),
            sub: entry.sub.clone(),
            value: entry.value,
            missing: entry.missing,
            percentage: percentage.unwrap_or(0.0),
            display_percentage: entry.display_percentage,
            computable: percentage.is_some(),
            color: match group {
                CompositionGroup::Holding if index < COMPOSITION_LEGEND_MAX => index,
                CompositionGroup::Holding if index % 2 == 1 => COMPOSITION_REST_COLOR,
                CompositionGroup::Holding => COMPOSITION_REST_ALT_COLOR,
                CompositionGroup::Product | CompositionGroup::Account => {
                    composition_color(&entry.color_key)
                }
            },
            holdings: entry.holdings,
            href: entry.href.clone(),
        })
        .collect()
}

/// ドーナツ横の凡例に分ける。比率の降順のまま先頭から最大件数を取り、
/// 残りの件数を返す。5件以下なら残りは0
pub fn composition_legend_split(total_rows: usize) -> (usize, usize) {
    let visible = total_rows.min(COMPOSITION_LEGEND_MAX);
    (visible, total_rows.saturating_sub(visible))
}
