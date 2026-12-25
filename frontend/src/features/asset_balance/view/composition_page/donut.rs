use crate::features::asset_balance::portfolio;
use crate::features::asset_balance::portfolio::CompositionRow;
use crate::features::asset_balance::portfolio::donut;
use crate::features::asset_balance::portfolio::donut::DonutSlice;
use crate::ui::amount::Amount;
use crate::ui::labels;
use leptos::prelude::*;

/// ドーナツと横の凡例。切れは全部の区分を1切れずつ出し、
/// 凡例は比率の大きい順に上位5件、6件目以降は「ほか N 件」にまとめる
#[component]
pub(super) fn CompositionDonut(rows: Vec<CompositionRow>, center: String) -> impl IntoView {
    view! {
        <div class="comp-donut-row">
            <div class="comp-donut-wrap">
                <DonutChart slices=donut::donut_slices(&rows) />
                <div class="comp-donut-center" aria-hidden="true">
                    {center}
                </div>
            </div>
            <DonutLegend rows />
        </div>
    }
}

/// 切れの間は地の色の線で空ける
#[component]
fn DonutChart(slices: Vec<DonutSlice>) -> impl IntoView {
    let gaps = donut::donut_gaps(&slices);
    let center = donut::CENTER.to_string();
    let radius = donut::RADIUS.to_string();
    view! {
        <svg
            class="comp-donut"
            viewBox=format!("0 0 {size} {size}", size = donut::SIZE)
            role="img"
            aria-label=labels::COMPOSITION
            data-testid="asset-composition-donut"
        >
            <circle
                cx=center.clone()
                cy=center.clone()
                r=radius.clone()
                class="comp-donut-track"
            />
            {slices
                .into_iter()
                .map(|slice| {
                    view! {
                        <g data-testid="comp-slice">
                            <circle
                                cx=center.clone()
                                cy=center.clone()
                                r=radius.clone()
                                pathLength="100"
                                stroke-dasharray=format!(
                                    "{} {}",
                                    slice.percentage,
                                    100.0 - slice.percentage,
                                )
                                stroke-dashoffset=(-slice.start).to_string()
                                transform=format!("rotate(-90 {center} {center})")
                                class=portfolio::composition_slice_class(slice.color)
                            />
                        </g>
                    }
                })
                .collect_view()}
            {gaps
                .into_iter()
                .map(|gap| {
                    view! {
                        <line
                            x1=gap.inner.0.to_string()
                            y1=gap.inner.1.to_string()
                            x2=gap.outer.0.to_string()
                            y2=gap.outer.1.to_string()
                            class="comp-slice-gap"
                        />
                    }
                })
                .collect_view()}
        </svg>
    }
}

#[component]
fn DonutLegend(rows: Vec<CompositionRow>) -> impl IntoView {
    let (visible, others) = portfolio::composition_legend_split(rows.len());
    view! {
        <ul class="comp-legend" data-testid="asset-composition-legend">
            {rows
                .into_iter()
                .take(visible)
                .map(|row| {
                    let fill = portfolio::composition_fill_class(row.color);
                    let rate = super::rate_text(&row);
                    view! {
                        <li class="comp-legend-item" data-testid="comp-legend-item">
                            <span class=format!("comp-legend-dot {fill}") aria-hidden="true" />
                            <span class="comp-legend-name lg:whitespace-normal">{row.name}</span>
                            <span class="comp-legend-rate">
                                <Amount text=rate />
                            </span>
                        </li>
                    }
                })
                .collect_view()}
            {(others > 0)
                .then(|| view! {
                    <li class="comp-legend-others" data-testid="comp-legend-others">
                        {labels::composition_others(others)}
                    </li>
                })}
        </ul>
    }
}
