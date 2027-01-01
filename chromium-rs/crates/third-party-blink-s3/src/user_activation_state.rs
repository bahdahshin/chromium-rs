// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/frame/user_activation_state.h`, with
//! `third_party/blink/common/frame/user_activation_state.cc`.
//!
//! `base::TimeTicks::Now()` is the [`Clock`] passed to each call, and the UMA
//! histograms are recorded in the [`Histograms`] passed in.

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_mojom::third_party::blink::public::mojom::frame::user_activation_notification_type::UserActivationNotificationType;

/// `kActivationLifespan`: 5 seconds. The MemorySanitizer build of C++ uses 60
/// seconds, which is not ported.
pub const ACTIVATION_LIFESPAN: TimeDelta = TimeDelta::from_secs(5);

/// `IsRestricted`: the notification types of extension messaging.
fn is_restricted(notification_type: UserActivationNotificationType) -> bool {
    matches!(
        notification_type,
        UserActivationNotificationType::kExtensionMessagingBothPrivileged
            | UserActivationNotificationType::kExtensionMessagingSenderPrivileged
            | UserActivationNotificationType::kExtensionMessagingReceiverPrivileged
            | UserActivationNotificationType::kExtensionMessagingNeitherPrivileged
    )
}

/// Histogram names, as in the C++.
const HISTOGRAM_STICKY: &str = "Event.UserActivation.TriggerForSticky";
const HISTOGRAM_TRANSIENT: &str = "Event.UserActivation.TriggerForTransient";
const HISTOGRAM_CONSUMING: &str = "Event.UserActivation.TriggerForConsuming";

/// `blink::UserActivationState`.
#[derive(Clone, Debug)]
pub struct UserActivationState {
    has_been_active: bool,
    transient_state_expiry_time: TimeTicks,
    last_activation_was_restricted: bool,
    transient_state_expiry_time_for_interaction: TimeTicks,
    first_notification_type: UserActivationNotificationType,
    last_notification_type: UserActivationNotificationType,
}

impl Default for UserActivationState {
    fn default() -> Self {
        Self::new()
    }
}

impl UserActivationState {
    /// The constructor of the C++ class.
    pub fn new() -> Self {
        Self {
            has_been_active: false,
            transient_state_expiry_time: TimeTicks::default(),
            last_activation_was_restricted: false,
            transient_state_expiry_time_for_interaction: TimeTicks::default(),
            first_notification_type: UserActivationNotificationType::kNone,
            last_notification_type: UserActivationNotificationType::kNone,
        }
    }

    /// `Activate`: sets the sticky state and the transient state until
    /// `now + kActivationLifespan`.
    ///
    /// # Panics
    ///
    /// If `notification_type` is `kNone` (the C++ `CHECK_NE`).
    pub fn activate(
        &mut self,
        clock: &dyn Clock,
        notification_type: UserActivationNotificationType,
    ) {
        self.has_been_active = true;
        self.last_activation_was_restricted = is_restricted(notification_type);
        self.activate_transient_state(clock);
        // Update states for UMA.
        assert_ne!(
            notification_type,
            UserActivationNotificationType::kNone,
            "Activate with kNone"
        );
        if self.first_notification_type == UserActivationNotificationType::kNone {
            self.first_notification_type = notification_type;
        }
        self.last_notification_type = notification_type;
        if notification_type == UserActivationNotificationType::kInteraction {
            self.transient_state_expiry_time_for_interaction = self.transient_state_expiry_time;
        }
    }

    /// `SetHasBeenActive`: used when the state is propagated across processes.
    pub fn set_has_been_active(&mut self) {
        self.has_been_active = true;
    }

    /// `Clear`.
    pub fn clear(&mut self) {
        self.has_been_active = false;
        self.last_activation_was_restricted = false;
        self.first_notification_type = UserActivationNotificationType::kNone;
        self.last_notification_type = UserActivationNotificationType::kNone;
        self.deactivate_transient_state();
    }

    /// `HasBeenActive`: the sticky state. Records the first type in UMA when it
    /// is set.
    pub fn has_been_active(&self, histograms: &Histograms) -> bool {
        if self.has_been_active {
            histograms.record(HISTOGRAM_STICKY, self.first_notification_type as i32 as i64);
            return true;
        }
        false
    }

    /// `IsActive`: the transient state. Records the effective type in UMA when
    /// it is set.
    pub fn is_active(&self, clock: &dyn Clock, histograms: &Histograms) -> bool {
        if self.is_active_internal(clock) {
            histograms.record(
                HISTOGRAM_TRANSIENT,
                self.effective_notification_type(clock) as i32 as i64,
            );
            return true;
        }
        false
    }

