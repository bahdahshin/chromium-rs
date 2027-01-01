// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gl/sync_control_vsync_provider.{h,cc}`, for Linux and ChromeOS.
//!
//! The C++ class is abstract. Its subclass gets the sync values of the
//! display (`GLX_OML_sync_control`) and its MSC rate, which are the pure
//! virtual functions. Here they are the trait [`SyncControlSource`], and the
//! class is generic over it.
//!
//! The C++ reads `CLOCK_REALTIME` and `TimeTicks::Now()` directly. Here they
//! come from a [`Clock`], so that tests can set the time. The real time is
//! `Clock::now()`, and the monotonic time is `Clock::now_ticks()`.
//!
//! The values of the sync source come from the driver. Arithmetic on them
//! saturates or wraps, where the C++ could overflow, so that bad values give
//! a result and do not panic.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use ui_gfx_s1::vsync_provider::{UpdateVSyncCallback, VSyncProvider};

/// `base::Time::kMicrosecondsPerSecond`.
const MICROSECONDS_PER_SECOND: i64 = 1_000_000;
/// `kMinVsyncIntervalUs`: 400 Hz.
const MIN_VSYNC_INTERVAL_US: i64 = MICROSECONDS_PER_SECOND / 400;
/// `kMaxVsyncIntervalUs`: 10 Hz.
const MAX_VSYNC_INTERVAL_US: i64 = MICROSECONDS_PER_SECOND / 10;
/// `kRelativeIntervalDifferenceThreshold`.
const RELATIVE_INTERVAL_DIFFERENCE_THRESHOLD: f64 = 0.05;

/// The sync values of a display, the pure virtual `GetSyncValues` and
/// `GetMscRate` of the C++ class.
pub trait SyncControlSource {
    /// `GetSyncValues`: the system time in microseconds, the media stream
    /// counter and the swap buffer counter. `None` if the values are not
    /// available.
    fn get_sync_values(&self) -> Option<(i64, i64, i64)>;

    /// `GetMscRate`: the numerator and denominator of the MSC rate. `None` if
    /// it is not available.
    fn get_msc_rate(&self) -> Option<(i32, i32)>;

    /// `IsHWClock()`: true if the timebase comes from the hardware. The C++
    /// class leaves it pure virtual, so the subclass gives it.
    fn is_hw_clock(&self) -> bool;
}

/// The state that `GetVSyncParametersIfAvailable` keeps between calls.
struct State {
    last_timebase: TimeTicks,
    last_media_stream_counter: i64,
    last_good_interval: TimeDelta,
    last_computed_intervals: VecDeque<TimeDelta>,
}

/// `SyncControlVSyncProvider`.
pub struct SyncControlVSyncProvider<S: SyncControlSource> {
    source: S,
    clock: Rc<dyn Clock>,
    interval_provider: Option<Box<dyn VSyncProvider>>,
    state: RefCell<State>,
}

impl<S: SyncControlSource> SyncControlVSyncProvider<S> {
    /// `SyncControlVSyncProvider(interval_provider)`. The interval provider is
    /// the output that shows the window, if there is one.
    pub fn new(
        source: S,
        clock: Rc<dyn Clock>,
        interval_provider: Option<Box<dyn VSyncProvider>>,
    ) -> Self {
        Self {
            source,
            clock,
            interval_provider,
            state: RefCell::new(State {
                last_timebase: TimeTicks::default(),
                last_media_stream_counter: 0,
                // The interval before any sample: 60 Hz.
                last_good_interval: TimeDelta::from_micros(MICROSECONDS_PER_SECOND / 60),
                last_computed_intervals: VecDeque::new(),
            }),
        }
    }

    /// `IsSupported()`: true on Linux and ChromeOS, where this port is built.
    pub fn is_supported() -> bool {
        true
    }
}

