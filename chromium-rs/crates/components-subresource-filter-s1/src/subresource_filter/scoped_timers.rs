// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/scoped_timers.h`.
//!
//! [`ScopedTimerImpl`] measures the time from its construction until it is
//! dropped, and passes the result to an export function. The time comes from a
//! [`TimeProvider`], which is a type with static methods, as in C++.
//!
//! The thread clock, [`ThreadTicksProvider`], is not supported: reading the CPU
//! time of a thread is an operating system call, and safe std has no such call.
//! Its `is_supported` is therefore `false`, and no thread timer measures or
//! reports anything.

use std::marker::PhantomData;
use std::ops::Sub;
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::{TimeDelta, TimeTicks};

/// The source of time of a [`ScopedTimerImpl`]. `is_supported` says whether the
/// provider can be used, and must not change between calls.
pub trait TimeProvider {
    /// The point in time that `now` returns. The difference of two points is the
    /// duration.
    type Time: Copy + Sub<Output = TimeDelta>;

    /// `IsSupported()`.
    fn is_supported() -> bool;

    /// `WaitUntilInitialized()`.
    fn wait_until_initialized();

    /// `Now()`.
    fn now() -> Self::Time;
}

/// `ScopedTimerImpl` measures its lifetime. The export function is called once,
/// when the timer is dropped, if the timer was activated. A timer is activated
/// if `activate` is true and the provider is supported. A moved-from timer is
/// not dropped as a timer, so it does not export. Assigning over a timer drops
/// the old one first, as in C++.
pub struct ScopedTimerImpl<P: TimeProvider, F: FnOnce(TimeDelta)> {
    export_functor: Option<F>,
    construction_time: Option<P::Time>,
    activated: bool,
    provider: PhantomData<P>,
}

impl<P: TimeProvider, F: FnOnce(TimeDelta)> ScopedTimerImpl<P, F> {
    /// Constructs a timer reporting its measurement to `export_functor`. The
    /// timer is activated iff `activate` && `P::is_supported()`.
    pub fn new(export_functor: F, activate: bool) -> Self {
        let activated = activate && P::is_supported();
        let construction_time = if activated {
            P::wait_until_initialized();
            Some(P::now())
        } else {
            None
        };
        Self {
            export_functor: Some(export_functor),
            construction_time,
            activated,
            provider: PhantomData,
        }
    }
}

impl<P: TimeProvider, F: FnOnce(TimeDelta)> Drop for ScopedTimerImpl<P, F> {
    fn drop(&mut self) {
        if self.activated {
            if let (Some(export_functor), Some(construction_time)) =
                (self.export_functor.take(), self.construction_time)
            {
                export_functor(P::now() - construction_time);
            }
        }
    }
}

// TimeProvider implementations ------------------------------------------------

/// `TimeTicksProvider`: monotonic time, measured from a point fixed in this
/// process.
pub struct TimeTicksProvider;

/// The origin of the monotonic time of this process.
fn process_origin() -> &'static Instant {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    ORIGIN.get_or_init(Instant::now)
}

impl TimeProvider for TimeTicksProvider {
    type Time = TimeTicks;

    fn is_supported() -> bool {
        true
    }

    fn wait_until_initialized() {}

