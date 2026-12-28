use super::*;

fn report() -> Arc<SecurityPerformanceResponse> {
    Arc::new(SecurityPerformanceResponse {
        account_rows: vec![],
        available_years: vec![],
        selected_year_tax: None,
        current_year_taxable_realized_pnl: 1000.into(),
        current_year_taxable_dividends: 200.into(),
        next_year_taxable_realized_pnl: Some(300.into()),
        next_year_taxable_dividends: Some(100.into()),
    })
}

#[test]
fn cached_report_uses_the_sale_day_and_the_matching_tax_year() {
    let cached = State::Ready(report(), "2026-12-28".into(), String::new());
    let tax = |today, closed| {
        let State::Ready(data, sale_day, _) = cached.clone().for_date(today) else {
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
        let cached = State::Ready(data, "2026-12-31".into(), String::new());
        let State::Ready(data, sale_day, _) = cached.for_date(today) else {
            panic!("取得済みの結果が消えた");
        };
        assert!(data.settlement_tax(&sale_day, false).is_none());
    }
}

#[test]
fn cached_report_is_hidden_on_logout_and_generation_change() {
    let generation = Generation::default();
    let result = (
        generation,
        State::Ready(report(), "2026-06-01".into(), String::new()),
    );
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
        store.settle(
            generation,
            State::Ready(original.clone(), today.into(), String::new()),
        );
        store.settle(
            generation,
            State::Ready(report(), today.into(), String::new()),
        );
        store.settle(generation, State::Failed(String::new(), String::new()));
        assert!(matches!(current(), State::Ready(data, _, _) if Arc::ptr_eq(&original, &data)));
        store.settle(
            generation,
            State::Ready(report(), "2026-06-02".into(), String::new()),
        );
        assert!(matches!(current(), State::Ready(_, day, _) if day == "2026-06-02"));
        store.invalidate();
        assert!(matches!(current(), State::Loading));
        store.settle(generation, State::Failed(String::new(), String::new()));
        assert!(matches!(current(), State::Failed(..)));
    });
}

#[test]
fn failure_only_reaches_the_requesting_session() {
    let generation = Generation::default();
    let result = (generation, State::Failed(String::new(), String::new()));
    assert!(matches!(
        current_state(Some(generation), Some(&result)),
        State::Failed(..)
    ));
    assert!(matches!(
        current_state(Some(generation.next()), Some(&result)),
        State::Loading
    ));
    assert!(matches!(current_state(None, Some(&result)), State::Loading));
}

fn with_store(test: impl FnOnce(PerformanceStore, SessionStore)) {
    let _ = any_spawner::Executor::init_futures_executor();
    Owner::new().with(|| {
        let session = SessionStore::new();
        session
            .user
            .set(Some(crate::testing::asset_balance::user("alice")));
        test(PerformanceStore::new(Holdings::default()), session);
    });
}

#[test]
fn invalidated_response_cannot_publish_or_clear_the_replacement() {
    with_store(|store, session| {
        let generation = session.generation.get_untracked();
        let day = "2026-06-01";
        let begin = || store.begin(generation, day.into(), String::new());
        let old = begin().unwrap();
        store.invalidate();
        let new = begin().unwrap();
        store.finish(&old, session, day, Ok((*report()).clone()));
        assert!(store.response.get_untracked().is_none());
        assert!(begin().is_none());
        store.finish(&new, session, day, Ok((*report()).clone()));
        assert!(matches!(
            store.response.get_untracked(),
            Some((_, State::Ready(..)))
        ));
        assert!(begin().is_some());
    });
}

#[test]
fn response_after_logout_is_discarded_even_before_invalidation() {
    with_store(|store, session| {
        let day = "2026-06-01";
        let generation = session.generation.get_untracked();
        let request = store.begin(generation, day.into(), String::new()).unwrap();
        session.mark_unauthenticated();
        store.finish(&request, session, day, Ok((*report()).clone()));
        assert!(store.response.get_untracked().is_none());
        assert!(store.pending.get_value().is_none());
    });
}

#[test]
fn logout_and_late_unauthorized_response_do_not_affect_the_next_user() {
    with_store(|store, session| {
        let day = "2026-06-01";
        let begin = || {
            store.begin(
                session.generation.get_untracked(),
                day.into(),
                String::new(),
            )
        };
        let old = begin().unwrap();
        session.mark_unauthenticated();
        session
            .user
            .set(Some(crate::testing::asset_balance::user("bob")));
        let new = begin().unwrap();
        store.finish(&old, session, day, Err(ApiError::http(401)));
        assert!(session.user.get_untracked().is_some());
        assert!(begin().is_none());
        store.finish(&new, session, day, Err(ApiError::http(401)));
        assert!(session.user.get_untracked().is_none());
        assert!(store.pending.get_value().is_none());
    });
}

#[test]
fn midnight_discards_the_previous_days_response_before_the_clock_ticks() {
    with_store(|store, session| {
        let generation = session.generation.get_untracked();
        let old = store
            .begin(generation, "2026-12-31".into(), String::new())
            .unwrap();
        store.finish(&old, session, "2027-01-01", Ok((*report()).clone()));
        assert!(store.response.get_untracked().is_none());
        assert!(store.pending.get_value().is_none());
        assert!(
            store
                .begin(generation, "2027-01-01".into(), String::new())
                .is_some()
        );
    });
}

#[test]
fn different_period_supersedes_pending_and_never_falls_back_on_failure() {
    with_store(|store, session| {
        let day = "2026-06-01";
        let begin = |period: &str| {
            store.begin(
                session.generation.get_untracked(),
                day.into(),
                period.to_owned(),
            )
        };
        let initial = begin("2026").unwrap();
        store.finish(&initial, session, day, Ok((*report()).clone()));
        let old = begin("2025").unwrap();
        assert!(begin("2025").is_none());
        let new = begin("2024").unwrap();
        assert!(
            matches!(store.response.get_untracked(), Some((_, State::Ready(_, _, p))) if p == "2026")
        );
        store.finish(&new, session, day, Err(ApiError::http(400)));
        store.finish(&old, session, day, Ok((*report()).clone()));
        assert!(
            matches!(store.response.get_untracked(), Some((_, State::Failed(_, p))) if p == "2024")
        );
    });
}

#[test]
fn api_uses_the_same_period_as_the_date_filter() {
    assert_eq!(period_params(""), Vec::<(&str, &str)>::new());
    assert_eq!(period_params("2026"), [("year", "2026")]);
    assert_eq!(period_params("2026-12"), [("year_month", "2026-12")]);
    assert_eq!(period_params("2026-12-01"), [("date", "2026-12-01")]);
    assert_eq!(period_params("2026-12-01.."), [("date_from", "2026-12-01")]);
    assert_eq!(period_params("..2026-12-31"), [("date_to", "2026-12-31")]);
    assert_eq!(
        period_params("2026-12-01..2026-12-31"),
        [("date_from", "2026-12-01"), ("date_to", "2026-12-31")]
    );
}
