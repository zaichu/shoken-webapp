use super::CompositionRow;
use crate::ui::composition::ChartColor;

pub const CENTER: f64 = 110.0;
const STROKE: f64 = 30.0;
/// 切れの間に線を引く最小の割合。細い切れに引くと切れが線で隠れる
const GAP_MIN_PERCENT: f64 = 3.0;

/// 外形は正方形
pub const SIZE: f64 = CENTER * 2.0;
pub const RADIUS: f64 = 70.0;

/// ドーナツの1切れ。割合の無い区分は切れにしない
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DonutSlice {
    pub start: f64,
    pub percentage: f64,
    pub color: ChartColor,
}

impl DonutSlice {
    pub fn arc_path(self) -> String {
        let (x1, y1) = point_at(self.start, RADIUS);
        let (x2, y2) = point_at(self.start + self.percentage, RADIUS);
        let large = u8::from(self.percentage > 50.0);
        format!("M{x1} {y1} A{RADIUS} {RADIUS} 0 {large} 1 {x2} {y2}")
    }
}

/// 切れの境目に引く線の両端
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DonutGap {
    pub inner: (f64, f64),
    pub outer: (f64, f64),
}

pub fn donut_slices(rows: &[CompositionRow]) -> Vec<DonutSlice> {
    rows.iter()
        .filter(|row| row.percentage > 0.0)
        .scan(0.0, |cursor, row| {
            let start = *cursor;
            *cursor += row.percentage;
            Some(DonutSlice {
                start,
                percentage: row.percentage,
                color: row.color,
            })
        })
        .collect()
}

pub fn donut_gaps(slices: &[DonutSlice]) -> Vec<DonutGap> {
    if slices.len() < 2 {
        return Vec::new();
    }
    let previous = slices.iter().cycle().skip(slices.len() - 1);
    slices
        .iter()
        .zip(previous)
        .filter(|(slice, previous)| {
            slice.percentage >= GAP_MIN_PERCENT && previous.percentage >= GAP_MIN_PERCENT
        })
        .map(|(slice, _)| DonutGap {
            inner: self::point_at(slice.start, RADIUS - STROKE / 2.0),
            outer: self::point_at(slice.start, RADIUS + STROKE / 2.0),
        })
        .collect()
}

/// 真上を 0% とした時計回りの位置
fn point_at(percent: f64, radius: f64) -> (f64, f64) {
    let (sine, cosine) = (percent / 100.0 * 360.0 - 90.0).to_radians().sin_cos();
    (CENTER + radius * cosine, CENTER + radius * sine)
}
