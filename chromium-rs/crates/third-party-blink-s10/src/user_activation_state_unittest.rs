// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/frame/user_activation_state_unittest.cc`.
//!
//! The C++ test overrides the time clock with a static clock that moves 1
//! microsecond on each read. [`StepClock`] does the same, for each test.
//! The tests drive `UserActivationState` of `third-party-blink-s3`.

use std::cell::Cell;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_mojom::third_party::blink::public::mojom::frame::user_activation_notification_type::UserActivationNotificationType;
use third_party_blink_s3::user_activation_state::UserActivationState;

/// `UserActivationStateTest::Now()` and `AdvanceClock()`: every read moves the
/// clock forward by one microsecond.
#[derive(Default)]
struct StepClock {
    now_ticks: Cell<TimeTicks>,
}

impl StepClock {
    fn advance(&self, time_delta: TimeDelta) {
        self.now_ticks.set(self.now_ticks.get() + time_delta);
    }
}

impl Clock for StepClock {
    fn now(&self) -> Time {
        Time::default()
    }

    fn now_ticks(&self) -> TimeTicks {
        let next = self.now_ticks.get() + TimeDelta::from_micros(1);
        self.now_ticks.set(next);
        next
    }
}

const TEST: UserActivationNotificationType = UserActivationNotificationType::kTest;

#[test]
fn consumption_test() {
    let clock = StepClock::default();
    let histograms = Histograms::default();
    let mut user_activation_state = UserActivationState::new();

    // Initially both sticky and transient bits are unset, and consumption
    // attempts fail.
    assert!(!user_activation_state.has_been_active(&histograms));
    assert!(!user_activation_state.is_active(&clock, &histograms));
    assert!(!user_activation_state.consume_if_active(&clock));
    assert!(!user_activation_state.consume_if_active(&clock));

    user_activation_state.activate(&clock, TEST);

    // After activation, both sticky and transient bits are set, and consumption
    // attempt succeeds once.
    assert!(user_activation_state.has_been_active(&histograms));
    assert!(user_activation_state.is_active(&clock, &histograms));
    assert!(user_activation_state.consume_if_active(&clock));
    assert!(!user_activation_state.consume_if_active(&clock));

    // After successful consumption, only the transient bit gets reset, and
    // further consumption attempts fail.
    assert!(user_activation_state.has_been_active(&histograms));
    assert!(!user_activation_state.is_active(&clock, &histograms));
    assert!(!user_activation_state.consume_if_active(&clock));
    assert!(!user_activation_state.consume_if_active(&clock));
}

#[test]
fn expiration_test() {
    let clock = StepClock::default();
    let histograms = Histograms::default();
    let mut user_activation_state = UserActivationState::new();

    user_activation_state.activate(&clock, TEST);

    // Right before activation expiry, both bits remain set.
    clock.advance(TimeDelta::from_millis(4995));
    assert!(user_activation_state.has_been_active(&histograms));
    assert!(user_activation_state.is_active(&clock, &histograms));

    // Right after activation expiry, only the transient bit gets reset.
    clock.advance(TimeDelta::from_millis(10));
    assert!(user_activation_state.has_been_active(&histograms));
    assert!(!user_activation_state.is_active(&clock, &histograms));
}

#[test]
fn clearing_test() {
    let clock = StepClock::default();
    let histograms = Histograms::default();
    let mut user_activation_state = UserActivationState::new();

    user_activation_state.activate(&clock, TEST);
    assert!(user_activation_state.has_been_active(&histograms));
    assert!(user_activation_state.is_active(&clock, &histograms));

    user_activation_state.clear();
    assert!(!user_activation_state.has_been_active(&histograms));
    assert!(!user_activation_state.is_active(&clock, &histograms));
}

#[test]
fn consumption_plus_expiration_test() {
    let clock = StepClock::default();
    let mut user_activation_state = UserActivationState::new();

    // An activation is consumable before expiry.
    user_activation_state.activate(&clock, TEST);
    clock.advance(TimeDelta::from_millis(900));
    assert!(user_activation_state.consume_if_active(&clock));

    // An activation is not consumable after expiry.
    user_activation_state.activate(&clock, TEST);
    clock.advance(TimeDelta::from_secs(5));
    assert!(!user_activation_state.consume_if_active(&clock));

    // Consecutive activations within expiry is consumable only once.
    user_activation_state.activate(&clock, TEST);
    clock.advance(TimeDelta::from_millis(900));
    user_activation_state.activate(&clock, TEST);
    assert!(user_activation_state.consume_if_active(&clock));
    assert!(!user_activation_state.consume_if_active(&clock));

    // Non-consecutive activations within expiry is consumable separately.
    user_activation_state.activate(&clock, TEST);
    assert!(user_activation_state.consume_if_active(&clock));
    clock.advance(TimeDelta::from_secs(900));
    user_activation_state.activate(&clock, TEST);
    assert!(user_activation_state.consume_if_active(&clock));
}