    fn now() -> TimeTicks {
        let elapsed = process_origin().elapsed().as_micros();
        let micros = i64::try_from(elapsed).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// `base::ThreadTicks`. It holds the CPU time of a thread. Only the difference
/// of two values is meaningful.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ThreadTicks(TimeDelta);

impl Sub for ThreadTicks {
    type Output = TimeDelta;

    fn sub(self, other: Self) -> TimeDelta {
        self.0 - other.0
    }
}

/// `ThreadTicksProvider`. Not supported here, see the module documentation.
pub struct ThreadTicksProvider;

impl TimeProvider for ThreadTicksProvider {
    type Time = ThreadTicks;

    fn is_supported() -> bool {
        false
    }

    fn wait_until_initialized() {}

    fn now() -> ThreadTicks {
        ThreadTicks::default()
    }
}

// ScopedTimerImpl factories ---------------------------------------------------

/// The class used to produce scoped timers that use a certain provider.
pub struct ScopedTimerImplFactory<P: TimeProvider>(PhantomData<P>);

impl<P: TimeProvider> ScopedTimerImplFactory<P> {
    /// Returns a scoped timer which uses `export_functor` to report its
    /// measurement. The timer is activated iff `P::is_supported()`.
    pub fn start<F: FnOnce(TimeDelta)>(export_functor: F) -> ScopedTimerImpl<P, F> {
        ScopedTimerImpl::new(export_functor, true)
    }

    /// Like [`Self::start`], but the timer is activated iff `condition` &&
    /// `P::is_supported()`.
    pub fn start_if<F: FnOnce(TimeDelta)>(
        condition: bool,
        export_functor: F,
    ) -> ScopedTimerImpl<P, F> {
        ScopedTimerImpl::new(export_functor, condition)
    }

    /// Whether the provider is supported.
    pub fn is_supported() -> bool {
        P::is_supported()
    }
}

/// Measures time with [`TimeTicksProvider`].
pub type ScopedTimers = ScopedTimerImplFactory<TimeTicksProvider>;

/// Measures time with [`ThreadTicksProvider`]. See the module documentation.
pub type ScopedThreadTimers = ScopedTimerImplFactory<ThreadTicksProvider>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// Counts how many times the functor was called.
    fn counting_functor() -> (Rc<Cell<i32>>, impl FnOnce(TimeDelta)) {
        let calls = Rc::new(Cell::new(0));
        let inner = calls.clone();
        (calls, move |_: TimeDelta| inner.set(inner.get() + 1))
    }

    fn expect_functor_is_called_once_on_destruction<T: TimerFactory>() {
        let (calls, functor) = counting_functor();
        {
            let _scoped_timer = T::start_timer(functor);
            assert_eq!(0, calls.get());
        }
        let expected = if T::supported() { 1 } else { 0 };
        assert_eq!(expected, calls.get());
    }

    fn expect_stored_lambda_is_invoked_once_on_destruction<T: TimerFactory>() {
        let called = Rc::new(Cell::new(false));
        let flag = called.clone();
        let export_functor = move |_: TimeDelta| {
            assert!(!flag.get());
            flag.set(true);
        };
        {
            let _scoped_timer = T::start_timer(export_functor);
            assert!(!called.get());
        }
        assert_eq!(T::supported(), called.get());
    }

    fn expect_inline_lambda_is_invoked_once_on_destruction<T: TimerFactory>() {
        let called = Rc::new(Cell::new(false));
        let flag = called.clone();
        {
            let _scoped_timer = T::start_timer(move |_: TimeDelta| {
                assert!(!flag.get());
                flag.set(true);
            });
            assert!(!called.get());
        }
        assert_eq!(T::supported(), called.get());
    }

    fn expect_well_behaved_start_if<T: TimerFactory>(condition: bool) {
        let called = Rc::new(Cell::new(false));
        let flag = called.clone();
        {
            let _scoped_timer = T::start_if_timer(condition, move |_: TimeDelta| {
                assert!(!flag.get());
                flag.set(true);
            });
            assert!(!called.get());
        }
        assert_eq!(condition && T::supported(), called.get());
    }

    fn expect_well_behaved_move_constructor<T: TimerFactory>() {
        let (calls, functor) = counting_functor();
        let expected = if T::supported() { 1 } else { 0 };
        {
            let scoped_timer = T::start_timer(functor);
            assert_eq!(0, calls.get());
            {
                let another_scoped_timer = scoped_timer;
                assert_eq!(0, calls.get());
                drop(another_scoped_timer);
            }
            // |another_scoped_timer| should have called |export_functor|.
            assert_eq!(expected, calls.get());
        }
        // But |scoped_timer| should not have since then.
        assert_eq!(expected, calls.get());
    }

    fn expect_well_behaved_move_assignment<T: TimerFactory>() {
        let (calls, functor) = counting_functor();
        let expected = if T::supported() { 1 } else { 0 };
        let mut scoped_timer = T::start_timer(functor);
        assert_eq!(0, calls.get());
        {
            let another_scoped_timer = scoped_timer;
            assert_eq!(0, calls.get());
            scoped_timer = another_scoped_timer;
            assert_eq!(0, calls.get());
        }
        // |another_scoped_timer| shouldn't have called |export_functor|.
        assert_eq!(0, calls.get());
        // But |scoped_timer| should have, because it owns the measurement, once it
        // ends.
        drop(scoped_timer);
        assert_eq!(expected, calls.get());
    }

    /// Lets the tests above run for both factories.
    trait TimerFactory {
        type Provider: TimeProvider;
        fn supported() -> bool;
        fn start_timer<F: FnOnce(TimeDelta)>(f: F) -> ScopedTimerImpl<Self::Provider, F>;
        fn start_if_timer<F: FnOnce(TimeDelta)>(
            c: bool,
            f: F,
        ) -> ScopedTimerImpl<Self::Provider, F>;
    }

    impl<P: TimeProvider> TimerFactory for ScopedTimerImplFactory<P> {
        type Provider = P;
        fn supported() -> bool {
            Self::is_supported()
        }
        fn start_timer<F: FnOnce(TimeDelta)>(f: F) -> ScopedTimerImpl<P, F> {
            Self::start(f)
        }
        fn start_if_timer<F: FnOnce(TimeDelta)>(c: bool, f: F) -> ScopedTimerImpl<P, F> {
            Self::start_if(c, f)
        }
    }

    #[test]
    fn calls_functor() {
        expect_functor_is_called_once_on_destruction::<ScopedTimers>();
        expect_functor_is_called_once_on_destruction::<ScopedThreadTimers>();
    }

    #[test]
    fn calls_stored_lambda_functor() {
        expect_stored_lambda_is_invoked_once_on_destruction::<ScopedTimers>();
        expect_stored_lambda_is_invoked_once_on_destruction::<ScopedThreadTimers>();
    }

    #[test]
    fn calls_inline_lambda_functor() {
        expect_inline_lambda_is_invoked_once_on_destruction::<ScopedTimers>();
        expect_inline_lambda_is_invoked_once_on_destruction::<ScopedThreadTimers>();
    }

    #[test]
    fn start_if() {
        expect_well_behaved_start_if::<ScopedTimers>(false);
        expect_well_behaved_start_if::<ScopedTimers>(true);
        expect_well_behaved_start_if::<ScopedThreadTimers>(false);
        expect_well_behaved_start_if::<ScopedThreadTimers>(true);
    }

    #[test]
    fn move_construct_timer() {
        expect_well_behaved_move_constructor::<ScopedTimers>();
        expect_well_behaved_move_constructor::<ScopedThreadTimers>();
    }

    #[test]
    fn move_assign_timer() {
        expect_well_behaved_move_assignment::<ScopedTimers>();
        expect_well_behaved_move_assignment::<ScopedThreadTimers>();
    }
}
