// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/renderer_host/transient_focus_source_user_activation.{h,cc}`.
//!
//! The C++ reads `base::TimeTicks::Now()` itself. Here the caller passes the
//! current monotonic time as `now`.
//!
//! The lifespan is `blink::kActivationLifespan` of the non-MemorySanitizer
//! build, which is five seconds.

use chromium_base::time::{TimeDelta, TimeTicks};

/// `blink::kActivationLifespan` for builds without MemorySanitizer: `base::Seconds(5)`.
pub const ACTIVATION_LIFESPAN: TimeDelta = TimeDelta::from_secs(5);

/// Tracks whether the frame that initiates a focus call has user activation.
///
/// This verifies the validity of focus crossing a fenced frame boundary. When
/// activated, the transient state lasts as long as a transient user activation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TransientFocusSourceUserActivation {
    transient_state_expiry_time: TimeTicks,
}

impl TransientFocusSourceUserActivation {
    /// Activates the transient state, which lasts `ACTIVATION_LIFESPAN` from `now`.
    pub fn activate(&mut self, now: TimeTicks) {
        self.transient_state_expiry_time = now + ACTIVATION_LIFESPAN;
    }

    /// Deactivates the transient state.
    pub fn deactivate(&mut self) {
        self.transient_state_expiry_time = TimeTicks::default();
    }

    /// Returns the transient state at `now`: true if this object was recently
    /// activated. The state is no longer active at the exact expiry time.
    pub fn is_active(&self, now: TimeTicks) -> bool {
        now < self.transient_state_expiry_time
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // No unit test exists for this class in the C++ tree. These tests check
    // the behaviour that the C++ code defines.
    #[test]
    fn default_is_inactive() {
        let now = TimeTicks::default() + TimeDelta::from_secs(3600);
        assert!(!TransientFocusSourceUserActivation::default().is_active(now));
    }

    #[test]
    fn activate_then_expire_is_strict() {
        let start = TimeTicks::default() + TimeDelta::from_secs(3600);
        let mut state = TransientFocusSourceUserActivation::default();
        state.activate(start);
        assert!(state.is_active(start));
        assert!(state.is_active(start + (ACTIVATION_LIFESPAN - TimeDelta::from_millis(1))));
        // At exactly the expiry time the state is no longer active.
        assert!(!state.is_active(start + ACTIVATION_LIFESPAN));
    }

    #[test]
    fn deactivate_clears_state() {
        let start = TimeTicks::default() + TimeDelta::from_secs(3600);
        let mut state = TransientFocusSourceUserActivation::default();
        state.activate(start);
        state.deactivate();
        assert!(!state.is_active(start));
    }
}
