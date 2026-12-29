// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/ode/on_device_encryption_metrics_reporter.h`
//! and `.cc`.
//!
//! The C++ `PrefService`, `signin::IdentityManager` and feature flag are the
//! calls of [`ReporterEnvironment`] (the prefs and the feature) and of
//! [`OdeIdentityManager`] (the sign-in state and its observers). The two
//! `OnDeviceEncryptionDataTypeSpecificMetricsReporter`s get the same
//! environment. The `ScopedObservation` of the identity manager is `identity`,
//! which holds the manager weakly, as the C++ code holds a raw pointer that
//! outlives the reporter.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::Time;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s1::common::password_manager_pref_names as prefs;
use components_password_manager_s10::ode_metrics_reporter::{
    DataType, OnDeviceEncryptionDataTypeSpecificMetricsReporter, OnDeviceEncryptionStateSource,
    ReporterEnvironment, NO_REPORTED_BUCKET,
};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// What the reporter needs to know about a primary account change. It is the
/// `PrimaryAccountChangeEvent::Type` for the `kSignin` consent level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimaryAccountChange {
    /// Another update of the same consent level, for example a sync change.
    None,
    /// The primary account was cleared.
    Cleared,
    /// A primary account was set.
    Set,
}

/// `signin::IdentityManager::Observer`, as the reporter uses it.
pub trait OdeIdentityObserver {
    /// `OnPrimaryAccountChanged()`.
    fn on_primary_account_changed(&self, event: PrimaryAccountChange);

    /// `OnIdentityManagerShutdown()`.
    fn on_identity_manager_shutdown(&self);
}

/// The parts of `signin::IdentityManager` that the reporter calls.
pub trait OdeIdentityManager {
    /// `HasPrimaryAccount(ConsentLevel::kSignin)`.
    fn has_primary_account_signin(&self) -> bool;

    /// `IdentityManagerObservation::Observe()`.
    fn add_observer(&self, observer: &Rc<dyn OdeIdentityObserver>);

    /// `IdentityManagerObservation::Reset()`.
    fn remove_observer(&self, observer: &Rc<dyn OdeIdentityObserver>);
}

/// `OnDeviceEncryptionMetricsReporter::RegisterProfilePrefs`.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_time_pref(
        prefs::ON_DEVICE_ENCRYPTION_STATE_PASSKEY_LAST_REPORTING_TIME,
        Time::default(),
        0,
    );
    registry.register_integer_pref(
        prefs::ON_DEVICE_ENCRYPTION_STATE_PASSKEY_LAST_REPORTED_BUCKET,
        NO_REPORTED_BUCKET,
        0,
    );
    registry.register_time_pref(
        prefs::ON_DEVICE_ENCRYPTION_STATE_PASSWORD_LAST_REPORTING_TIME,
        Time::default(),
        0,
    );
    registry.register_integer_pref(
        prefs::ON_DEVICE_ENCRYPTION_STATE_PASSWORD_LAST_REPORTED_BUCKET,
        NO_REPORTED_BUCKET,
        0,
    );
    registry.register_time_pref(
        prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME,
        Time::default(),
        0,
    );
    registry.register_time_pref(
        prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME,
        Time::default(),
        0,
    );
    registry.register_time_pref(
        prefs::ON_DEVICE_ENCRYPTION_PASSKEY_TIME_TO_UNLOCK_LAST_REPORTING_TIME,
        Time::default(),
        0,
    );
    registry.register_time_pref(
        prefs::ON_DEVICE_ENCRYPTION_PASSWORD_FIRST_UNLOCK_TIME,
        Time::default(),
        0,
    );
    registry.register_time_pref(
        prefs::ON_DEVICE_ENCRYPTION_PASSWORD_TIME_TO_UNLOCK_LAST_REPORTING_TIME,
        Time::default(),
        0,
    );
}

/// The identity manager that is observed, and the observer registered with it.
type IdentityObservation = (Weak<dyn OdeIdentityManager>, Rc<dyn OdeIdentityObserver>);

/// Forwards the identity manager's notifications to the reporter, which it
/// holds weakly.
struct IdentityObserverAdapter {
    reporter: Weak<OnDeviceEncryptionMetricsReporter>,
}

impl OdeIdentityObserver for IdentityObserverAdapter {
    fn on_primary_account_changed(&self, event: PrimaryAccountChange) {
        if let Some(reporter) = self.reporter.upgrade() {
            reporter.on_primary_account_changed(event);
        }
    }

    fn on_identity_manager_shutdown(&self) {
        if let Some(reporter) = self.reporter.upgrade() {
            reporter.on_identity_manager_shutdown();
        }
    }
}