/// The microseconds since the Unix epoch of a wall clock time. The C++ gets
/// it from `clock_gettime(CLOCK_REALTIME)`.
fn unix_time_micros(now: chromium_base::time::Time) -> i64 {
    now.since_origin().in_micros()
        - chromium_base::time::Time::UNIX_EPOCH
            .since_origin()
            .in_micros()
}

impl<S: SyncControlSource> VSyncProvider for SyncControlVSyncProvider<S> {
    fn get_vsync_parameters(&self, callback: UpdateVSyncCallback) {
        let mut timebase = TimeTicks::default();
        let mut interval = TimeDelta::ZERO;
        if self.get_vsync_parameters_if_available(&mut timebase, &mut interval) {
            callback(timebase, interval);
        }
    }

    fn get_vsync_parameters_if_available(
        &self,
        timebase_out: &mut TimeTicks,
        interval_out: &mut TimeDelta,
    ) -> bool {
        let Some((mut system_time, mut media_stream_counter, _swap_buffer_counter)) =
            self.source.get_sync_values()
        else {
            return false;
        };

        if media_stream_counter == 0 {
            return false;
        }

        let real_time = unix_time_micros(self.clock.now());
        let monotonic_time = self.clock.now_ticks().since_origin().in_micros();

        let time_conversion_needed = system_time.wrapping_sub(real_time).unsigned_abs()
            < system_time.wrapping_sub(monotonic_time).unsigned_abs();
        if time_conversion_needed {
            system_time = system_time.saturating_add(monotonic_time.saturating_sub(real_time));
        }

        let interval_in_microseconds = self.state.borrow().last_good_interval.in_micros();
        if system_time > monotonic_time.saturating_add(interval_in_microseconds) {
            return false;
        }
        if system_time > monotonic_time {
            system_time = system_time.saturating_sub(interval_in_microseconds);
            media_stream_counter = media_stream_counter.saturating_sub(1);
        }
        if monotonic_time.saturating_sub(system_time) > MICROSECONDS_PER_SECOND {
            return false;
        }

        let timebase = TimeTicks::from_origin(TimeDelta::from_micros(system_time));

        // The caller's providers are called without the state borrowed.
        let mut unused_timebase = TimeTicks::default();
        let mut provided_interval = TimeDelta::ZERO;
        let provided = match &self.interval_provider {
            Some(provider) => {
                provider
                    .get_vsync_parameters_if_available(&mut unused_timebase, &mut provided_interval)
                    && provided_interval.in_micros() > 0
            }
            None => false,
        };
        let msc_rate = if provided {
            None
        } else {
            self.source
                .get_msc_rate()
                .filter(|(numerator, _)| *numerator != 0)
        };

        let mut state = self.state.borrow_mut();
        while state.last_computed_intervals.len() > 1 {
            state.last_computed_intervals.pop_front();
        }

        if provided {
            state.last_computed_intervals.push_back(provided_interval);
        } else if let Some((numerator, denominator)) = msc_rate {
            // `base::Seconds(denominator) / numerator`.
            let micros = i64::from(denominator) * MICROSECONDS_PER_SECOND / i64::from(numerator);
            state
                .last_computed_intervals
                .push_back(TimeDelta::from_micros(micros));
        } else if !state.last_timebase.is_null() {
            let timebase_diff = timebase - state.last_timebase;
            let counter_diff = media_stream_counter.saturating_sub(state.last_media_stream_counter);
            if counter_diff > 0 && timebase > state.last_timebase {
                state
                    .last_computed_intervals
                    .push_back(TimeDelta::from_micros(
                        timebase_diff.in_micros() / counter_diff,
                    ));
            }
        }

        if state.last_computed_intervals.len() == 2 {
            if let (Some(&old_interval), Some(&new_interval)) = (
                state.last_computed_intervals.front(),
                state.last_computed_intervals.back(),
            ) {
                let new_ms = new_interval.in_micros() as f64 / 1000.0;
                let old_ms = old_interval.in_micros() as f64 / 1000.0;
                let relative_change = (old_ms - new_ms).abs() / new_ms;
                if relative_change < RELATIVE_INTERVAL_DIFFERENCE_THRESHOLD {
                    // A bogus interval is not kept. The C++ logs it, and the
                    // log is not ported.
                    if (MIN_VSYNC_INTERVAL_US..=MAX_VSYNC_INTERVAL_US)
                        .contains(&new_interval.in_micros())
                    {
                        state.last_good_interval = new_interval;
                    }
                }
            }
        }

        state.last_timebase = timebase;
        state.last_media_stream_counter = media_stream_counter;
        *timebase_out = timebase;
        *interval_out = state.last_good_interval;
        true
    }

