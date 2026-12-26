use super::*;

fn report() -> Arc<SecurityPerformanceResponse> {
    Arc::new(SecurityPerformanceResponse {
        securities: vec![],
        current_year_taxable_realized_pnl: 1000.into(),
        current_year_taxable_dividends: 200.into(),
        first_dividend_date: None,
        first_trade_date: None,
    })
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
