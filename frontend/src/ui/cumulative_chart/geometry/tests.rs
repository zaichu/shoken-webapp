use super::*;

#[test]
fn ticks_cover_max_with_fewest_nice_lines() {
    // 1か月だけ大きい年: 上限が最大値を覆う最小の段(0・100万・200万)
    let ticks = axis_ticks(1_612_332.0);
    assert_eq!(ticks, vec![0.0, 1_000_000.0, 2_000_000.0]);
    // 例示の段(0・50万・100万・150万)
    assert_eq!(
        axis_ticks(1_500_000.0),
        vec![0.0, 500_000.0, 1_000_000.0, 1_500_000.0]
    );
}

#[test]
fn ticks_stay_nice_and_separate_for_edge_cases() {
    for max in [
        0.0,
        8_000.0,
        12_000.0,
        25_000.0,
        250_000_000.0,
        3_200_000_000.0,
    ] {
        let ticks = axis_ticks(max);
        assert!(
            (3..=4).contains(&ticks.len()),
            "3〜4本になること: {max} -> {ticks:?}"
        );
        assert_eq!(ticks[0], 0.0);
        assert!(
            ticks.windows(2).all(|pair| pair[1] > pair[0]),
            "重ならないこと: {ticks:?}"
        );
        assert!(
            ticks.iter().all(|tick| tick.fract() == 0.0),
            "きりのよい値であること: {ticks:?}"
        );
    }
    // 全部 0 の年は最小の段で出す
    assert_eq!(axis_ticks(0.0), vec![0.0, 5_000.0, 10_000.0]);
    // 前年なし・小さい最大値は万に届かず千円単位でそろう
    assert_eq!(axis_ticks(8_000.0), vec![0.0, 5_000.0, 10_000.0]);
    // 桁の多い金額は億でそろう
    assert_eq!(
        axis_ticks(250_000_000.0),
        vec![0.0, 100_000_000.0, 200_000_000.0, 300_000_000.0]
    );
}

#[test]
fn small_max_stays_in_ten_thousands() {
    // 1万円以上では目盛りが1万円以上になり、万の書き方にそろう
    assert_eq!(axis_ticks(12_000.0), vec![0.0, 10_000.0, 20_000.0]);
    assert_eq!(axis_ticks(20_000.0), vec![0.0, 10_000.0, 20_000.0]);
}

#[test]
fn month_for_position_picks_nearest_month() {
    // 幅1200pxでは1か月100px。帯の中心に近い方を選ぶ
    assert_eq!(month_for_position(0.0, 1200.0, 12), 1);
    assert_eq!(month_for_position(50.0, 1200.0, 12), 1);
    assert_eq!(month_for_position(99.0, 1200.0, 12), 1);
    assert_eq!(month_for_position(100.0, 1200.0, 12), 2);
    assert_eq!(month_for_position(1150.0, 1200.0, 12), 12);
    assert_eq!(month_for_position(1199.0, 1200.0, 12), 12);
    // 描画域の外は端に寄せる
    assert_eq!(month_for_position(-10.0, 1200.0, 12), 1);
    assert_eq!(month_for_position(1300.0, 1200.0, 12), 12);
    // 未来月の領域は今月に寄せる(6月時点の右半分は6月)
    assert_eq!(month_for_position(700.0, 1200.0, 6), 6);
    assert_eq!(month_for_position(1199.0, 1200.0, 6), 6);
    assert_eq!(month_for_position(-5.0, 1200.0, 6), 1);
    // 幅が無い・読めないときは1月にする
    assert_eq!(month_for_position(50.0, 0.0, 12), 1);
    assert_eq!(month_for_position(f64::NAN, 1200.0, 12), 1);
    assert_eq!(month_for_position(50.0, f64::NAN, 12), 1);
}

