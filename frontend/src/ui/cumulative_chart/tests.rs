use super::*;

#[test]
fn short_labels_use_man_and_oku() {
    assert_eq!(labels::axis_yen_short(0.0), "0");
    assert_eq!(labels::axis_yen_short(5_000.0), "5,000");
    assert_eq!(labels::axis_yen_short(500_000.0), "50万");
    assert_eq!(labels::axis_yen_short(1_500_000.0), "150万");
    assert_eq!(labels::axis_yen_short(15_000.0), "1.5万");
    assert_eq!(labels::axis_yen_short(200_000_000.0), "2億");
    assert_eq!(labels::axis_yen_short(150_000_000.0), "1.5億");
}

#[test]
fn cumulative_sums_accumulate_monthly_amounts() {
    // 1か月だけ大きい年もその月までの累計になる
    let sums = cumulative_sums(&[
        0.0,
        0.0,
        1_612_332.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ]);
    assert_eq!(sums[0], 0.0);
    assert_eq!(sums[2], 1_612_332.0);
    assert_eq!(sums[11], 1_612_332.0);
    // 全部 0 の年は 0 のまま
    assert_eq!(cumulative_sums(&[0.0; 12]), [0.0; 12]);
    // 桁の多い金額もそのまま足す
    let sums = cumulative_sums(&[
        250_000_000.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        50_000_000.0,
    ]);
    assert_eq!(sums[0], 250_000_000.0);
    assert_eq!(sums[11], 300_000_000.0);
}

#[test]
fn step_month_moves_within_this_year() {
    assert_eq!(step_month(6, 1, 12), 7);
    assert_eq!(step_month(6, -1, 12), 5);
    // 端では止まる
    assert_eq!(step_month(1, -1, 12), 1);
    assert_eq!(step_month(12, 1, 12), 12);
    // 今月を超えない(6月時点の End は6月)
    assert_eq!(step_month(6, 1, 6), 6);
    assert_eq!(step_month(5, 5, 6), 6);
}

#[test]
fn click_keeps_hovered_month_but_toggles_on_touch() {
    assert_eq!(next_selected(Some(3), 3, true), Some(3));
    assert_eq!(next_selected(None, 3, true), Some(3));
    assert_eq!(next_selected(Some(2), 3, true), Some(3));
    assert_eq!(next_selected(Some(3), 3, false), None);
    assert_eq!(next_selected(None, 3, false), Some(3));
    assert_eq!(next_selected(Some(2), 3, false), Some(3));
}

#[test]
fn scrub_starts_only_with_a_clear_horizontal_move() {
    assert!(starts_scrub(12.0, 3.0));
    assert!(starts_scrub(-12.0, 3.0));
    assert!(!starts_scrub(4.0, 0.0));
    assert!(!starts_scrub(12.0, 30.0));
}

fn texts(yen: Option<&Yen>) -> Option<&str> {
    yen.map(|yen| yen.text.as_str())
}

#[test]
fn cumulative_text_uses_the_unit_but_monthly_and_tip_values_stay_in_yen() {
    use crate::settings::{self, AmountUnit};

    let unit = settings::amount_unit_signal();
    let previous = unit.get_untracked();
    for (setting, total) in [
        (AmountUnit::Yen, "¥12,346"),
        (AmountUnit::Sen, "12.3千円"),
        (AmountUnit::Man, "1.2万円"),
    ] {
        unit.set(setting);
        let mut payments = [0.0; 12];
        payments[..2].copy_from_slice(&[12_000.0, 345.5]);
        let months = chart_months(&payments, Some(&payments), 2);
        let month = &months[1];
        assert_eq!(texts(month.monthly.as_ref()), Some("¥345.5"));
        assert!(month.slider_text().unwrap().contains(total));
        for cumulative in [&month.cumulative, &month.previous_cumulative] {
            assert_eq!(texts(cumulative.as_ref()), Some(total));
            assert_eq!(
                cumulative.as_ref().map(|yen| yen.tip_text.as_str()),
                Some("¥12,346")
            );
        }
    }
    unit.set(previous);
}

