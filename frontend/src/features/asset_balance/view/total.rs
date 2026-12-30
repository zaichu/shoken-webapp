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

/// 配当と利回りの組。どちらも同じ「無配」や「—」になるときは1つだけ出す
fn dividend_item(forecast: &DividendForecast) -> MetricRow {
    let note = if forecast.annual == forecast.yield_text {
        String::new()
    } else {
        forecast.yield_text.clone()
    };
    MetricRow {
        note,
        yen: forecast.yen,
        ..MetricRow::new(labels::ANNUAL_DIVIDEND_AND_YIELD, forecast.annual.clone())
    }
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

    pub(super) fn view(&self, desktop: bool) -> impl IntoView + use<> {
        let profit = self.valuation.profit;
        let rate = self.valuation.profit_rate();
        let mut items = vec![
            MetricRow {
                label_note: self.note(),
                yen: self.valuation.market.map(shared::price::yen),
                ..MetricRow::new(labels::MARKET_VALUE, self.market_text())
            },
            MetricRow {
                tone: balance_format::valuation_tone(profit),
                yen: profit.map(shared::price::yen),
                note: rate.map_or_default(|rate| {
                    balance_format::format_signed_valuation_rate(Some(rate), 1)
                }),
                note_tone: balance_format::rate_tone(rate),
                ..MetricRow::new(
                    labels::VALUATION_PROFIT_LOSS,
                    balance_format::format_signed_valuation_amount(profit),
                )
            },
            self::dividend_item(&self.forecast),
        ];
        if !desktop {
            items.rotate_left(1);
        }
        view! { <ListTotal items /> }
    }
}

#[cfg(test)]
mod tests {
    use super::DividendForecast;
    use crate::ui::labels;

    fn value_and_note(annual: &str, yield_text: &str) -> (String, String) {
        let item = super::dividend_item(&DividendForecast {
            annual: annual.to_owned(),
            yen: None,
            yield_text: yield_text.to_owned(),
        });
        (item.value, item.note)
    }

    #[test]
    fn dividend_and_yield_are_shown_together_without_repeating_the_same_word() {
        assert_eq!(
            value_and_note("¥114,000", "0.23%"),
            ("¥114,000".to_owned(), "0.23%".to_owned())
        );
        assert_eq!(
            value_and_note(labels::NO_DIVIDEND, labels::NO_DIVIDEND),
            (labels::NO_DIVIDEND.to_owned(), String::new())
        );
    }
}