#[test]
fn tip_center_stays_on_dot_and_inside_plot() {
    // デスクトップ(220px): 点の高さをそのまま中心にする
    assert_eq!(tip_center_percent(50.0, 220.0), 50.0);
    // 端に寄りすぎるときは吹き出し(高さ約100px)が描画域に収まる範囲に寄せる
    let min = 50.0 / 220.0 * 100.0;
    assert_eq!(tip_center_percent(0.0, 220.0), min);
    assert_eq!(tip_center_percent(100.0, 220.0), 100.0 - min);
    // スマホ(112px): 描画域が狭いため寄せの幅が狭い
    let narrow_min = 50.0 / 112.0 * 100.0;
    assert_eq!(tip_center_percent(0.0, 112.0), narrow_min);
    assert_eq!(tip_center_percent(100.0, 112.0), 100.0 - narrow_min);
    assert_eq!(tip_center_percent(50.0, 112.0), 50.0);
    // 読めない値は中央に倒す
    assert_eq!(tip_center_percent(f64::NAN, 220.0), 50.0);
    assert_eq!(tip_center_percent(50.0, 0.0), 50.0);
}

#[test]
fn tip_side_puts_tip_beside_dot() {
    for month in 1..=6 {
        assert_eq!(tip_side(month, false), "right");
    }
    for month in 7..=12 {
        assert_eq!(tip_side(month, false), "left");
    }
    for month in 1..=5 {
        assert_eq!(tip_side(month, true), "right");
    }
    for month in 7..=12 {
        assert_eq!(tip_side(month, true), "left");
    }
    // 狭い画面の6月だけ右に出すとカードをはみ出すため左に出す
    assert_eq!(tip_side(6, true), "left");
}

#[test]
fn tick_top_percent_matches_line_scale() {
    assert_eq!(tick_top_percent(0.0, 2_000_000.0), 100.0);
    assert_eq!(tick_top_percent(2_000_000.0, 2_000_000.0), 0.0);
    assert_eq!(tick_top_percent(1_000_000.0, 2_000_000.0), 50.0);
    assert_eq!(tick_top_percent(500_000.0, 0.0), 100.0);
}

#[test]
fn x_percent_centers_each_month_band() {
    let first = x_percent(1);
    let last = x_percent(12);
    assert!((first - 100.0 / 24.0).abs() < 1e-9);
    assert!((last - (100.0 - 100.0 / 24.0)).abs() < 1e-9);
    let positions: Vec<f64> = (1..=12).map(x_percent).collect();
    assert!(
        positions
            .windows(2)
            .all(|pair| (pair[1] - pair[0] - 100.0 / 12.0).abs() < 1e-9)
    );
}

#[test]
fn y_percent_scales_to_top() {
    assert_eq!(y_percent(0.0, 2_000_000.0), 100.0);
    assert_eq!(y_percent(2_000_000.0, 2_000_000.0), 0.0);
    assert_eq!(y_percent(1_000_000.0, 2_000_000.0), 50.0);
    assert_eq!(y_percent(3_000_000.0, 2_000_000.0), 0.0);
    assert_eq!(y_percent(1_000.0, 0.0), 100.0);
    assert_eq!(y_percent(f64::NAN, 2_000_000.0), 100.0);
}

#[test]
fn line_points_joins_month_centers() {
    assert_eq!(line_points(&[0.0, 100.0], 100.0), "4.17,100.00 12.50,0.00");
    assert_eq!(line_points(&[], 100.0), "");
    let points = line_points(&[0.0; 12], 10_000.0);
    assert_eq!(points.split(' ').count(), 12);
}

#[test]
fn area_points_closes_shape_along_bottom() {
    assert_eq!(area_points(&[], 10_000.0), "");
    let area = area_points(&[0.0; 12], 10_000.0);
    assert!(area.starts_with(&line_points(&[0.0; 12], 10_000.0)));
    assert!(area.ends_with("95.83,100.00 0.00,100.00"));
}

#[test]
fn max_value_ignores_values_that_are_not_finite() {
    assert_eq!(max_value(&[], &[]), 0.0);
    assert_eq!(max_value(&[f64::NAN, 3.0], &[f64::INFINITY]), 3.0);
}
