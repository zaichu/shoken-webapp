use crate::features::asset_balance::csv::AssetBalanceRow;
use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::model;
use crate::features::asset_balance::model::ValuationInput;
use crate::features::dividend_per_share::DividendMaps;
use crate::ui::format;
use crate::ui::labels;
use rust_decimal::Decimal;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HoldingView {
    /// 保存済みレコードの ID。詳細ページのパスに使う。
    pub(crate) id: Option<String>,
    pub(crate) code: String,
    pub(crate) name: String,
    /// 口座区分。CSV の区切りから取れなかった行・旧データは None
    pub(crate) account: Option<String>,
    pub(crate) shares: Decimal,
    pub(crate) average_price: Decimal,
    pub(crate) purchase: Decimal,
    pub(crate) current_price: Decimal,
    /// 1株あたりの前日比。前日終値がない銘柄は None
    pub(crate) day_change: Option<Decimal>,
    /// 現在値の基準日（"YYYY-MM-DD"）。
    pub(crate) price_as_of: Option<String>,
}

impl From<&HoldingView> for ValuationInput {
    fn from(view: &HoldingView) -> Self {
        Self {
            current_price: view.current_price,
            shares: view.shares,
            total_purchase_amount: view.purchase,
        }
    }
}

/// 1株あたりの前日比。前日終値がない銘柄は None
pub(crate) fn day_change(row: &AssetBalanceRow) -> Option<Decimal> {
    shared::price::available(row.current_price)?;
    (row.price_as_of.is_none() || row.prev_close.is_some()).then_some(row.daily_change)
}

