use super::amount::{AmountKind, FittedAmount};
use super::labels;
use leptos::prelude::*;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

fn scale(values: [Option<Decimal>; 5]) -> (f64, [f64; 5]) {
    let values = values.map(|v| v.unwrap_or_default().to_f64().unwrap_or_default());
    let max = values.into_iter().fold(0.0, f64::max);
    let min = values.into_iter().fold(0.0, f64::min);
    if max <= min {
        return (100.0, [0.0; 5]);
    }
    let percent = |v: f64| v / (max - min) * 100.0;
    (percent(max), values.map(percent))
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
    let (zero, heights) = scale(values);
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
        <div class="year-chart" class:year-dividend=dividend aria-hidden="true" style:--zero=format!("{zero}%")>
            {columns}
        </div>
    }
}

#[cfg(test)]
mod tests;