#[test]
fn chart_months_hide_future_receipts_but_keep_previous_year() {
    let current = [
        0.0, 0.0, 5_000.0, 0.0, 0.0, 2_000.0, 0.0, 3_000.0, 0.0, 0.0, 0.0, 0.0,
    ];
    let previous = [
        1_000.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4_000.0,
    ];
    let months = chart_months(&current, Some(&previous), 6);
    assert_eq!(months.len(), 12);
    assert_eq!(texts(months[0].previous_monthly.as_ref()), Some("¥1,000"));
    assert_eq!(texts(months[11].previous_monthly.as_ref()), Some("¥4,000"));
    assert_eq!(texts(months[5].previous_monthly.as_ref()), Some("¥0"));
    assert_eq!(texts(months[4].monthly.as_ref()), Some("¥0"));
    assert_eq!(texts(months[4].cumulative.as_ref()), Some("¥5,000"));
    assert_eq!(texts(months[5].monthly.as_ref()), Some("¥2,000"));
    assert_eq!(texts(months[5].cumulative.as_ref()), Some("¥7,000"));
    for month in &months[6..] {
        assert_eq!(month.monthly, None);
        assert_eq!(month.cumulative, None);
        assert_eq!(month.slider_text(), None);
    }
    assert_eq!(
        texts(months[6].previous_cumulative.as_ref()),
        Some("¥1,000")
    );
    assert_eq!(
        texts(months[11].previous_cumulative.as_ref()),
        Some("¥5,000")
    );
}

#[test]
fn chart_months_cover_january_december_and_missing_previous() {
    let current = [1_000.0; 12];
    let january = chart_months(&current, None, 1);
    assert_eq!(texts(january[0].cumulative.as_ref()), Some("¥1,000"));
    assert_eq!(january[1].cumulative, None);
    let december = chart_months(&current, None, 12);
    assert_eq!(texts(december[11].cumulative.as_ref()), Some("¥12,000"));
    assert!(
        december
            .iter()
            .all(|month| month.previous_cumulative.is_none() && month.previous_monthly.is_none())
    );
}

#[test]
fn chart_months_feed_the_axis_through_current_month_and_all_previous() {
    let current = [
        10_000.0, 0.0, 0.0, 0.0, 0.0, 0.0, 5_000.0, 0.0, 0.0, 0.0, 0.0, 20_000.0,
    ];
    let previous = [
        0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 50_000.0,
    ];
    let max = |previous: Option<&[f64; 12]>, current_month| {
        let months = chart_months(&current, previous, current_month);
        geometry::max_value(
            &values_of(&months, |month| month.cumulative.as_ref()),
            &values_of(&months, |month| month.previous_cumulative.as_ref()),
        )
    };
    assert_eq!(max(Some(&previous), 6), 50_000.0);
    assert_eq!(max(None, 6), 10_000.0);
    assert_eq!(max(None, 12), 35_000.0);
}

#[test]
fn key_action_opens_moves_and_closes() {
    assert_eq!(key_action("Escape", Some(3), 6), Some(KeyAction::Close));
    assert_eq!(key_action("Escape", None, 6), Some(KeyAction::Close));
    for key in ["Enter", " "] {
        assert_eq!(key_action(key, None, 6), Some(KeyAction::Show(6)));
        assert_eq!(key_action(key, Some(3), 6), Some(KeyAction::Close));
    }
    for key in ["ArrowLeft", "ArrowDown"] {
        assert_eq!(key_action(key, Some(3), 6), Some(KeyAction::Show(2)));
        assert_eq!(key_action(key, Some(1), 6), Some(KeyAction::Show(1)));
        assert_eq!(key_action(key, None, 6), Some(KeyAction::Show(5)));
    }
    for key in ["ArrowRight", "ArrowUp"] {
        assert_eq!(key_action(key, Some(3), 6), Some(KeyAction::Show(4)));
        assert_eq!(key_action(key, Some(6), 6), Some(KeyAction::Show(6)));
        assert_eq!(key_action(key, None, 6), Some(KeyAction::Show(6)));
    }
    assert_eq!(key_action("Home", Some(3), 6), Some(KeyAction::Show(1)));
    assert_eq!(key_action("End", Some(3), 6), Some(KeyAction::Show(6)));
    assert_eq!(key_action("Tab", Some(3), 6), None);
    assert_eq!(key_action("a", None, 6), None);
}

#[test]
fn only_million_yen_amounts_count_as_long_for_the_narrow_tip() {
    let mut current = [0.0; 12];
    current[0] = 999_999.0;
    let has_long = |current: &[f64; 12], previous: Option<&[f64; 12]>| {
        chart_months(current, previous, 1)
            .iter()
            .any(ChartMonth::has_long_amount)
    };
    assert!(!has_long(&current, None));
    let previous = [100_000.0; 12];
    assert!(has_long(&current, Some(&previous)));
    current[0] = 1_000_000.0;
    assert!(has_long(&current, None));
}
