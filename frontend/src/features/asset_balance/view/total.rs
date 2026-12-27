use super::summary::DividendForecast;
use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::model::ValuationTotals;
use crate::ui::labels;
use crate::ui::summary::MetricRow;
use crate::ui::total_row::ListTotal;
use leptos::prelude::*;

/// 一覧の先頭の行に出す合計。絞り込んだ行だけを足した値
#[derive(Clone, Debug, PartialEq)]
pub(super) struct AssetTotal {
    pub valuation: ValuationTotals,
    pub forecast: DividendForecast,
    /// 株価・基準価額が更新待ちの行が混ざっている
    pub has_pending: bool,
}

/// 条件に合う行の合計。1件も無いときは行ごと出さない
pub(super) fn filtered_total(
    count: impl Fn() -> usize + Send + Sync + 'static,
    valuation: Memo<ValuationTotals>,
    forecast: Memo<DividendForecast>,
    has_pending: Memo<bool>,
) -> Memo<Option<AssetTotal>> {
    Memo::new(move |_| {
        let count = count();
        (count > 0).then(|| AssetTotal {
            valuation: valuation.get(),
            forecast: forecast.get(),
            has_pending: has_pending.get(),
        })
    })
}

impl AssetTotal {
    const fn note(&self) -> &'static str {
        if self.has_pending {
            labels::PARTIAL_PENDING_UPDATE
        } else {
            ""
        }
    }

    fn market_text(&self) -> String {
        balance_format::format_valuation_amount(self.valuation.market)
    }

    pub(super) fn view(&self) -> impl IntoView + use<> {
        let profit = self.valuation.profit;
        let rate = self.valuation.profit_rate();
        let items = vec![
            MetricRow {
                tone: balance_format::valuation_tone(profit),
                note: rate.map_or_default(|rate| {
                    balance_format::format_signed_valuation_rate(Some(rate), 1)
                }),
                note_tone: balance_format::rate_tone(rate),
                ..MetricRow::new(
                    labels::VALUATION_PROFIT_LOSS,
                    balance_format::format_signed_valuation_amount(profit),
                )
            },
            MetricRow::new(
                labels::ANNUAL_EXPECTED_DIVIDEND,
                self.forecast.annual.clone(),
            ),
            MetricRow::new(labels::ACQUISITION_YIELD, self.forecast.yield_text.clone()),
        ];
        view! {
            <ListTotal name=labels::MARKET_VALUE value=self.market_text() note=self.note() items=items />
        }
    }
}
