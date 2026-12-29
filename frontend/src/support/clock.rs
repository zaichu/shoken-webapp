use crate::ui::format;
use leptos::prelude::*;

pub(crate) type Date = (i32, u32, u32);

#[derive(Clone, Copy)]
pub(crate) struct JstClock {
    pub today: RwSignal<Date>,
    pub year_month: Memo<(i32, u32)>,
    pub year: Memo<i32>,
    pub after_close: RwSignal<bool>,
}

pub(crate) fn now() -> (Date, bool) {
    let instant = js_sys::Date::new_0();
    let date = format::today_jst_from_timestamp(instant.get_time() / 1000.0);
    let time = (
        (instant.get_utc_hours() + 9) % 24,
        instant.get_utc_minutes(),
    );
    (date, time >= (15, 30))
}

impl JstClock {
    fn refresh(self) {
        let (date, closed) = now();
        if self.today.get_untracked() != date {
            self.today.set(date);
        }
        if self.after_close.get_untracked() != closed {
            self.after_close.set(closed);
        }
    }
}

pub(crate) fn provide_clock() {
    let (date, closed) = now();
    let today = RwSignal::new(date);
    let clock = JstClock {
        today,
        year_month: Memo::new(move |_| {
            let (year, month, _) = today.get();
            (year, month)
        }),
        year: Memo::new(move |_| today.get().0),
        after_close: RwSignal::new(closed),
    };
    provide_context(clock);
    let timer = gloo_timers::callback::Interval::new(1_000, move || clock.refresh());
    let timer = send_wrapper::SendWrapper::new(timer);
    on_cleanup(move || drop(timer));
}

pub(crate) fn use_clock() -> JstClock {
    let clock = expect_context::<JstClock>();
    clock.refresh();
    clock
}
