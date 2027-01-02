// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/renderer_host/transient_allow_popup.{h,cc}`.
//!
//! The C++ reads `base::TimeTicks::Now()` itself. Here the caller passes the
//! current monotonic time as `now`.

use chromium_base::time::{TimeDelta, TimeTicks};

/// `TransientAllowPopup::kActivationLifespan`, which is `base::Seconds(5)`.
pub const ACTIVATION_LIFESPAN: TimeDelta = TimeDelta::from_secs(5);

/// Manages a transient affordance for a frame to open a popup window.
///
/// Sites with Window Management permission may open a popup on another screen
/// after requesting fullscreen on a specific screen of a multi-screen device.
/// This enables multi-screen content experiences from a single user gesture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TransientAllowPopup {
    transient_state_expiry_time: TimeTicks,
}

impl TransientAllowPopup {
    /// Activates the transient state, which lasts `ACTIVATION_LIFESPAN` from `now`.
    pub fn activate(&mut self, now: TimeTicks) {
        self.transient_state_expiry_time = now + ACTIVATION_LIFESPAN;
    }

    /// Deactivates the transient state.
    pub fn deactivate(&mut self) {
        self.transient_state_expiry_time = TimeTicks::default();
    }

    /// Returns the transient state at `now`: true if this object was recently
    /// activated. The state is still active at the exact expiry time.
    pub fn is_active(&self, now: TimeTicks) -> bool {
        now <= self.transient_state_expiry_time
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Port of TransientAllowPopupTest.Basic. The C++ uses a mock-time task
    // environment; here the time is passed in directly.
    #[test]
    fn basic() {
        let start = TimeTicks::default() + TimeDelta::from_secs(3600);

        // By default, the object is not active.
        let mut transient_allow_popup = TransientAllowPopup::default();
        assert!(!transient_allow_popup.is_active(start));

        // Activation works as expected.
        transient_allow_popup.activate(start);
        assert!(transient_allow_popup.is_active(start));

        // Test the activation state immediately before expiration.
        let epsilon = TimeDelta::from_millis(10);
        let before_expiry = start + (ACTIVATION_LIFESPAN - epsilon);
        assert!(transient_allow_popup.is_active(before_expiry));

        // Test the activation state immediately after expiration.
        let after_expiry = before_expiry + epsilon + epsilon;
        assert!(!transient_allow_popup.is_active(after_expiry));

        // Repeated activation works as expected.
        transient_allow_popup.activate(after_expiry);
        assert!(transient_allow_popup.is_active(after_expiry));

        // Deactivation works as expected.
        transient_allow_popup.deactivate();
        assert!(!transient_allow_popup.is_active(after_expiry));
    }
}