    /// `ConsumeIfActive`: clears the transient state when it is set.
    pub fn consume_if_active(&mut self, clock: &dyn Clock) -> bool {
        if !self.is_active_internal(clock) {
            return false;
        }
        self.deactivate_transient_state();
        true
    }

    /// `LastActivationWasRestricted`.
    pub fn last_activation_was_restricted(&self) -> bool {
        self.last_activation_was_restricted
    }

    /// `RecordPreconsumptionUma`: to be called before `consume_if_active`.
    pub fn record_preconsumption_uma(&self, clock: &dyn Clock, histograms: &Histograms) {
        if !self.is_active_internal(clock) {
            return;
        }
        histograms.record(
            HISTOGRAM_CONSUMING,
            self.effective_notification_type(clock) as i32 as i64,
        );
    }

    fn is_active_internal(&self, clock: &dyn Clock) -> bool {
        clock.now_ticks() <= self.transient_state_expiry_time
    }

    fn activate_transient_state(&mut self, clock: &dyn Clock) {
        self.transient_state_expiry_time = clock.now_ticks() + ACTIVATION_LIFESPAN;
    }

    fn deactivate_transient_state(&mut self) {
        self.transient_state_expiry_time = TimeTicks::default();
        self.transient_state_expiry_time_for_interaction = self.transient_state_expiry_time;
    }

    /// A synthetic activation within the expiry of a real interaction counts as
    /// an interaction, as the transient state must last that long.
    fn effective_notification_type(&self, clock: &dyn Clock) -> UserActivationNotificationType {
        if clock.now_ticks() <= self.transient_state_expiry_time_for_interaction {
            UserActivationNotificationType::kInteraction
        } else {
            self.last_notification_type
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    #[test]
    fn a_new_state_is_not_active() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let mut state = UserActivationState::new();
        assert!(!state.has_been_active(&histograms));
        assert!(!state.is_active(&clock, &histograms));
        assert!(!state.consume_if_active(&clock));
        assert!(histograms.samples(HISTOGRAM_STICKY).is_empty());
    }

    #[test]
    fn activation_is_transient_for_five_seconds() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let mut state = UserActivationState::new();
        state.activate(&clock, UserActivationNotificationType::kInteraction);
        assert!(state.has_been_active(&histograms));
        assert!(state.is_active(&clock, &histograms));
        clock.advance(TimeDelta::from_secs(6));
        assert!(state.has_been_active(&histograms));
        assert!(!state.is_active(&clock, &histograms));
    }