    fn support_get_vsync_parameters_if_available(&self) -> bool {
        true
    }

    fn is_hw_clock(&self) -> bool {
        self.source.is_hw_clock()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use std::cell::Cell;

    const MSC_RATE: i32 = 60;
    /// `kWindowInterval`: one second divided by 144.
    const WINDOW_INTERVAL: TimeDelta = TimeDelta::from_micros(1_000_000 / 144);

    // An output with a fixed interval, and no sync values.
    struct FixedIntervalVSyncProvider {
        interval: TimeDelta,
    }

    impl VSyncProvider for FixedIntervalVSyncProvider {
        fn get_vsync_parameters(&self, _callback: UpdateVSyncCallback) {}

        fn get_vsync_parameters_if_available(
            &self,
            _timebase: &mut TimeTicks,
            interval: &mut TimeDelta,
        ) -> bool {
            *interval = self.interval;
            true
        }

        fn support_get_vsync_parameters_if_available(&self) -> bool {
            true
        }

        fn is_hw_clock(&self) -> bool {
            false
        }
    }

    // Reports a vblank that just happened and an MSC rate of `MSC_RATE`, like
    // glXGetMscRateOML does for the primary output of the X screen.
    struct FakeSource {
        clock: TestClock,
        msc: Cell<i64>,
    }

    impl SyncControlSource for FakeSource {
        fn get_sync_values(&self) -> Option<(i64, i64, i64)> {
            let system_time = self.clock.now_ticks().since_origin().in_micros();
            self.msc.set(self.msc.get() + 1);
            Some((system_time, self.msc.get(), 0))
        }

        fn get_msc_rate(&self) -> Option<(i32, i32)> {
            Some((MSC_RATE, 1))
        }

        fn is_hw_clock(&self) -> bool {
            true
        }
    }

    fn fake_provider(
        clock: &TestClock,
        interval_provider: Option<Box<dyn VSyncProvider>>,
    ) -> SyncControlVSyncProvider<FakeSource> {
        let source = FakeSource {
            clock: clock.clone(),
            msc: Cell::new(0),
        };
        SyncControlVSyncProvider::new(source, Rc::new(clock.clone()), interval_provider)
    }

    // Two samples are needed before a computed interval is accepted.
    fn get_interval(provider: &dyn VSyncProvider) -> TimeDelta {
        let mut timebase = TimeTicks::default();
        let mut interval = TimeDelta::ZERO;
        for _ in 0..2 {
            assert!(provider.get_vsync_parameters_if_available(&mut timebase, &mut interval));
        }
        interval
    }

    #[test]
    fn uses_msc_rate() {
        let clock = TestClock::default();
        let provider = fake_provider(&clock, None);
        assert_eq!(
            get_interval(&provider),
            TimeDelta::from_micros(1_000_000 / i64::from(MSC_RATE))
        );
    }

    // The interval of the output that shows the window takes precedence over
    // the MSC rate, which may belong to another output.
    #[test]
    fn prefers_interval_provider() {
        let clock = TestClock::default();
        let provider = fake_provider(
            &clock,
            Some(Box::new(FixedIntervalVSyncProvider {
                interval: WINDOW_INTERVAL,
            })),
        );
        assert_eq!(get_interval(&provider), WINDOW_INTERVAL);
    }
}
