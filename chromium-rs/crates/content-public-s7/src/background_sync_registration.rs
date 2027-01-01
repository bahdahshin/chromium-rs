// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/background_sync_registration.h` and `.cc`.

use chromium_base::time::Time;
use url_s3::origin::Origin;

use crate::stand_ins::{BackgroundSyncState, BackgroundSyncType, SyncRegistrationOptions};

/// `content::BackgroundSyncRegistration`: one Background Sync registration.
#[derive(Clone, Debug, PartialEq)]
pub struct BackgroundSyncRegistration {
    options: SyncRegistrationOptions,
    sync_state: BackgroundSyncState,
    num_attempts: i32,
    max_attempts: i32,
    delay_until: Time,
    origin: Origin,
    /// This member is not persisted to disk. It is false until the client has
    /// acknowledged that it has resolved its registration promise.
    resolved: bool,
}

impl Default for BackgroundSyncRegistration {
    fn default() -> Self {
        BackgroundSyncRegistration {
            options: SyncRegistrationOptions::default(),
            sync_state: BackgroundSyncState::Pending,
            num_attempts: 0,
            max_attempts: 0,
            delay_until: Time::default(),
            origin: Origin::default(),
            resolved: false,
        }
    }
}

impl BackgroundSyncRegistration {
    /// `BackgroundSyncRegistration::Equals`: compares the options.
    pub fn equals(&self, other: &BackgroundSyncRegistration) -> bool {
        self.options == other.options
    }

    /// `BackgroundSyncRegistration::IsFiring`.
    pub fn is_firing(&self) -> bool {
        match self.sync_state {
            BackgroundSyncState::Firing | BackgroundSyncState::ReregisteredWhileFiring => true,
            BackgroundSyncState::Pending => false,
        }
    }

    /// `BackgroundSyncRegistration::options() const`.
    pub fn options(&self) -> &SyncRegistrationOptions {
        &self.options
    }

    /// `BackgroundSyncRegistration::options()`: mutable access.
    pub fn options_mut(&mut self) -> &mut SyncRegistrationOptions {
        &mut self.options
    }

    /// `BackgroundSyncRegistration::sync_state`.
    pub fn sync_state(&self) -> BackgroundSyncState {
        self.sync_state
    }

    /// `BackgroundSyncRegistration::set_sync_state`.
    pub fn set_sync_state(&mut self, state: BackgroundSyncState) {
        self.sync_state = state;
    }

    /// `BackgroundSyncRegistration::num_attempts`.
    pub fn num_attempts(&self) -> i32 {
        self.num_attempts
    }

    /// `BackgroundSyncRegistration::set_num_attempts`.
    pub fn set_num_attempts(&mut self, num_attempts: i32) {
        self.num_attempts = num_attempts;
    }

    /// `BackgroundSyncRegistration::max_attempts`.
    pub fn max_attempts(&self) -> i32 {
        self.max_attempts
    }

    /// `BackgroundSyncRegistration::set_max_attempts`.
    pub fn set_max_attempts(&mut self, max_attempts: i32) {
        self.max_attempts = max_attempts;
    }

    /// `BackgroundSyncRegistration::delay_until`.
    pub fn delay_until(&self) -> Time {
        self.delay_until
    }

    /// `BackgroundSyncRegistration::set_delay_until`.
    pub fn set_delay_until(&mut self, delay_until: Time) {
        self.delay_until = delay_until;
    }

    /// `BackgroundSyncRegistration::resolved`. New registrations do not fire
    /// until `set_resolved` is called after the registration resolves.
    pub fn resolved(&self) -> bool {
        self.resolved
    }

    /// `BackgroundSyncRegistration::set_resolved`.
    pub fn set_resolved(&mut self) {
        self.resolved = true;
    }

    /// `BackgroundSyncRegistration::sync_type`: periodic or one-shot. A
    /// registration is periodic when its minimum interval is not negative.
    pub fn sync_type(&self) -> BackgroundSyncType {
        if self.options.min_interval >= 0 {
            BackgroundSyncType::Periodic
        } else {
            BackgroundSyncType::OneShot
        }
    }

    /// `BackgroundSyncRegistration::origin`.
    pub fn origin(&self) -> &Origin {
        &self.origin
    }

    /// `BackgroundSyncRegistration::set_origin`.
    pub fn set_origin(&mut self, origin: Origin) {
        self.origin = origin;
    }

    /// `BackgroundSyncRegistration::is_suspended`: a periodic registration
    /// whose delay is the maximum time is suspended.
    pub fn is_suspended(&self) -> bool {
        if self.sync_type() == BackgroundSyncType::OneShot {
            return false;
        }
        self.delay_until == Time::MAX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_registration_is_one_shot_and_pending() {
        let registration = BackgroundSyncRegistration::default();
        assert_eq!(registration.sync_state(), BackgroundSyncState::Pending);
        assert_eq!(registration.sync_type(), BackgroundSyncType::OneShot);
        assert!(!registration.is_firing());
        assert!(!registration.resolved());
        assert!(!registration.is_suspended());
    }

    #[test]
    fn firing_states_are_firing() {
        let mut registration = BackgroundSyncRegistration::default();
        registration.set_sync_state(BackgroundSyncState::Firing);
        assert!(registration.is_firing());
        registration.set_sync_state(BackgroundSyncState::ReregisteredWhileFiring);
        assert!(registration.is_firing());
        registration.set_sync_state(BackgroundSyncState::Pending);
        assert!(!registration.is_firing());
    }

    #[test]
    fn non_negative_interval_is_periodic_and_suspended_at_max_delay() {
        let mut registration = BackgroundSyncRegistration::default();
        registration.options_mut().min_interval = 0;
        assert_eq!(registration.sync_type(), BackgroundSyncType::Periodic);
        assert!(!registration.is_suspended());
        registration.set_delay_until(Time::MAX);
        assert!(registration.is_suspended());
    }

    #[test]
    fn one_shot_is_never_suspended() {
        let mut registration = BackgroundSyncRegistration::default();
        registration.set_delay_until(Time::MAX);
        assert!(!registration.is_suspended());
    }

    #[test]
    fn equals_compares_only_the_options() {
        let mut first = BackgroundSyncRegistration::default();
        let mut second = BackgroundSyncRegistration::default();
        first.options_mut().tag = "sync".to_string();
        second.options_mut().tag = "sync".to_string();
        second.set_num_attempts(5);
        assert!(first.equals(&second));
        second.options_mut().tag = "other".to_string();
        assert!(!first.equals(&second));
    }

    #[test]
    fn set_resolved_is_sticky() {
        let mut registration = BackgroundSyncRegistration::default();
        registration.set_resolved();
        assert!(registration.resolved());
    }
}
