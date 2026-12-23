/// 縦軸の目盛り(0 を含むきりのよい 3〜4 本)。上限が最大値を覆う最小の段になる
pub fn axis_ticks(max: f64) -> Vec<f64> {
    if !max.is_finite() || max <= 0.0 {
        return vec![0.0, 5_000.0, 10_000.0];
    }
    let min_step = if max >= 10_000.0 { 10_000.0 } else { 0.0 };
    let mut best: Option<(f64, Vec<f64>)> = None;
    for intervals in [2u32, 3u32] {
        let step = nice_step(max / f64::from(intervals), min_step);
        let top = step * f64::from(intervals);
        let ticks: Vec<f64> = (0..=intervals)
            .map(|index| step * f64::from(index))
            .collect();
        best = Some(match best {
            Some((best_top, best_ticks)) if best_top < top => (best_top, best_ticks),
            _ => (top, ticks),
        });
    }
    best.map_or_else(|| vec![0.0], |(_, ticks)| ticks)
}

fn nice_step(raw: f64, min_step: f64) -> f64 {
    let magnitude = 10f64.powf(raw.log10().floor()).max(1.0);
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|factor| factor * magnitude)
        .find(|step| *step >= raw && *step >= min_step)
        .unwrap_or(10.0 * magnitude)
}

/// 目盛りの上限の材料になる最大値。有限でない値は見ない
pub fn max_value(current: &[f64], previous: &[f64]) -> f64 {
    current
        .iter()
        .chain(previous)
        .filter(|value| value.is_finite())
        .fold(0.0f64, |a, b| a.max(*b))
}

pub fn area_points(cumulative: &[f64], top: f64) -> String {
    if cumulative.is_empty() {
        return String::new();
    }
    let points = line_points(cumulative, top);
    let end_x = x_percent(u32::try_from(cumulative.len()).unwrap_or(u32::MAX));
    format!("{points} {end_x:.2},100.00 0.00,100.00")
}

/// タップ位置から最も近い月を返す。x は描画域の左端からの距離、width は描画域の幅。
/// 12等分の境界で分け、描画域の外は端に寄せる。選べる月は 1..=current_month のため、
/// 未来月の領域を押したときは今月に寄せる
pub fn month_for_position(x: f64, width: f64, current_month: u32) -> u32 {
    let max = current_month.clamp(1, 12);
    if !x.is_finite() || !width.is_finite() || width <= 0.0 {
        return 1;
    }
    let scaled = (x / width * 12.0).floor();
    if scaled < 0.0 {
        return 1;
    }
    (1..=max)
        .find(|month| scaled < f64::from(*month))
        .unwrap_or(max)
}

/// 吹き出しを出す横方向。1〜6月は点の右、7〜12月は点の左に出す。
/// ただし狭い画面の6月は右に出すとカードをはみ出すため(360pxでCIが検出)、左に出す。
/// 左側は縦軸の分だけ余白があるためカードに収まる
pub const fn tip_side(month: u32, narrow: bool) -> &'static str {
    if month >= 7 || (narrow && month == 6) {
        "left"
    } else {
        "right"
    }
}

/// 吹き出しの高さの概算(px)。縦の中心を描画域の中に寄せるときに使う。3行のため余裕を見て100px
const TIP_HEIGHT_PX: f64 = 100.0;
/// 描画域の高さ(px)。`h-55`(style/components/home.css)。狭い画面は `max-sm:h-28` で112px
const PLOT_HEIGHT_PX: f64 = 220.0;
const PLOT_HEIGHT_NARROW_PX: f64 = 112.0;

pub const fn plot_height_px(narrow: bool) -> f64 {
    if narrow {
        PLOT_HEIGHT_NARROW_PX
    } else {
        PLOT_HEIGHT_PX
    }
}

/// 吹き出しの縦の中心(描画域の上端からの%)。点の高さを中心にし、
/// 描画域の中に収まるよう上下だけ寄せる
pub fn tip_center_percent(anchor_top_percent: f64, plot_height_px: f64) -> f64 {
    if !anchor_top_percent.is_finite() || !plot_height_px.is_finite() || plot_height_px <= 0.0 {
        return 50.0;
    }
    let half = TIP_HEIGHT_PX / 2.0;
    let min = half / plot_height_px * 100.0;
    if min >= 100.0 - min {
        return 50.0;
    }
    anchor_top_percent.clamp(min, 100.0 - min)
}

// 月の x 座標。押せる帯・目盛りの文字は12等分の帯の中心にいるため、
// 線と丸も同じ帯中心から出す(全幅に広げると端で半月ずれる)
pub fn x_percent(month: u32) -> f64 {
    (f64::from(month.saturating_sub(1)) + 0.5) / 12.0 * 100.0
}

pub fn tick_top_percent(tick: f64, top: f64) -> f64 {
    if top > 0.0 {
        (1.0 - tick / top) * 100.0
    } else {
        100.0
    }
}

pub fn y_percent(value: f64, top: f64) -> f64 {
    if top <= 0.0 || !value.is_finite() {
        return 100.0;
    }
    ((1.0 - value / top) * 100.0).clamp(0.0, 100.0)
}

pub fn line_points(cumulative: &[f64], top: f64) -> String {
    cumulative
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let month = u32::try_from(index + 1).unwrap_or(u32::MAX);
            format!("{:.2},{:.2}", x_percent(month), y_percent(*value, top))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests;
