// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_mode/auto_sleep/weekly_interval_timer.{h,cc}`.
//!
//! The timer calls a callback when the current time is inside a weekly
//! interval, and again at the start of every later occurrence of the interval.
//! The C++ class uses `base::WallClockTimer`, `base::Clock` and the
//! `TimezoneSettings` observer. Here these are the traits [`WallClockTimer`],
//! [`WallClockTimerFactory`], [`TimezoneSource`] and [`TimezoneObserver`], and
//! the clock is `chromium_base::time::Clock`. The posted check is done on the
//! `TaskQueue` that the factory is given.

use chromeos_ash_s30::weekly_time::WeeklyTime;
use chromeos_ash_s35::weekly_time_interval::WeeklyTimeInterval;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use google_apis_common_s1::time_util::LocalTimeZone;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `base::WallClockTimer`: a timer that runs a task at a wall clock time. A
/// call to `start` replaces the pending task.
pub trait WallClockTimer {
    /// `Start(FROM_HERE, at, task)`.
    fn start(&self, at: Time, task: Box<dyn FnOnce()>);
}

/// Creates the wall clock timers of the [`WeeklyIntervalTimer`]s.
pub trait WallClockTimerFactory {
    /// Creates one timer.
    fn create(&self) -> Box<dyn WallClockTimer>;
}

/// `system::TimezoneSettings::Observer`: told when the time zone changes.
pub trait TimezoneObserver {
    /// `TimezoneChanged`, given the ID of the new time zone.
    fn timezone_changed(&self, timezone_id: &[u16]);
}

/// The part of `system::TimezoneSettings` that the timer uses.
pub trait TimezoneSource {
    /// `GetCurrentTimezoneID()`.
    fn current_timezone_id(&self) -> Vec<u16>;
    /// The local time zone, as `base::Time::LocalExplode` sees it.
    fn local_time_zone(&self) -> Box<dyn LocalTimeZone>;
    /// `ScopedObservation::Observe`. The observer is kept only while alive.
    fn add_observer(&self, observer: Weak<dyn TimezoneObserver>);
}

/// `GetDuration`: the time from `start` until the weekly time `end`.
fn get_duration(start: Time, end: &WeeklyTime, zone: &dyn LocalTimeZone) -> TimeDelta {
    WeeklyTime::get_local_weekly_time(start, zone).get_duration_to(end)
}

/// `TimeFallsInInterval`.
fn time_falls_in_interval(
    time: Time,
    interval: &WeeklyTimeInterval,
    zone: &dyn LocalTimeZone,
) -> bool {
    interval.contains(&WeeklyTime::get_local_weekly_time(time, zone))
}

/// The state of one timer, shared with the callbacks that the timer schedules.
struct Inner {
    /// `clock_`.
    clock: Rc<dyn Clock>,
    /// `timer_until_start_of_interval_`.
    timer: Rc<dyn WallClockTimer>,
    /// `time_interval_`.
    time_interval: WeeklyTimeInterval,
    /// `on_interval_start_callback_`.
    on_interval_start: Rc<dyn Fn(TimeDelta)>,
    /// The time zone settings.
    timezone: Rc<dyn TimezoneSource>,
    /// `last_known_time_zone_id_`.
    last_known_time_zone_id: Vec<u16>,
}

/// The `TimezoneSettings::Observer` of a timer. It holds the timer only weakly.
struct TimezoneListener {
    /// The timer that this listener reports to.
    inner: Weak<RefCell<Inner>>,
}

impl TimezoneObserver for TimezoneListener {
    fn timezone_changed(&self, timezone_id: &[u16]) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let changed = {
            let mut state = inner.borrow_mut();
            if timezone_id == state.last_known_time_zone_id.as_slice() {
                false
            } else {
                state.last_known_time_zone_id = timezone_id.to_vec();
                true
            }
        };
        if changed {
            check_interval_and_start_timer(&inner);
        }
    }
}

