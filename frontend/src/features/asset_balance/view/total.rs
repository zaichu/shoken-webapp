use super::detail_row;
use super::summary::DividendForecast;
use crate::features::asset_balance::format as balance_format;
use crate::features::asset_balance::model::ValuationTotals;
use crate::ui::amount::{Amount, PnlPair};
use crate::ui::labels;
use crate::ui::summary::{MetricRow, SummaryTone};
use crate::ui::total_row::{ListTotal, TableTotalRow};
use leptos::prelude::*;

/// 一覧の先頭の行に出す合計。絞り込んだ行だけを足した値
#[derive(Clone, Debug, PartialEq)]
pub(super) struct AssetTotal {
    pub count: usize,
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
            count,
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

    fn profit(&self) -> (String, SummaryTone) {
        (
            balance_format::format_signed_valuation_amount(self.valuation.profit),
            balance_format::valuation_tone(self.valuation.profit),
        )
    }

    fn market_cell(&self) -> impl IntoView + use<> {
        view! { <td class="col-num"><Amount text=self.market_text() /></td> }
    }

    fn profit_pair(&self) -> impl IntoView + use<> {
        let (amount, tone) = self.profit();
        let rate = self.valuation.profit_rate();
        let rate_text =
            rate.map_or_default(|rate| balance_format::format_signed_valuation_rate(Some(rate), 1));
        view! {
            <PnlPair
                amount=amount
                amount_tone=tone
                rate=rate_text.clone()
                rate_sizer=rate_text
                rate_tone=balance_format::rate_tone(rate)
                bold=true
                small_rate=true
            />
        }
    }

    fn row(&self, label_span: usize, cells: AnyView) -> impl IntoView + use<> {
        view! {
            <TableTotalRow count=self.count spans=vec![("", label_span)] note=self.note()>
                {cells}
            </TableTotalRow>
        }
    }

    pub(super) fn stock_row(&self) -> impl IntoView + use<> {
        self.row(
            4,
            view! {
                <td class="asset-tier-wider"></td>
                <td></td>
                <td></td>
                {self.market_cell()}
                <td class="col-num">{self.profit_pair()}</td>
                <td class="asset-tier-wider"></td>
                <td class="col-num"><Amount text=self.forecast.annual.clone() /></td>
                <td class="col-num">
                    <Amount text=self.forecast.yield_text.clone() />
                    {detail_row::detail_mark_space()}
                </td>
            }
            .into_any(),
        )
    }

    pub(super) fn fund_row(&self) -> impl IntoView + use<> {
        self.row(
            4,
            view! {
                <td></td>
                <td></td>
                {self.market_cell()}
                <td class="col-num">{self.profit_pair()}</td>
                <td class="col-num">
                    <Amount text=self.forecast.annual.clone() />
                    {detail_row::detail_mark_space()}
                </td>
            }
            .into_any(),
        )
    }

    pub(super) fn merged_row(&self) -> impl IntoView + use<> {
        self.row(
            5,
            view! {
                <td></td>
                <td></td>
                {self.market_cell()}
                <td class="col-num">{self.profit_pair()} {detail_row::detail_mark_space()}</td>
            }
            .into_any(),
        )
    }

    pub(super) fn list(&self) -> impl IntoView + use<> {
        let (profit, tone) = self.profit();
        let items = vec![
            MetricRow {
                tone,
                ..MetricRow::new(labels::VALUATION_PROFIT_LOSS, profit)
            },
            MetricRow::new(
                labels::ANNUAL_EXPECTED_DIVIDEND,
                self.forecast.annual.clone(),
            ),
            MetricRow::new(labels::ACQUISITION_YIELD, self.forecast.yield_text.clone()),
        ];
        view! {
            <ListTotal count=self.count name=labels::MARKET_VALUE value=self.market_text() note=self.note() items=items />
        }
    }
}
