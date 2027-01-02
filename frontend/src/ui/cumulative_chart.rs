mod geometry;

pub(super) use geometry::axis_ticks;

use crate::ui::amount::Amount;
use crate::ui::format;
use crate::ui::labels;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

/// 月別入金の累計(running total)。有限でない月は 0 として足す
pub fn cumulative_sums(monthly: &[f64; 12]) -> [f64; 12] {
    let mut total = 0.0;
    monthly.map(|value| {
        if value.is_finite() {
            total += value;
        }
        total
    })
}

#[derive(Clone, Debug, PartialEq)]
struct Yen {
    value: f64,
    text: String,
    tip_text: String,
}

impl Yen {
    fn new(value: f64) -> Self {
        let text = format::format_currency(value);
        Self {
            value,
            tip_text: text.clone(),
            text,
        }
    }

    fn cumulative(value: f64) -> Self {
        let tip_text = format::format_whole_yen(value);
        let text = format::f64_to_decimal(value).map_or_else(
            || tip_text.clone(),
            |amount| format::format_rounded_total(Some(amount)),
        );
        Self {
            value,
            text,
            tip_text,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct ChartMonth {
    month: u32,
    monthly: Option<Yen>,
    cumulative: Option<Yen>,
    previous_monthly: Option<Yen>,
    previous_cumulative: Option<Yen>,
}

/// 狭い画面の吹き出しで、項目名の右に並べて収まる金額の文字数
const TIP_AMOUNT_CHARS: usize = 8;

impl ChartMonth {
    fn has_long_amount(&self) -> bool {
        [&self.cumulative, &self.previous_cumulative]
            .into_iter()
            .flatten()
            .any(|yen| yen.tip_text.chars().count() > TIP_AMOUNT_CHARS)
    }

    fn slider_text(&self) -> Option<String> {
        Some(labels::cumulative_slider_valuetext(
            self.month,
            &self.monthly.as_ref()?.text,
            &self.cumulative.as_ref()?.text,
            self.previous_monthly
                .as_ref()
                .zip(self.previous_cumulative.as_ref())
                .map(|(monthly, cumulative)| (monthly.text.as_str(), cumulative.text.as_str())),
        ))
    }
}

fn chart_months(
    current: &[f64; 12],
    previous: Option<&[f64; 12]>,
    current_month: u32,
) -> Vec<ChartMonth> {
    let cumulative = cumulative_sums(current);
    let previous_cumulative = previous.map(cumulative_sums);
    (1..=12)
        .map(|month| {
            let index = month as usize - 1;
            let received = month <= current_month;
            ChartMonth {
                month,
                monthly: received.then(|| Yen::new(current[index])),
                cumulative: received.then(|| Yen::cumulative(cumulative[index])),
                previous_monthly: previous.map(|values| Yen::new(values[index])),
                previous_cumulative: previous_cumulative
                    .as_ref()
                    .map(|values| Yen::cumulative(values[index])),
            }
        })
        .collect()
}

fn values_of(months: &[ChartMonth], pick: fn(&ChartMonth) -> Option<&Yen>) -> Vec<f64> {
    months
        .iter()
        .filter_map(pick)
        .map(|yen| yen.value)
        .collect()
}

/// クリック後の選択。ホバー可能なPCではホバーが既に同じ月を選んでいるため、
/// 同じ月のクリックでも表示を維持する。タッチでは同月タップで開閉する
pub fn next_selected(current: Option<u32>, month: u32, hover: bool) -> Option<u32> {
    if hover {
        return Some(month);
    }
    if current == Some(month) {
        None
    } else {
        Some(month)
    }
}

/// 横になぞり始めたとみなす指の移動量。押したときの小さな揺れと縦のスクロールは含めない
const SCRUB_START_PX: f64 = 8.0;

fn starts_scrub(dx: f64, dy: f64) -> bool {
    dx.abs() >= SCRUB_START_PX && dx.abs() > dy.abs()
}

/// スライダーのキー操作で月を1つ動かす。範囲外は端に寄せる
pub fn step_month(month: u32, delta: i32, current_month: u32) -> u32 {
    let max = current_month.clamp(1, 12);
    let next = i64::from(month) + i64::from(delta);
    if next <= 1 {
        return 1;
    }
    if next >= i64::from(max) {
        return max;
    }
    u32::try_from(next).unwrap_or(max)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyAction {
    Show(u32),
    Close,
}

/// スライダーのキー操作。受け持たないキーは None
fn key_action(key: &str, selected: Option<u32>, current_month: u32) -> Option<KeyAction> {
    let base = selected.unwrap_or(current_month);
    match key {
        "Escape" => Some(KeyAction::Close),
        // div のスライダーはボタンと違い Enter/Space の既定動作が無いため、
        // ここで吹き出しの開閉を受け持つ(主要な操作は Enter/Space で操作できること)
        "Enter" | " " if selected.is_some() => Some(KeyAction::Close),
        "Enter" | " " | "End" => Some(KeyAction::Show(current_month)),
        "ArrowLeft" | "ArrowDown" => Some(KeyAction::Show(step_month(base, -1, current_month))),
        "ArrowRight" | "ArrowUp" => Some(KeyAction::Show(step_month(base, 1, current_month))),
        "Home" => Some(KeyAction::Show(1)),
        _ => None,
    }
}

fn hover_capable() -> bool {
    web_sys::window()
        .and_then(|window| {
            window
                .match_media("(hover: hover) and (pointer: fine)")
                .ok()
                .flatten()
        })
        .is_some_and(|query| query.matches())
}

fn dismiss(selected: RwSignal<Option<u32>>) {
    if selected.get_untracked().is_some() {
        selected.set(None);
    }
}

/// 吹き出しが開いている間だけ、ページ全体に1つずつ検知を付ける。
/// グラフの内側は押した位置の月の切替えに任せ、閉じたら外す
fn dismiss_on_outside_press_or_scroll(
    selected: RwSignal<Option<u32>>,
    chart_ref: NodeRef<leptos::html::Div>,
) {
    let open = Memo::new(move |_| selected.get().is_some());
    Effect::new(move |_| {
        if !open.get() {
            return;
        }
        let Some(document) = web_sys::window().and_then(|window| window.document()) else {
            return;
        };
        let on_outside = Closure::wrap(Box::new(move |event: web_sys::PointerEvent| {
            let inside = chart_ref
                .get_untracked()
                .zip(
                    event
                        .target()
                        .and_then(|target| target.dyn_into::<web_sys::Node>().ok()),
                )
                .is_some_and(|(chart, target)| chart.contains(Some(&target)));
            if !inside {
                dismiss(selected);
            }
        }) as Box<dyn FnMut(_)>);
        let _ = document.add_event_listener_with_callback_and_bool(
            "pointerdown",
            on_outside.as_ref().unchecked_ref(),
            true,
        );
        // フォーカスで既に移動した分の scroll 通知が、キー操作より遅れて届くことがある。
        let main = document.get_element_by_id("main-content");
        let scroll_top = move || main.as_ref().map(web_sys::Element::scroll_top);
        let opened_at = scroll_top();
        let on_scroll = Closure::wrap(Box::new(move || {
            if scroll_top() != opened_at {
                dismiss(selected);
            }
        }) as Box<dyn FnMut()>);
        let _ = document.add_event_listener_with_callback_and_bool(
            "scroll",
            on_scroll.as_ref().unchecked_ref(),
            true,
        );
        let handles = send_wrapper::SendWrapper::new((document, on_outside, on_scroll));
        on_cleanup(move || {
            let (document, on_outside, on_scroll) = &*handles;
            let _ = document.remove_event_listener_with_callback_and_bool(
                "pointerdown",
                on_outside.as_ref().unchecked_ref(),
                true,
            );
            let _ = document.remove_event_listener_with_callback_and_bool(
                "scroll",
                on_scroll.as_ref().unchecked_ref(),
                true,
            );
        });
    });
}

#[component]
pub fn CumulativeChart(
    selected: RwSignal<Option<u32>>,
    /// 今年12か月分の入金(月別)。1月から順に12件
    current: [f64; 12],
    /// 前年12か月分の入金(月別)。取得失敗のとき None で線と差を出さない
    previous: Option<[f64; 12]>,
    current_year: u32,
    previous_year: u32,
    #[prop(into)] aria_label: String,
    /// 今月(1..=12)。今年の線と押せる点はここまで
    current_month: u32,
) -> impl IntoView {
    let current_month = current_month.clamp(1, 12);
    let months = chart_months(&current, previous.as_ref(), current_month);
    let current_values = values_of(&months, |month| month.cumulative.as_ref());
    let previous_values = values_of(&months, |month| month.previous_cumulative.as_ref());
    let ticks = axis_ticks(geometry::max_value(&current_values, &previous_values));
    let top = ticks.last().copied().unwrap_or(0.0);
    let chart_ref = NodeRef::<leptos::html::Div>::new();
    dismiss_on_outside_press_or_scroll(selected, chart_ref);
    let has_previous = previous.is_some();
    let this_month = months.get(current_month as usize - 1).cloned();
    let columns = months
        .iter()
        .cloned()
        .map(|month| {
            view! {
                <ChartColumn
                    is_current=month.month == current_month
                    month
                    top
                    selected
                />
            }
        })
        .collect_view();
    let tip_months = months.clone();
    view! {
        <div class="home-cum-layout" node_ref=chart_ref>
            <div class="home-cum-key" aria-hidden="true">
                <span class="home-cum-key-bars">{labels::DIVIDEND_MONTHLY}</span>
                <span class="home-cum-key-line">{labels::DIVIDEND_CUMULATIVE}</span>
            </div>
            <div class="home-cum-summary-main">
                {this_month.map(|month| view! { <ChartSummary month /> })}
            </div>
            <div class="home-chart">
                <ChartAxis ticks=ticks.clone() top />
                <div class="home-cum-main">
                    <ChartSlider
                        selected
                        months=months.clone()
                        current_month
                        aria_label=aria_label.clone()
                    >
                        <ChartGrid ticks top />
                        <div class="home-cum-cols" aria-hidden="true">{columns}</div>
                        <ChartLines current_values previous_values top />
                        <ChartTip months=tip_months selected top has_previous />
                    </ChartSlider>
                    <ChartMonthLabels current_month />
                </div>
            </div>
        </div>
        <div class="sr-only">
            <ChartTable caption=aria_label months has_previous current_year previous_year />
        </div>
    }
}

/// 今月までの今年と前年の累計
#[component]
fn ChartSummary(month: ChartMonth) -> impl IntoView {
    view! {
        <div class="home-cum-summary">
            <span class="home-cum-summary-current">
                <span class="inline-block">
                    <span class="home-cum-summary-current-dot" aria-hidden="true">{"●"}</span>{" "}{labels::CUMULATIVE_THIS_YEAR}
                </span>{" "}
                {month.cumulative.map(|yen| view! { <Amount text=yen.text /> })}
            </span>
            {month.previous_cumulative.map(|yen| view! {
                <span class="home-cum-summary-previous">
                    <span class="inline-block">
                        <span aria-hidden="true">{"○"}</span>{" "}{labels::cumulative_previous_label(month.month)}
                    </span>{" "}
                    <Amount text=yen.text />
                </span>
            })}
        </div>
    }
}

#[component]
fn ChartAxis(ticks: Vec<f64>, top: f64) -> impl IntoView {
    view! {
        <div class="home-cum-axis" aria-hidden="true">
            {ticks
                .into_iter()
                .rev()
                .map(|tick| {
                    let position = geometry::y_percent(tick, top);
                    view! {
                        <span class="home-cum-tick" style:top=format!("{position}%")>
                            {labels::axis_yen_short(tick)}
                        </span>
                    }
                })
                .collect_view()}
        </div>
    }
}

#[component]
fn ChartGrid(ticks: Vec<f64>, top: f64) -> impl IntoView {
    view! {
        <div class="home-chart-grid" aria-hidden="true">
            {ticks
                .into_iter()
                .rev()
                .map(|tick| {
                    let position = geometry::y_percent(tick, top);
                    view! {
                        <span class="home-chart-grid-line" style:top=format!("{position}%") />
                    }
                })
                .collect_view()}
        </div>
    }
}

/// 押す・なぞる・キーで月を選ぶ描画域
#[component]
fn ChartSlider(
    selected: RwSignal<Option<u32>>,
    months: Vec<ChartMonth>,
    current_month: u32,
    aria_label: String,
    children: Children,
) -> impl IntoView {
    let plot_ref = NodeRef::<leptos::html::Div>::new();
    let press_start = StoredValue::new(None::<(i32, i32)>);
    let scrubbing = StoredValue::new(false);
    let shown_month = move || selected.get().unwrap_or(current_month);
    let month_at = move |event: &web_sys::MouseEvent| {
        plot_ref.get_untracked().map(|plot| {
            let rect = plot.get_bounding_client_rect();
            geometry::month_for_position(
                f64::from(event.client_x()) - rect.left(),
                rect.width(),
                current_month,
            )
        })
    };
    view! {
        <div
            class="home-chart-plot"
            node_ref=plot_ref
            tabindex="0"
            role="slider"
            aria-label=aria_label
            aria-valuemin="1"
            aria-valuemax=current_month.to_string()
            aria-valuenow=move || shown_month().to_string()
            aria-valuetext=move || {
                months
                    .get(shown_month() as usize - 1)
                    .and_then(ChartMonth::slider_text)
                    .unwrap_or_default()
            }
            aria-orientation="horizontal"
            on:pointerdown=move |event| {
                press_start.set_value(Some((event.client_x(), event.client_y())));
                scrubbing.set_value(false);
            }
            on:click=move |event| {
                // なぞった直後に click が届いても、選んだ月を閉じない
                if scrubbing.get_value() {
                    return;
                }
                if let Some(month) = month_at(&event) {
                    let hover = hover_capable();
                    selected.update(|state| *state = next_selected(*state, month, hover));
                }
            }
            on:pointermove=move |event| {
                if !hover_capable() && !scrubbing.get_value() {
                    let moved = press_start.get_value().is_some_and(|(x, y)| {
                        starts_scrub(
                            f64::from(event.client_x() - x),
                            f64::from(event.client_y() - y),
                        )
                    });
                    if !moved {
                        return;
                    }
                    scrubbing.set_value(true);
                }
                if let Some(month) = month_at(&event)
                    && selected.get_untracked() != Some(month)
                {
                    selected.set(Some(month));
                }
            }
            on:pointerleave=move |_| {
                if hover_capable() {
                    dismiss(selected);
                }
            }
            on:keydown=move |event| {
                let Some(action) = key_action(
                    &event.key(),
                    selected.get_untracked(),
                    current_month,
                ) else {
                    return;
                };
                event.prevent_default();
                match action {
                    KeyAction::Show(month) => selected.set(Some(month)),
                    KeyAction::Close => dismiss(selected),
                }
            }
        >
            {children()}
        </div>
    }
}

#[component]
fn ChartLines(current_values: Vec<f64>, previous_values: Vec<f64>, top: f64) -> impl IntoView {
    view! {
        <svg
            class="home-cum-lines"
            viewBox="0 0 100 100"
            preserveAspectRatio="none"
            aria-hidden="true"
        >
            {(!previous_values.is_empty())
                .then(|| view! {
                    <polyline
                        class="home-cum-line-previous"
                        points=geometry::line_points(&previous_values, top)
                    />
                })}
            <polyline
                class="home-cum-line-current"
                points=geometry::line_points(&current_values, top)
            />
        </svg>
    }
}

#[component]
fn ChartColumn(
    month: ChartMonth,
    is_current: bool,
    top: f64,
    selected: RwSignal<Option<u32>>,
) -> impl IntoView {
    let bar = |amount: Option<Yen>, class| {
        amount
            .and_then(|yen| geometry::bar_height_percent(yen.value, top))
            .map(|height| {
                view! { <span class=class style:height=format!("{height}%") /> }
            })
    };
    let dot = |amount: Option<Yen>, class| {
        amount.map(|yen| {
            let position = geometry::y_percent(yen.value, top);
            view! { <span class=class style:top=format!("{position}%") /> }
        })
    };
    let number = month.month;
    let paired = month.previous_monthly.is_some();
    view! {
        <div
            class="home-cum-col"
            data-selected=move || (selected.get() == Some(number)).to_string()
            data-current=is_current.to_string()
            data-paired=paired.to_string()
        >
            {bar(month.previous_monthly, "home-cum-bar home-cum-bar-previous")}
            {bar(month.monthly, "home-cum-bar home-cum-bar-current")}
            {dot(month.previous_cumulative, "home-cum-dot home-cum-dot-previous")}
            {dot(month.cumulative, "home-cum-dot home-cum-dot-current")}
        </div>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct TipState {
    month: u32,
    visible: bool,
    moving: bool,
}

#[component]
fn ChartTip(
    months: Vec<ChartMonth>,
    selected: RwSignal<Option<u32>>,
    top: f64,
    has_previous: bool,
) -> impl IntoView {
    // 閉じる間は最後の位置と金額を保ち、開き直したときだけ移動を省く。
    let state = Memo::new(move |last: Option<&TipState>| {
        let selection = selected.get();
        TipState {
            month: selection.or_else(|| last.map(|tip| tip.month)).unwrap_or(1),
            visible: selection.is_some(),
            moving: last.is_some_and(|tip| tip.visible),
        }
    });
    let long = months.iter().any(ChartMonth::has_long_amount);
    let month = Memo::new(move |_| months[state.get().month as usize - 1].clone());
    let amount = move |pick: fn(&ChartMonth) -> Option<&Yen>| {
        Signal::derive(move || {
            month.with(|row| {
                pick(row).map_or_else(|| labels::MISSING.to_string(), |yen| yen.tip_text.clone())
            })
        })
    };
    let x = move || geometry::x_percent(state.get().month);
    let position = move || {
        let y = month.with(|row| {
            row.cumulative
                .as_ref()
                .map_or(0.0, |yen| geometry::y_percent(yen.value, top))
        });
        format!(
            "translate(calc({}cqw + var(--tip-offset)), clamp(0px, {y}cqh - 50%, 100cqh - 100%))",
            x()
        )
    };
    view! {
        <div class="home-cum-overlay" aria-hidden="true"
            data-visible=move || state.get().visible.to_string()
            data-moving=move || state.get().moving.to_string()
        >
            <div class="home-cum-guide" style:transform=move || format!("translateX({}cqw)", x()) />
            <div class="home-cum-tip" style:transform=position
                data-left=move || (state.get().month > 6).to_string()
                data-paired=has_previous.to_string()
                data-long=long.to_string()
            >
                <strong>{move || labels::receipt_month_label(state.get().month)}</strong>
                <span class="home-cum-tip-year">{labels::CUMULATIVE_THIS_YEAR}</span>
                {has_previous.then(|| view! {
                    <span class="home-cum-tip-year">{labels::CUMULATIVE_PREVIOUS_YEAR}</span>
                })}
                <span class="home-cum-tip-label">{labels::DIVIDEND_MONTHLY}</span>
                <span class="home-cum-tip-value">
                    <Amount text=amount(|row| row.monthly.as_ref()) />
                </span>
                {has_previous.then(|| view! {
                    <span class="home-cum-tip-value home-cum-tip-previous">
                        <Amount text=amount(|row| row.previous_monthly.as_ref()) />
                    </span>
                })}
                <span class="home-cum-tip-label">{labels::DIVIDEND_CUMULATIVE}</span>
                <span class="home-cum-tip-value">
                    <Amount text=amount(|row| row.cumulative.as_ref()) />
                </span>
                {has_previous.then(|| view! {
                    <span class="home-cum-tip-value home-cum-tip-previous">
                        <Amount text=amount(|row| row.previous_cumulative.as_ref()) />
                    </span>
                })}
            </div>
        </div>
    }
}

#[component]
fn ChartMonthLabels(current_month: u32) -> impl IntoView {
    view! {
        <div class="home-chart-month-labels" aria-hidden="true">
            {(1..=12u32)
                .map(|month| {
                    let is_current = month == current_month;
                    view! {
                        <span class="home-chart-month-label" data-current=is_current.to_string()>
                            {month.to_string()}<span
                                class="home-chart-month-unit"
                                aria-hidden="true"
                            >
                                {labels::MONTH}
                            </span>
                        </span>
                    }
                })
                .collect_view()}
        </div>
    }
}

/// 読み上げ用の表。未来の月の欄は「—」で出す
#[component]
fn ChartTable(
    caption: String,
    months: Vec<ChartMonth>,
    has_previous: bool,
    current_year: u32,
    previous_year: u32,
) -> impl IntoView {
    let text_or_missing =
        |yen: Option<Yen>| yen.map_or_else(|| labels::MISSING.to_string(), |yen| yen.text);
    view! {
        <table class="home-cum-table">
            <caption>{caption}</caption>
            <thead>
                <tr>
                    <th scope="col">{labels::MONTH}</th>
                    <th scope="col">{labels::monthly_year_label(current_year)}</th>
                    {has_previous.then(|| view! {
                        <th scope="col">{labels::monthly_year_label(previous_year)}</th>
                    })}
                    <th scope="col">{labels::cumulative_year_label(current_year)}</th>
                    {has_previous.then(|| view! {
                        <th scope="col">{labels::cumulative_year_label(previous_year)}</th>
                    })}
                </tr>
            </thead>
            <tbody>
                {months
                    .into_iter()
                    .map(|month| {
                        view! {
                            <tr>
                                <th scope="row">{labels::receipt_month_label(month.month)}</th>
                                <td>{text_or_missing(month.monthly)}</td>
                                {has_previous.then(|| view! { <td>{text_or_missing(month.previous_monthly)}</td> })}
                                <td>{text_or_missing(month.cumulative)}</td>
                                {month
                                    .previous_cumulative
                                    .map(|yen| view! { <td>{yen.text}</td> })}
                            </tr>
                        }
                    })
                    .collect_view()}
            </tbody>
        </table>
    }
}

#[cfg(test)]
mod tests;
