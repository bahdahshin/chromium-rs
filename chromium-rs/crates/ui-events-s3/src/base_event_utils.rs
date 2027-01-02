// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/base_event_utils.h` and `.cc`: event ids, modifiers and
//! timestamps.
//!
//! The C++ keeps the event clock and the id counter in process-wide globals.
//! The clock of this port is per thread, because it is held in an `Rc`. The id
//! counter is process-wide.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use ui_events_s1::event_constants::{EventFlags, EF_ALTGR_DOWN, EF_ALT_DOWN, EF_COMMAND_DOWN};

/// The system key modifiers of the ChromeOS build.
pub const SYSTEM_KEY_MODIFIER_MASK_CHROMEOS: EventFlags = EF_ALT_DOWN | EF_COMMAND_DOWN;

/// The system key modifiers of the Apple build. Not used on Linux.
pub const SYSTEM_KEY_MODIFIER_MASK_APPLE: EventFlags = EF_COMMAND_DOWN;

/// The system key modifiers of the other builds, which include Linux.
pub const SYSTEM_KEY_MODIFIER_MASK_LINUX: EventFlags = EF_ALT_DOWN;

static NEXT_EVENT_ID: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static TICK_CLOCK: RefCell<Option<Rc<dyn Clock>>> = const { RefCell::new(None) };
}

static PROCESS_START: OnceLock<Instant> = OnceLock::new();

/// The monotonic time since the process started, as `base::TimeTicks::Now()`
/// gives it. The origin differs from the C++ origin.
fn system_ticks_now() -> TimeTicks {
    let start = PROCESS_START.get_or_init(Instant::now);
    let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_micros(micros))
}

/// `ui::GetNextEventId()`. Skips 0, which means "no event", also when the
/// counter wraps around.
pub fn get_next_event_id() -> u32 {
    let mut id = NEXT_EVENT_ID.fetch_add(1, Ordering::Relaxed);
    if id == 0 {
        id = NEXT_EVENT_ID.fetch_add(1, Ordering::Relaxed);
    }
    id
}

/// `ui::IsSystemKeyModifier(flags)` with the Linux system key modifiers.
pub fn is_system_key_modifier(flags: EventFlags) -> bool {
    is_system_key_modifier_with_mask(SYSTEM_KEY_MODIFIER_MASK_LINUX, flags)
}

/// `IsSystemKeyModifier` for a given mask of system key modifiers. AltGr
/// never counts as a system key modifier, because it types other characters.
pub fn is_system_key_modifier_with_mask(mask: EventFlags, flags: EventFlags) -> bool {
    (mask & flags) != 0 && (EF_ALTGR_DOWN & flags) == 0
}

/// `ui::EventTimeForNow()`: the time of the tick clock set for testing, or
/// the system time.
pub fn event_time_for_now() -> TimeTicks {
    TICK_CLOCK.with(|clock| match clock.borrow().as_ref() {
        Some(clock) => clock.now_ticks(),
        None => system_ticks_now(),
    })
}

/// `ui::SetEventTickClockForTesting()`. The C++ keeps a pointer that the caller
/// owns. This port keeps a share of the clock instead. `None` restores the
/// system time.
pub fn set_event_tick_clock_for_testing(tick_clock: Option<Rc<dyn Clock>>) {
    TICK_CLOCK.with(|clock| *clock.borrow_mut() = tick_clock);
}

/// `ui::EventTimeStampToSeconds()`.
pub fn event_time_stamp_to_seconds(time_stamp: TimeTicks) -> f64 {
    (time_stamp - TimeTicks::default()).in_secs_f64()
}

/// `ui::EventTimeStampFromSeconds()`.
pub fn event_time_stamp_from_seconds(time_stamp_seconds: f64) -> TimeTicks {
    TimeTicks::default() + TimeDelta::from_secs_f64(time_stamp_seconds)
}

/// `ui::IsValidTimebase()`: false if the timestamp is not in the minute before
/// `now`.
pub fn is_valid_timebase(now: TimeTicks, timestamp: TimeTicks) -> bool {
    let delta = (now - timestamp).in_millis();
    (0..=60 * 1000).contains(&delta)
}

/// `ui::ValidateEventTimeClock()`: replaces a bogus timestamp with the current
/// time.
pub fn validate_event_time_clock(timestamp: &mut TimeTicks) {
    let now = event_time_for_now();
    if !is_valid_timebase(now, *timestamp) {
        *timestamp = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    #[test]
    fn event_ids_skip_zero_and_increase() {
        let first = get_next_event_id();
        let second = get_next_event_id();
        assert_ne!(first, 0);
        assert_ne!(second, 0);
        assert!(second > first);
    }

    #[test]
    fn system_key_modifiers_exclude_altgr() {
        assert!(is_system_key_modifier(EF_ALT_DOWN));
        assert!(!is_system_key_modifier(EF_COMMAND_DOWN));
        assert!(!is_system_key_modifier(EF_ALT_DOWN | EF_ALTGR_DOWN));
        assert!(is_system_key_modifier_with_mask(
            SYSTEM_KEY_MODIFIER_MASK_CHROMEOS,
            EF_COMMAND_DOWN
        ));
    }

    #[test]
    fn tick_clock_for_testing_is_used_and_cleared() {
        let clock = TestClock::default();
        clock.advance(TimeDelta::from_secs(5));
        set_event_tick_clock_for_testing(Some(Rc::new(clock.clone())));
        assert_eq!(event_time_for_now(), clock.now_ticks());
        set_event_tick_clock_for_testing(None);
    }

    #[test]
    fn seconds_round_trip() {
        let ticks = event_time_stamp_from_seconds(2.5);
        assert_eq!(event_time_stamp_to_seconds(ticks), 2.5);
    }

    #[test]
    fn timebase_window_is_one_minute() {
        let now = TimeTicks::default() + TimeDelta::from_secs(120);
        let recent = now - TimeDelta::from_secs(59);
        let old = now - TimeDelta::from_secs(61);
        assert!(is_valid_timebase(now, recent));
        assert!(!is_valid_timebase(now, old));
        assert!(!is_valid_timebase(now, now + TimeDelta::from_millis(1)));
    }
}