/// Reports the on-device encryption state of passkeys and passwords, and the
/// time from sign-in to unlock.
pub struct OnDeviceEncryptionMetricsReporter {
    weak_self: Weak<OnDeviceEncryptionMetricsReporter>,
    env: Rc<dyn ReporterEnvironment>,
    passkey_reporter: OnDeviceEncryptionDataTypeSpecificMetricsReporter,
    password_reporter: OnDeviceEncryptionDataTypeSpecificMetricsReporter,
    /// The identity manager that is observed, if any.
    identity_observation: RefCell<Option<IdentityObservation>>,
}

impl OnDeviceEncryptionMetricsReporter {
    /// `OnDeviceEncryptionMetricsReporter(passkey_tracker, password_tracker,
    /// pref_service, identity_manager)`. `identity` is `None` when there is no
    /// identity manager. The time-to-unlock tracking runs only when the
    /// environment allows it and `identity` is set.
    pub fn new(
        passkey_tracker: Box<dyn OnDeviceEncryptionStateSource>,
        password_tracker: Box<dyn OnDeviceEncryptionStateSource>,
        env: Rc<dyn ReporterEnvironment>,
        identity: Option<&Rc<dyn OdeIdentityManager>>,
    ) -> Rc<Self> {
        let passkey_reporter = OnDeviceEncryptionDataTypeSpecificMetricsReporter::new(
            DataType::Passkeys,
            passkey_tracker,
            env.clone(),
        );
        let password_reporter = OnDeviceEncryptionDataTypeSpecificMetricsReporter::new(
            DataType::Passwords,
            password_tracker,
            env.clone(),
        );
        let reporter = Rc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            env,
            passkey_reporter,
            password_reporter,
            identity_observation: RefCell::new(None),
        });

        // Only track time-to-unlock state and observe the identity manager
        // when the killswitch allows it.
        if let Some(identity) = identity {
            if reporter.env.time_to_unlock_metrics_enabled() {
                // Clear any leftover time-to-unlock prefs on startup if the
                // profile is signed out, e.g. if a sign-out occurred before this
                // reporter started observing.
                if !identity.has_primary_account_signin() {
                    reporter.clear_all_time_to_unlock_data();
                }
                let observer: Rc<dyn OdeIdentityObserver> = Rc::new(IdentityObserverAdapter {
                    reporter: reporter.weak_self.clone(),
                });
                identity.add_observer(&observer);
                *reporter.identity_observation.borrow_mut() =
                    Some((Rc::downgrade(identity), observer));
            }
        }
        reporter
    }

    /// `Shutdown()`: stops observing the identity manager and shuts down both
    /// reporters.
    pub fn shutdown(&self) {
        self.reset_identity_observation();
        self.passkey_reporter.shutdown();
        self.password_reporter.shutdown();
    }

    /// `OnPrimaryAccountChanged()`.
    pub fn on_primary_account_changed(&self, event: PrimaryAccountChange) {
        match event {
            // Ignore non-`kSignin` updates (for example, sync consent changes
            // for the same account) so the current sign-in session's timestamps
            // remain intact.
            PrimaryAccountChange::None => {}
            PrimaryAccountChange::Cleared => self.clear_all_time_to_unlock_data(),
            PrimaryAccountChange::Set => {
                // Reset cached unlock/reporting state and record the new
                // sign-in timestamp.
                self.passkey_reporter.clear_cached_time_to_unlock_data();
                self.password_reporter.clear_cached_time_to_unlock_data();
                self.env.set_time_pref(
                    prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME,
                    self.env.now(),
                );
            }
        }
    }

    /// `OnIdentityManagerShutdown()`.
    pub fn on_identity_manager_shutdown(&self) {
        self.reset_identity_observation();
    }

    /// `ClearAllTimeToUnlockData()`.
    fn clear_all_time_to_unlock_data(&self) {
        self.env
            .clear_pref(prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME);
        self.passkey_reporter.clear_cached_time_to_unlock_data();
        self.password_reporter.clear_cached_time_to_unlock_data();
    }

    /// `identity_manager_observation_.Reset()`. The observer is removed from the
    /// identity manager if that still exists.
    fn reset_identity_observation(&self) {
        let observation = self.identity_observation.borrow_mut().take();
        if let Some((identity, observer)) = observation {
            if let Some(identity) = identity.upgrade() {
                identity.remove_observer(&observer);
            }
        }
    }
}

impl Drop for OnDeviceEncryptionMetricsReporter {
    /// The `ScopedObservation` stops observing when the reporter is destroyed.
    fn drop(&mut self) {
        self.reset_identity_observation();
    }
}

impl KeyedService for OnDeviceEncryptionMetricsReporter {
    fn shutdown(&mut self) {
        OnDeviceEncryptionMetricsReporter::shutdown(self);
    }
}

#[cfg(test)]
mod tests;
