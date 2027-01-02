use super::*;

#[test]
fn dividend_ticks_cover_the_maximum_and_align_with_the_bars() {
    let scale = Scale::new([18_900., 31_500., 48_300., 70_100., 85_600.]);
    assert_eq!(scale.ticks, [0., 50_000., 100_000.]);
    assert_eq!(scale.percent(scale.top), 100.);
    assert_eq!(scale.percent(50_000.), 50.);
    assert_eq!(scale.percent(85_600.), 85.6);
}

#[test]
fn mixed_values_stop_at_the_largest_loss() {
    let scale = Scale::new([145_346., 36_815., 0., -68_300., 988_595.]);
    assert_eq!(scale.ticks, [0., 500_000., 1_000_000.]);
    assert_eq!(scale.bottom, -68_300.);
    assert!((scale.percent(scale.top) - scale.percent(-68_300.) - 100.).abs() < 1e-10);

    let scale = Scale::new([-650_000., 100_000., -500_000., 750_000., 0.]);
    assert_eq!(scale.ticks, [-500_000., 0., 500_000., 1_000_000.]);
    assert_eq!(scale.percent(-500_000.), -scale.percent(500_000.));
    assert_eq!(labels::axis_yen_short(scale.ticks[0]), "−50万");
}

#[test]
fn losses_only_extend_to_a_tick_below_the_largest_loss() {
    let scale = Scale::new([-8_900., -1_000., -5_000., -2_000., -500.]);
    assert_eq!(scale.ticks, [-10_000., -5_000., 0.]);
    assert_eq!(scale.top, 0.);
    assert_eq!(scale.percent(-5_000.), -50.);
    assert_eq!(labels::axis_yen_short(scale.ticks[1]), "−5,000");
}

#[test]
fn zero_small_and_large_amounts_use_the_home_axis() {
    for max in [0., 8_000., 250_000_000.] {
        let scale = Scale::new([max, 0., 0., 0., 0.]);
        assert_eq!(scale.ticks, cumulative_chart::axis_ticks(max));
        assert!(scale.top >= max);
        assert_eq!(scale.percent(0.), 0.);
    }
    let scale = Scale::new([250_000_000.; 5]);
    assert_eq!(labels::axis_yen_short(scale.top), "3億");
}