/// `CheckIntervalAndStartTimer`: runs the callback if the time is inside the
/// interval, then schedules the timer for the next start of the interval.
fn check_interval_and_start_timer(inner: &Rc<RefCell<Inner>>) {
    // The handles are copied out, so that no borrow of `Inner` is held while
    // the clock, the time zone or the callback of the caller runs.
    let (clock, timezone, time_interval, callback) = {
        let state = inner.borrow();
        (
            Rc::clone(&state.clock),
            Rc::clone(&state.timezone),
            state.time_interval,
            Rc::clone(&state.on_interval_start),
        )
    };
    let now = clock.now();
    let zone = timezone.local_time_zone();
    let in_interval = time_falls_in_interval(now, &time_interval, zone.as_ref());
    let duration_to_end = get_duration(now, &time_interval.end(), zone.as_ref());
    if in_interval {
        callback(duration_to_end);
    }
    schedule_timer_at_next_interval_start(inner);
}

/// `ScheduleTimerAtNextIntervalStart`.
fn schedule_timer_at_next_interval_start(inner: &Rc<RefCell<Inner>>) {
    let (clock, timezone, time_interval, timer) = {
        let state = inner.borrow();
        (
            Rc::clone(&state.clock),
            Rc::clone(&state.timezone),
            state.time_interval,
            Rc::clone(&state.timer),
        )
    };
    let now = clock.now();
    let zone = timezone.local_time_zone();
    let mut timer_duration = get_duration(now, &time_interval.start(), zone.as_ref());
    if timer_duration == TimeDelta::ZERO {
        // The current time is exactly the start of the interval, so sleep for
        // a full week.
        timer_duration = TimeDelta::from_days(7);
    }
    let weak = Rc::downgrade(inner);
    timer.start(
        now + timer_duration,
        Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                check_interval_and_start_timer(&inner);
            }
        }),
    );
}

/// `WeeklyIntervalTimer::Factory`: creates timers that share a clock, timers
/// and time zone settings.
pub struct WeeklyIntervalTimerFactory {
    /// `clock_`.
    clock: Rc<dyn Clock>,
    /// The source of the timers.
    timers: Rc<dyn WallClockTimerFactory>,
    /// The time zone settings.
    timezone: Rc<dyn TimezoneSource>,
    /// The queue that the first check is posted to.
    task_queue: TaskQueue,
}

impl WeeklyIntervalTimerFactory {
    /// Creates the factory.
    #[must_use]
    pub fn new(
        clock: Rc<dyn Clock>,
        timers: Rc<dyn WallClockTimerFactory>,
        timezone: Rc<dyn TimezoneSource>,
        task_queue: TaskQueue,
    ) -> Self {
        Self {
            clock,
            timers,
            timezone,
            task_queue,
        }
    }

    /// `Create`: a timer for `time_interval`, which calls
    /// `on_interval_start_callback` with the length of the interval that
    /// remains.
    #[must_use]
    pub fn create(
        &self,
        time_interval: WeeklyTimeInterval,
        on_interval_start_callback: Rc<dyn Fn(TimeDelta)>,
    ) -> WeeklyIntervalTimer {
        let inner = Rc::new(RefCell::new(Inner {
            clock: Rc::clone(&self.clock),
            timer: Rc::from(self.timers.create()),
            time_interval,
            on_interval_start: on_interval_start_callback,
            timezone: Rc::clone(&self.timezone),
            last_known_time_zone_id: self.timezone.current_timezone_id(),
        }));
        let listener: Rc<dyn TimezoneObserver> = Rc::new(TimezoneListener {
            inner: Rc::downgrade(&inner),
        });
        self.timezone.add_observer(Rc::downgrade(&listener));
        // Start the timer asynchronously, so that the callback is not run from
        // inside the constructor.
        let weak = Rc::downgrade(&inner);
        self.task_queue.post(move || {
            if let Some(inner) = weak.upgrade() {
                check_interval_and_start_timer(&inner);
            }
        });
        WeeklyIntervalTimer {
            inner,
            _listener: listener,
        }
    }
}