    #[test]
    fn consume_clears_the_transient_state_only() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let mut state = UserActivationState::new();
        state.activate(&clock, UserActivationNotificationType::kMedia);
        assert!(state.consume_if_active(&clock));
        assert!(!state.consume_if_active(&clock));
        assert!(!state.is_active(&clock, &histograms));
        assert!(state.has_been_active(&histograms));
    }

    #[test]
    fn clear_resets_everything() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let mut state = UserActivationState::new();
        state.activate(
            &clock,
            UserActivationNotificationType::kExtensionMessagingBothPrivileged,
        );
        assert!(state.last_activation_was_restricted());
        state.clear();
        assert!(!state.has_been_active(&histograms));
        assert!(!state.is_active(&clock, &histograms));
        assert!(!state.last_activation_was_restricted());
    }

    #[test]
    fn set_has_been_active_is_sticky_only() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let mut state = UserActivationState::new();
        state.set_has_been_active();
        assert!(state.has_been_active(&histograms));
        assert!(!state.is_active(&clock, &histograms));
        assert_eq!(histograms.samples(HISTOGRAM_STICKY), vec![0]);
    }

    #[test]
    fn first_type_is_recorded_for_sticky_and_last_for_transient() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let mut state = UserActivationState::new();
        state.activate(&clock, UserActivationNotificationType::kMedia);
        state.activate(&clock, UserActivationNotificationType::kPlugin);
        state.has_been_active(&histograms);
        state.is_active(&clock, &histograms);
        assert_eq!(
            histograms.samples(HISTOGRAM_STICKY),
            vec![UserActivationNotificationType::kMedia as i32 as i64]
        );
        assert_eq!(
            histograms.samples(HISTOGRAM_TRANSIENT),
            vec![UserActivationNotificationType::kPlugin as i32 as i64]
        );
    }

    #[test]
    fn synthetic_activation_inside_an_interaction_counts_as_interaction() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let mut state = UserActivationState::new();
        state.activate(&clock, UserActivationNotificationType::kInteraction);
        clock.advance(TimeDelta::from_secs(1));
        state.activate(&clock, UserActivationNotificationType::kMedia);
        state.is_active(&clock, &histograms);
        assert_eq!(
            histograms.samples(HISTOGRAM_TRANSIENT),
            vec![UserActivationNotificationType::kInteraction as i32 as i64]
        );
    }

    #[test]
    fn preconsumption_records_only_when_active() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let mut state = UserActivationState::new();
        state.record_preconsumption_uma(&clock, &histograms);
        assert!(histograms.samples(HISTOGRAM_CONSUMING).is_empty());
        state.activate(&clock, UserActivationNotificationType::kDevTools);
        state.record_preconsumption_uma(&clock, &histograms);
        assert_eq!(
            histograms.samples(HISTOGRAM_CONSUMING),
            vec![UserActivationNotificationType::kDevTools as i32 as i64]
        );
    }

    /// The clock of the C++ fixture: `Now()` moves 1 microsecond on each read of
    /// the ticks, and `AdvanceClock` moves it further. The expiry checks depend on
    /// that step, so [`chromium_base::time::TestClock`] is not used here.
    struct StepClock {
        ticks: std::cell::Cell<chromium_base::time::TimeTicks>,
    }

    impl StepClock {
        fn new() -> Self {
            Self {
                ticks: std::cell::Cell::new(
                    chromium_base::time::TimeTicks::default() + TimeDelta::from_days(1),
                ),
            }
        }

        fn advance(&self, delta: TimeDelta) {
            self.ticks.set(self.ticks.get() + delta);
        }
    }

    impl chromium_base::time::Clock for StepClock {
        fn now(&self) -> chromium_base::time::Time {
            chromium_base::time::Time::UNIX_EPOCH
        }

        fn now_ticks(&self) -> chromium_base::time::TimeTicks {
            let ticks = self.ticks.get() + TimeDelta::from_micros(1);
            self.ticks.set(ticks);
            ticks
        }
    }

    // Port of user_activation_state_unittest.cc, with the same inputs and
    // expected values.

    #[test]
    fn consumption_test() {
        let clock = StepClock::new();
        let histograms = Histograms::default();
        let mut user_activation_state = UserActivationState::new();

        // Initially both sticky and transient bits are unset, and consumption
        // attempts fail.
        assert!(!user_activation_state.has_been_active(&histograms));
        assert!(!user_activation_state.is_active(&clock, &histograms));
        assert!(!user_activation_state.consume_if_active(&clock));
        assert!(!user_activation_state.consume_if_active(&clock));

        user_activation_state.activate(&clock, UserActivationNotificationType::kTest);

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
        let clock = StepClock::new();
        let histograms = Histograms::default();
        let mut user_activation_state = UserActivationState::new();

        user_activation_state.activate(&clock, UserActivationNotificationType::kTest);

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
        let clock = StepClock::new();
        let histograms = Histograms::default();
        let mut user_activation_state = UserActivationState::new();

        user_activation_state.activate(&clock, UserActivationNotificationType::kTest);

        assert!(user_activation_state.has_been_active(&histograms));
        assert!(user_activation_state.is_active(&clock, &histograms));

        user_activation_state.clear();

        assert!(!user_activation_state.has_been_active(&histograms));
        assert!(!user_activation_state.is_active(&clock, &histograms));
    }

    #[test]
    fn consumption_plus_expiration_test() {
        let clock = StepClock::new();
        let mut user_activation_state = UserActivationState::new();

        // An activation is consumable before expiry.
        user_activation_state.activate(&clock, UserActivationNotificationType::kTest);
        clock.advance(TimeDelta::from_millis(900));
        assert!(user_activation_state.consume_if_active(&clock));

        // An activation is not consumable after expiry.
        user_activation_state.activate(&clock, UserActivationNotificationType::kTest);
        clock.advance(TimeDelta::from_secs(5));
        assert!(!user_activation_state.consume_if_active(&clock));

        // Consecutive activations within expiry is consumable only once.
        user_activation_state.activate(&clock, UserActivationNotificationType::kTest);
        clock.advance(TimeDelta::from_millis(900));
        user_activation_state.activate(&clock, UserActivationNotificationType::kTest);
        assert!(user_activation_state.consume_if_active(&clock));
        assert!(!user_activation_state.consume_if_active(&clock));

        // Non-consecutive activations within expiry is consumable separately.
        user_activation_state.activate(&clock, UserActivationNotificationType::kTest);
        assert!(user_activation_state.consume_if_active(&clock));
        clock.advance(TimeDelta::from_secs(900));
        user_activation_state.activate(&clock, UserActivationNotificationType::kTest);
        assert!(user_activation_state.consume_if_active(&clock));
    }
}
