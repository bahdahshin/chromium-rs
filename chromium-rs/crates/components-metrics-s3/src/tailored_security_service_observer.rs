// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/safe_browsing/core/browser/tailored_security_service/
//! tailored_security_service_observer.h`.

use chromium_base::time::Time;

/// Observes the tailored security bit and handles notification calls. The
/// methods that the C++ leaves empty have empty default bodies here.
pub trait TailoredSecurityServiceObserver {
    /// Called when the tailored security bit changed to `enabled`, with the
    /// last time it was changed (not including the current update).
    fn on_tailored_security_bit_changed(&mut self, _enabled: bool, _previous_update: Time) {}

    /// Called when a sync notification message needs to be shown.
    fn on_sync_notification_message_request(&mut self, _is_enabled: bool) {}

    /// Called when the service is being destroyed.
    fn on_tailored_security_service_destroyed(&mut self) {}
}