pub(crate) fn holding_view(row: &AssetBalanceRow) -> HoldingView {
    let name_source = if row.security_name.is_empty() {
        row.security_code.as_str()
    } else {
        row.security_name.as_str()
    };
    HoldingView {
        id: Some(row.id.to_string()),
        code: row.security_code.as_str().to_string(),
        name: model::normalize_display_name(name_source),
        account: row.account.as_ref().map(|a| a.as_str().to_string()),
        shares: row.shares,
        average_price: row.average_purchase_price,
        purchase: row.total_purchase_amount,
        current_price: row.current_price,
        day_change: day_change(row),
        price_as_of: row.price_as_of.clone(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HoldingDividend {
    pub(crate) per_share: Option<f64>,
    pub(crate) annual: Option<f64>,
    pub(crate) yield_value: Option<f64>,
    pub(crate) status: Option<String>,
    /// 推定の応答を受けたマップから作ったか。未応答は取得中と出す
    pub(crate) responded: bool,
}

/// 保有株の一覧と詳細で共有する1行分
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HoldingRow {
    pub(crate) view: HoldingView,
    pub(crate) dividend: HoldingDividend,
}

pub(crate) fn view_dividend(view: &HoldingView, maps: &DividendMaps) -> HoldingDividend {
    holding_dividend(
        &view.code,
        balance_format::dec_to_f64(&view.shares),
        balance_format::dec_to_f64(&view.average_price),
        maps,
    )
}

pub(crate) fn holding_dividend(
    code: &str,
    shares: f64,
    average_price: f64,
    maps: &DividendMaps,
) -> HoldingDividend {
    let status = maps.status.get(code).cloned();
    let responded = maps.responded;
    match status.as_deref() {
        Some("pending") => HoldingDividend {
            per_share: None,
            annual: None,
            yield_value: None,
            status,
            responded,
        },
        Some("zero") => HoldingDividend {
            per_share: Some(0.0),
            annual: Some(0.0),
            yield_value: Some(0.0),
            status,
            responded,
        },
        _ => match maps.per_share.get(code) {
            None => HoldingDividend {
                per_share: None,
                annual: None,
                yield_value: None,
                status,
                responded,
            },
            Some(per_share) => HoldingDividend {
                per_share: Some(*per_share),
                annual: Some(*per_share * shares),
                yield_value: if average_price > 0.0 {
                    Some(*per_share / average_price * 100.0)
                } else {
                    None
                },
                status,
                responded,
            },
        },
    }
}

pub(crate) fn is_no_dividend(dividend: &HoldingDividend) -> bool {
    dividend.status.as_deref() == Some("zero") || dividend.per_share == Some(0.0)
}

/// 配当表示が値なしのときの文言(対象外・取得できません・無配・取得中)。
/// 値があるときは `None`。表のセルは値なしを折り返しの印で出す
pub(crate) fn dividend_marker_text(dividend: &HoldingDividend) -> Option<&'static str> {
    dividend_display_kind(dividend).map(crate::ui::labels::unavailable_text)
}

/// 配当表示の種類。無配・欠測・未応答・表示可を区別する純粋な判定。
/// 推定の応答前は取得中(まだ失敗と決まったわけではない)にする
pub(crate) fn dividend_display_kind(
    dividend: &HoldingDividend,
) -> Option<crate::ui::labels::UnavailableKind> {
    if !dividend.responded {
        return Some(crate::ui::labels::UnavailableKind::Pending);
    }
    if dividend.status.as_deref() == Some("pending") {
        return None;
    }
    if dividend.status.as_deref() == Some("unknown") {
        return Some(labels::UnavailableKind::Missing);
    }
    if is_no_dividend(dividend) {
        return Some(crate::ui::labels::UnavailableKind::NoDividend);
    }
    match dividend.per_share {
        Some(_) => None,
        None => Some(crate::ui::labels::UnavailableKind::Unavailable),
    }
}

fn format_dividend_value(
    dividend: &HoldingDividend,
    value: Option<f64>,
    format: impl Fn(f64) -> String,
) -> String {
    if dividend.status.as_deref() == Some("pending") {
        return labels::CSV_MANAGE_FETCH_RUNNING.to_string();
    }
    dividend_display_kind(dividend).map_or_else(
        || {
            value.map_or_else(
                || labels::unavailable_text(labels::UnavailableKind::Unavailable).to_string(),
                format,
            )
        },
        |kind| labels::unavailable_text(kind).to_string(),
    )
}

/// 1株配当。列の中で小数桁がそろうよう decimals を渡す
pub(crate) fn format_dividend_per_share(dividend: &HoldingDividend, decimals: u32) -> String {
    format_dividend_value(dividend, dividend.per_share, |value| {
        format::format_unit_price(value, decimals)
    })
}

pub(crate) fn format_dividend_annual(dividend: &HoldingDividend) -> String {
    // 行ごとの年間配当は1円単位。表示単位は集計(サマリー)だけに使う
    format_dividend_value(dividend, dividend.annual, format::format_forecast_row)
}

pub(crate) fn format_dividend_yield(dividend: &HoldingDividend) -> String {
    format_dividend_value(
        dividend,
        dividend.yield_value,
        format::format_percentage_value,
    )
}

/// 銘柄画面(`/search?code=`)へのパス。資産管理の行・構成比・ホームの順位から使う
pub(crate) fn holding_stock_href(code: &str) -> String {
    format!("/search?code={}", urlencoding::encode(code))
}

/// 同一銘柄の保有行の集まり。口座が複数の銘柄は合計と口座ごとの内訳を出す
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HoldingGroup {
    pub(crate) code: String,
    pub(crate) name: String,
    pub(crate) current_price: Decimal,
    pub(crate) price_as_of: Option<String>,
    pub(crate) rows: Vec<HoldingView>,
    pub(crate) total_shares: Decimal,
    pub(crate) total_purchase: Decimal,
}

impl HoldingGroup {
    fn priced_rows(&self) -> impl Iterator<Item = &HoldingView> {
        self.rows
            .iter()
            .filter(|row| shared::price::available(row.current_price).is_some())
    }

    pub(crate) fn market_value(&self) -> Option<Decimal> {
        self.valuation().market_value
    }

    pub(crate) fn valuation(&self) -> model::HoldingValuation {
        let mut summary = crate::api::dto::AssetBalanceSummary::default();
        for row in self.priced_rows() {
            summary.add_priced_stock(row.current_price, row.shares, row.purchase);
        }
        let valuation = model::summary_valuation(&summary);
        model::HoldingValuation {
            market_value: valuation.market_value,
            profit_loss: valuation.profit_loss,
        }
    }

    pub(crate) fn average_price(&self) -> Decimal {
        if self.total_shares > Decimal::ZERO {
            self.total_purchase / self.total_shares
        } else {
            Decimal::ZERO
        }
    }
}

/// 保有行を銘柄コードごとにまとめる。順番は最初の行の並びを保つ
pub(crate) fn group_holdings_by_code<'a>(
    views: impl IntoIterator<Item = &'a HoldingView>,
) -> Vec<HoldingGroup> {
    let mut groups: Vec<HoldingGroup> = Vec::new();
    for view in views {
        if let Some(group) = groups.iter_mut().find(|group| group.code == view.code) {
            group.total_shares += view.shares;
            group.total_purchase += view.purchase;
            group.rows.push(view.clone());
        } else {
            groups.push(HoldingGroup {
                code: view.code.clone(),
                name: view.name.clone(),
                current_price: view.current_price,
                price_as_of: view.price_as_of.clone(),
                rows: vec![view.clone()],
                total_shares: view.shares,
                total_purchase: view.purchase,
            });
        }
    }
    groups
}

#[cfg(test)]
mod tests;
