use super::*;

fn report() -> Arc<SecurityPerformanceResponse> {
    Arc::new(SecurityPerformanceResponse {
        securities: vec![],
        account_rows: vec![],
        current_year_taxable_realized_pnl: 1000.into(),
        current_year_taxable_dividends: 200.into(),
        next_year_taxable_realized_pnl: Some(300.into()),
        next_year_taxable_dividends: Some(100.into()),
        first_dividend_date: None,
        first_trade_date: None,
    })
}

#[test]
fn cached_report_uses_the_sale_day_and_the_matching_tax_year() {
    let cached = State::Ready(report(), "2026-12-28".into());
    let tax = |today, closed| {
        let State::Ready(data, sale_day) = cached.clone().for_date(today) else {
            panic!("取得済みの結果が消えた");
        };
        data.settlement_tax(&sale_day, closed).unwrap()
    };
    let before = tax("2026-12-28", false);
    assert_eq!(before.year, 2026);
    assert_eq!(before.realized_pnl, 1000.into());
    let after = tax("2026-12-28", true);
    assert_eq!(after.year, 2027);
    assert_eq!(after.realized_pnl, 300.into());
    assert_eq!(after.dividends, 100.into());
    assert_eq!(tax("2026-12-29", false), after);
    assert_eq!(tax("2027-01-01", false), after);
    assert_eq!(tax("2026-12-28", false), before);
}

#[test]
fn missing_year_totals_never_reuse_another_year() {
    let mut data = report();
    Arc::make_mut(&mut data).next_year_taxable_dividends = None;
    for (data, today) in [
        (data, "2027-01-01"),
        (report(), "2027-12-31"),
        (report(), "2028-01-01"),
    ] {
        let cached = State::Ready(data, "2026-12-31".into());
        let State::Ready(data, sale_day) = cached.for_date(today) else {
            panic!("取得済みの結果が消えた");
        };
        assert!(data.settlement_tax(&sale_day, false).is_none());
    }
}

#[test]
fn cached_report_is_hidden_on_logout_and_generation_change() {
    let generation = Generation::default();
    let result = (generation, State::Ready(report(), "2026-06-01".into()));
    assert!(matches!(
        current_state(Some(generation), Some(&result)),
        State::Ready(..)
    ));
    assert!(matches!(
        current_state(Some(generation.next()), Some(&result)),
        State::Loading
    ));
    assert!(matches!(current_state(None, Some(&result)), State::Loading));
}

#[test]
fn unchanged_and_failed_refresh_keep_the_report_but_new_day_replaces_it() {
    let _ = any_spawner::Executor::init_futures_executor();
    Owner::new().with(|| {
        let store = PerformanceStore::new(Holdings::default());
        let generation = Generation::default();
        let original = report();
        let today = "2026-06-01";
        let current = || {
            store
                .response
                .with_untracked(|slot| current_state(Some(generation), slot.as_ref()))
        };
        store.settle(generation, State::Ready(original.clone(), today.into()));
        store.settle(generation, State::Ready(report(), today.into()));
        store.settle(generation, State::Failed(String::new()));
        assert!(matches!(current(), State::Ready(data, _) if Arc::ptr_eq(&original, &data)));
        store.settle(generation, State::Ready(report(), "2026-06-02".into()));
        assert!(matches!(current(), State::Ready(_, day) if day == "2026-06-02"));
        store.invalidate();
        assert!(matches!(current(), State::Loading));
        store.settle(generation, State::Failed(String::new()));
        assert!(matches!(current(), State::Failed(_)));
    });
}

#[test]
fn failure_only_reaches_the_requesting_session() {
    let generation = Generation::default();
    let result = (generation, State::Failed(String::new()));
    assert!(matches!(
        current_state(Some(generation), Some(&result)),
        State::Failed(_)
    ));
    assert!(matches!(
        current_state(Some(generation.next()), Some(&result)),
        State::Loading
    ));
    assert!(matches!(current_state(None, Some(&result)), State::Loading));
}