/// `ash::WeeklyIntervalTimer`.
pub struct WeeklyIntervalTimer {
    /// The shared state of the timer.
    inner: Rc<RefCell<Inner>>,
    /// The time zone observer, which is dropped with the timer.
    _listener: Rc<dyn TimezoneObserver>,
}

impl WeeklyIntervalTimer {
    /// `time_interval()`: the interval of the timer.
    #[must_use]
    pub fn time_interval(&self) -> WeeklyTimeInterval {
        self.inner.borrow().time_interval
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    /// Day numbers as `policy::WeeklyTime` uses them: Monday is 1.
    const WEDNESDAY: i32 = 3;
    const FRIDAY: i32 = 5;
    const SATURDAY: i32 = 6;

    /// A time zone with a fixed offset from UTC.
    struct FixedOffsetZone(TimeDelta);

    impl LocalTimeZone for FixedOffsetZone {
        fn offset_at_utc(&self, _utc: Time) -> TimeDelta {
            self.0
        }
    }

    /// The offsets of the zones that the tests use. These are fixed offsets,
    /// not ICU rules. `CET` is chosen to be 8 hours ahead of `PST`, which is
    /// the relation that the C++ test states in its comment.
    fn zone_offset(id: &str) -> TimeDelta {
        match id {
            "PST" => TimeDelta::from_hours(-8),
            "CET" | "GMT" => TimeDelta::ZERO,
            // The ICU rules of the C++ test are not available here. The test
            // only needs the zone change to reprogram the timer, so a fixed
            // offset is used for `GMT+1`.
            "GMT+1" => TimeDelta::from_hours(-1),
            other => panic!("unknown test time zone {other}"),
        }
    }

    /// The time zone settings of a test. Changing the zone notifies observers.
    struct FakeTimezone {
        /// The current zone ID and its offset.
        state: RefCell<(String, TimeDelta)>,
        observers: RefCell<Vec<Weak<dyn TimezoneObserver>>>,
    }

    impl FakeTimezone {
        fn new(id: &str) -> Rc<Self> {
            Rc::new(Self {
                state: RefCell::new((id.to_string(), zone_offset(id))),
                observers: RefCell::new(Vec::new()),
            })
        }

        /// `SetTimezoneFromID`, which notifies the observers.
        fn set_timezone_from_id(&self, id: &str) {
            *self.state.borrow_mut() = (id.to_string(), zone_offset(id));
            let utf16: Vec<u16> = id.encode_utf16().collect();
            let observers: Vec<Rc<dyn TimezoneObserver>> = self
                .observers
                .borrow()
                .iter()
                .filter_map(Weak::upgrade)
                .collect();
            for observer in observers {
                observer.timezone_changed(&utf16);
            }
        }
    }

    impl TimezoneSource for FakeTimezone {
        fn current_timezone_id(&self) -> Vec<u16> {
            self.state.borrow().0.encode_utf16().collect()
        }

        fn local_time_zone(&self) -> Box<dyn LocalTimeZone> {
            Box::new(FixedOffsetZone(self.state.borrow().1))
        }

        fn add_observer(&self, observer: Weak<dyn TimezoneObserver>) {
            self.observers.borrow_mut().push(observer);
        }
    }

    /// One timer of the test: the pending task, if any.
    type Slot = Rc<RefCell<Option<(Time, Box<dyn FnOnce()>)>>>;

    /// Creates the fake timers and keeps their slots.
    struct FakeTimers {
        slots: Rc<RefCell<Vec<Slot>>>,
    }

    impl WallClockTimerFactory for FakeTimers {
        fn create(&self) -> Box<dyn WallClockTimer> {
            let slot: Slot = Rc::new(RefCell::new(None));
            self.slots.borrow_mut().push(Rc::clone(&slot));
            Box::new(FakeTimer { slot })
        }
    }

    struct FakeTimer {
        slot: Slot,
    }

    impl WallClockTimer for FakeTimer {
        fn start(&self, at: Time, task: Box<dyn FnOnce()>) {
            *self.slot.borrow_mut() = Some((at, task));
        }
    }

    /// The mock environment: a clock that moves only when told, timers and
    /// the task queue. It plays the role of `base::test::TaskEnvironment`.
    struct Env {
        clock: TestClock,
        slots: Rc<RefCell<Vec<Slot>>>,
        timezone: Rc<FakeTimezone>,
        queue: TaskQueue,
    }

    impl Env {
        fn new(timezone_id: &str) -> Self {
            Self {
                clock: TestClock::default(),
                slots: Rc::new(RefCell::new(Vec::new())),
                timezone: FakeTimezone::new(timezone_id),
                queue: TaskQueue::default(),
            }
        }

        fn timer_factory(&self) -> WeeklyIntervalTimerFactory {
            WeeklyIntervalTimerFactory::new(
                Rc::new(self.clock.clone()),
                Rc::new(FakeTimers {
                    slots: Rc::clone(&self.slots),
                }),
                Rc::clone(&self.timezone) as Rc<dyn TimezoneSource>,
                self.queue.clone(),
            )
        }

        fn zone(&self) -> Box<dyn LocalTimeZone> {
            self.timezone.local_time_zone()
        }

        /// The earliest pending timer, as its slot and fire time.
        fn next_timer(&self) -> Option<(Slot, Time)> {
            let mut best: Option<(Slot, Time)> = None;
            for slot in self.slots.borrow().iter() {
                let at = slot.borrow().as_ref().map(|(at, _)| *at);
                if let Some(at) = at {
                    if best.as_ref().is_none_or(|(_, best_at)| at < *best_at) {
                        best = Some((Rc::clone(slot), at));
                    }
                }
            }
            best
        }

        /// Runs the posted tasks until none are left.
        fn run_until_idle(&self) {
            self.queue.run_until_idle();
        }

        /// Runs the next timer, moving the clock to its time.
        fn run_next_timer(&self) -> bool {
            let Some((slot, at)) = self.next_timer() else {
                return false;
            };
            let (_, task) = slot.borrow_mut().take().expect("slot has a task");
            if at > self.clock.now() {
                self.clock.set_now(at);
            }
            task();
            self.run_until_idle();
            true
        }

        /// `FastForwardBy`: runs every timer up to `target`, then moves the
        /// clock there.
        fn fast_forward_to(&self, target: Time) {
            while let Some((_, at)) = self.next_timer() {
                if at > target {
                    break;
                }
                self.run_next_timer();
            }
            self.clock.set_now(target);
            self.run_until_idle();
        }

        /// `FastForwardTimeTo` of the C++ test.
        fn fast_forward_time_to(&self, weekly_time: &WeeklyTime, delta: TimeDelta) {
            let now = self.clock.now();
            let current = WeeklyTime::get_local_weekly_time(now, self.zone().as_ref());
            let duration = current.get_duration_to(weekly_time);
            self.fast_forward_to(now + duration + delta);
        }
    }

    /// The interval-start calls, as the `TestFuture` of the C++ test records
    /// them.
    #[derive(Clone, Default)]
    struct Future {
        values: Rc<RefCell<Vec<TimeDelta>>>,
    }

    impl Future {
        fn callback(&self) -> Rc<dyn Fn(TimeDelta)> {
            let values = Rc::clone(&self.values);
            Rc::new(move |delta| values.borrow_mut().push(delta))
        }

        fn is_ready(&self) -> bool {
            !self.values.borrow().is_empty()
        }

        /// `Take()`: runs timers until a value arrives, then returns it.
        fn take(&self, env: &Env) -> TimeDelta {
            while !self.is_ready() {
                assert!(env.run_next_timer(), "no timer would produce a value");
            }
            self.values.borrow_mut().remove(0)
        }
    }

    fn weekly(day: i32, hours: i64) -> WeeklyTime {
        WeeklyTime::new(day, (TimeDelta::from_hours(hours).in_millis()) as i32, None)
    }

    fn create_interval(
        start_day: i32,
        start_hours: i64,
        end_day: i32,
        end_hours: i64,
    ) -> WeeklyTimeInterval {
        WeeklyTimeInterval::new(weekly(start_day, start_hours), weekly(end_day, end_hours))
    }

    /// `AnyInterval()`: Friday 21:00 to Saturday 06:00.
    fn any_interval() -> WeeklyTimeInterval {
        create_interval(FRIDAY, 21, SATURDAY, 6)
    }

    /// `GetDuration(interval)`.
    fn interval_duration(interval: &WeeklyTimeInterval) -> TimeDelta {
        interval.start().get_duration_to(&interval.end())
    }

    fn create_timer(
        env: &Env,
        interval: WeeklyTimeInterval,
        callback: Rc<dyn Fn(TimeDelta)>,
    ) -> WeeklyIntervalTimer {
        let timer = env.timer_factory().create(interval, callback);
        // The timer could immediately schedule a call to the callback, so give
        // that a chance to happen.
        env.run_until_idle();
        timer
    }

    #[test]
    fn timer_works_when_time_falls_in_current_interval() {
        let env = Env::new("GMT");
        let future = Future::default();
        let interval = any_interval();
        // The callback runs when the timer is created at the start of the
        // interval.
        env.fast_forward_time_to(&interval.start(), TimeDelta::ZERO);
        let _timer = create_timer(&env, interval, future.callback());
        assert_eq!(future.take(&env), interval_duration(&interval));
    }

    #[test]
    fn timer_works_when_time_falls_inside_interval() {
        let env = Env::new("GMT");
        let future = Future::default();
        let interval = any_interval();
        // The callback runs when the timer is created during the interval.
        let delta = TimeDelta::from_micros(interval_duration(&interval).in_micros() / 2);
        env.fast_forward_time_to(&interval.start(), delta);
        let _timer = create_timer(&env, interval, future.callback());
        let remaining = interval_duration(&interval) - delta;
        assert_eq!(future.take(&env), remaining);
    }

    #[test]
    fn timer_runs_in_the_future() {
        let env = Env::new("GMT");
        let future = Future::default();
        let interval = any_interval();
        // Outside the interval, the timer is scheduled for the future.
        env.fast_forward_time_to(&interval.start(), -TimeDelta::from_minutes(5));
        let _timer = create_timer(&env, interval, future.callback());
        assert!(!future.is_ready());
        env.fast_forward_time_to(&interval.start(), TimeDelta::ZERO);
        assert_eq!(future.take(&env), interval_duration(&interval));
    }

    #[test]
    fn should_not_run_callback_when_created_at_interval_end() {
        let env = Env::new("GMT");
        let future = Future::default();
        let interval = any_interval();
        // The test starts exactly at the end of the interval.
        env.fast_forward_time_to(&interval.end(), TimeDelta::ZERO);
        let _timer = create_timer(&env, interval, future.callback());
        // The timer does not run immediately.
        assert!(!future.is_ready());
        // It does not run before the interval starts.
        env.fast_forward_time_to(&interval.start(), -TimeDelta::from_secs(1));
        assert!(!future.is_ready());
        // It runs when the interval starts.
        env.fast_forward_time_to(&interval.start(), TimeDelta::ZERO);
        assert!(future.is_ready());
    }

    #[test]
    fn timer_runs_every_week() {
        let env = Env::new("GMT");
        let future = Future::default();
        let interval = any_interval();
        // The test starts before the interval.
        env.fast_forward_time_to(&interval.start(), -TimeDelta::from_minutes(5));
        let _timer = create_timer(&env, interval, future.callback());
        for _ in 0..3 {
            env.fast_forward_time_to(&interval.start(), TimeDelta::ZERO);
            assert_eq!(future.take(&env), interval_duration(&interval));
        }
    }

    #[test]
    fn two_timers_work_concurrently() {
        let env = Env::new("GMT");
        let future_1 = Future::default();
        let future_2 = Future::default();
        let interval_1 = create_interval(WEDNESDAY, 7, WEDNESDAY, 21);
        let interval_2 = create_interval(FRIDAY, 7, FRIDAY, 21);
        // The test starts before the first interval.
        env.fast_forward_time_to(&interval_1.start(), -TimeDelta::from_minutes(5));
        let _timer_1 = create_timer(&env, interval_1, future_1.callback());
        let _timer_2 = create_timer(&env, interval_2, future_2.callback());
        // Moving into the first interval triggers the first callback.
        env.fast_forward_time_to(&interval_1.start(), TimeDelta::ZERO);
        assert_eq!(future_1.take(&env), interval_duration(&interval_1));
        assert!(!future_2.is_ready());
        // Moving into the second interval triggers the second callback.
        env.fast_forward_time_to(&interval_2.start(), TimeDelta::ZERO);
        assert!(!future_1.is_ready());
        assert_eq!(future_2.take(&env), interval_duration(&interval_2));
    }

    #[test]
    fn timezone_changes_reprogram_timer() {
        let env = Env::new("PST");
        let future = Future::default();
        let interval = any_interval();
        env.fast_forward_time_to(&interval.start(), -TimeDelta::from_hours(8));
        let _timer = create_timer(&env, interval, future.callback());
        // The zone change moves the interval start into the present, so the
        // interval starts at once.
        env.timezone.set_timezone_from_id("CET");
        assert_eq!(future.take(&env), interval_duration(&interval));
    }

    #[test]
    fn timezone_changes_restart_timer() {
        let env = Env::new("GMT");
        let future = Future::default();
        let interval = any_interval();
        env.fast_forward_time_to(&interval.start(), TimeDelta::ZERO);
        let _timer = create_timer(&env, interval, future.callback());
        assert_eq!(future.take(&env), interval_duration(&interval));
        // The new zone moves the interval start into the present.
        env.timezone.set_timezone_from_id("GMT+1");
        assert_eq!(future.take(&env), interval_duration(&interval));
    }

    #[test]
    fn timezone_change_to_same_timezone_does_not_retrigger_callback() {
        let env = Env::new("GMT");
        let interval = any_interval();
        let count = Rc::new(RefCell::new(0));
        let counter = Rc::clone(&count);
        let callback: Rc<dyn Fn(TimeDelta)> = Rc::new(move |_| *counter.borrow_mut() += 1);
        env.fast_forward_time_to(&interval.start(), TimeDelta::ZERO);
        let _timer = create_timer(&env, interval, callback);
        assert_eq!(*count.borrow(), 1);
        env.timezone.set_timezone_from_id("GMT");
        env.run_until_idle();
        // The same zone does not run the callback again.
        assert_eq!(*count.borrow(), 1);
        env.fast_forward_time_to(&interval.end(), TimeDelta::ZERO);
        assert_eq!(*count.borrow(), 1);
    }

    #[test]
    fn time_interval_is_the_one_given() {
        let env = Env::new("GMT");
        let interval = any_interval();
        let timer = create_timer(&env, interval, Future::default().callback());
        assert_eq!(timer.time_interval(), interval);
    }

    #[test]
    fn dropped_timer_does_not_run_callback() {
        let env = Env::new("GMT");
        let future = Future::default();
        let interval = any_interval();
        env.fast_forward_time_to(&interval.start(), -TimeDelta::from_minutes(5));
        let timer = create_timer(&env, interval, future.callback());
        drop(timer);
        env.fast_forward_time_to(&interval.start(), TimeDelta::from_minutes(1));
        assert!(!future.is_ready());
    }
}
