use super::amount::{AmountKind, FittedAmount};
use super::{cumulative_chart, labels};
use leptos::prelude::*;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

struct Scale {
    top: f64,
    bottom: f64,
    ticks: Vec<f64>,
}

impl Scale {
    fn new(values: [f64; 5]) -> Self {
        let max = values.into_iter().fold(0.0, f64::max);
        let min = values.into_iter().fold(0.0, f64::min);
        let steps = cumulative_chart::axis_ticks(max - min);
        let limit = steps[steps.len() - 1];
        // 損益が混在するときは最大損失で止め、下端を目盛りまで広げない。
        let bottom = if max == 0.0 && min < 0.0 { -limit } else { min };
        let top = if min < 0.0 {
            steps.iter().copied().find(|&v| v >= max).unwrap_or(limit)
        } else {
            limit
        };
        let ticks = steps
            .iter()
            .skip(1)
            .rev()
            .map(|v| -v)
            .chain(steps.iter().copied())
            .filter(|&v| v >= bottom && v <= top)
            .collect();
        Self { top, bottom, ticks }
    }

    fn percent(&self, amount: f64) -> f64 {
        amount / (self.top - self.bottom) * 100.0
    }
}

#[component]
pub(crate) fn YearChart(
    year: i32,
    first: i32,
    values: [Option<Decimal>; 5],
    dividend: bool,
    format: fn(Decimal) -> String,
    on_select: Callback<i32>,
) -> impl IntoView {
    let amounts = values.map(|v| v.unwrap_or_default().to_f64().unwrap_or_default());
    let scale = Scale::new(amounts);
    let zero = scale.percent(scale.top);
    let heights = amounts.map(|value| scale.percent(value));
    let ticks = scale.ticks.iter().map(|&value| {
        let position = zero - scale.percent(value);
        view! {
            <div class="year-tick" class:year-zero=(value == 0.0) style:--position=format!("{position}%")>
                <span>{labels::axis_yen_short(value)}</span>
            </div>
        }
    }).collect_view();
    let columns = (year-4..=year).zip(values).zip(heights).map(|((y, value), height)| {
        let label = value.map_or_else(
            || view! { <span class="review-note">{labels::MISSING}</span> }.into_any(),
            |v| {
                let raw = format(v);
                let text = if !dividend && v > Decimal::ZERO {format!("+{raw}")} else {raw};
                let kind = if dividend { AmountKind::Plain } else { AmountKind::Delta };
                view! { <FittedAmount text kind /> }.into_any()
            }
        );
        view! {
            <div class="year-column" class:cursor-pointer=(y >= first)
                on:click=move |_| { if y >= first { on_select.run(y); } }>
                <div class="year-plot" style:--start=format!("{}%",zero - height.max(0.0))>
                    <div class="year-value">{label}</div>
                    <div class="year-bar" class:year-loss=(height < 0.0) style:--height=format!("{}%",height.abs())></div>
                </div>
                <span>{labels::receipt_year_label(&y.to_string())}</span>
            </div>
        }
    }).collect_view();
    view! {
        <div class="year-chart" class:year-dividend=dividend aria-hidden="true">
            <div class="year-graph">
                <div class="year-axis">{ticks}</div>
                {columns}
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests;
