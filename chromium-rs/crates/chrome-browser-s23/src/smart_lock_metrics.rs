// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Histograms of Smart Lock sign-in and unlock events.
//!
//! Port of `chrome/browser/ash/login/smart_lock/smart_lock_metrics.{h,cc}`.
//! The `UMA_HISTOGRAM_*` macros are replaced by a [`Histograms`] handle that
//! the caller passes in.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

const SIGNIN_HISTOGRAM: &str = "EasyUnlock.AuthEvent.SignIn";
const SIGNIN_DURATION_HISTOGRAM: &str = "EasyUnlock.AuthEvent.SignIn.Duration";
const UNLOCK_HISTOGRAM: &str = "EasyUnlock.AuthEvent.Unlock";
const UNLOCK_DURATION_HISTOGRAM: &str = "EasyUnlock.AuthEvent.Unlock.Duration";
const DID_USER_MANUALLY_UNLOCK_PHONE_HISTOGRAM: &str =
    "EasyUnlock.AuthEvent.DidUserManuallyUnlockPhone";

/// Number of entries of `SmartLockAuthEvent`, `SMART_LOCK_AUTH_EVENT_COUNT`.
pub const SMART_LOCK_AUTH_EVENT_COUNT: i64 = 23;

/// Why a Smart Lock authentication happened, or why a password was used.
///
/// The deprecated entries of the C++ enum are not in this list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum SmartLockAuthEvent {
    /// User is successfully authenticated using Smart Lock.
    SmartLockSuccess = 0,
    /// Smart Lock failed to authenticate the user.
    SmartLockFailure = 1,
    /// Password is used because Smart Lock service is not active.
    PasswordEntryServiceNotActive = 5,
    /// Password is used because Bluetooth is not on.
    PasswordEntryNoBluetooth = 6,
    /// Password is used because Smart Lock is connecting.
    PasswordEntryBluetoothConnecting = 7,
    /// Password is used because no eligible phones found.
    PasswordEntryNoPhone = 8,
    /// Password is used because phone could not be authenticated.
    PasswordEntryPhoneNotAuthenticated = 9,
    /// Password is used because phone is locked.
    PasswordEntryPhoneLocked = 10,
    /// Password is used because phone does not have lock screen.
    PasswordEntryPhoneNotLockable = 11,
    /// Password is used because phone is not close enough (roughly, at least
    /// 30 feet away).
    PasswordEntryRssiTooLow = 12,
    /// Password is used because user types in password. This is unlikely to
    /// happen though.
    PasswordEntryWithAuthenticatedPhone = 14,
    /// Password is used because there is no smartlock state handler. Most
    /// likely because Smart Lock is disabled, e.g. Bluetooth adapter not ready.
    PasswordEntryNoSmartlockStateHandler = 18,
    /// Password is used because the phone is (a) locked, and (b) not right next
    /// to the Chromebook.
    PasswordEntryPhoneLockedAndRssiTooLow = 19,
    /// Password is used because primary user was in background or user is
    /// secondary user.
    PasswordEntryPrimaryUserAbsent = 22,
}

impl SmartLockAuthEvent {
    /// The value that the enum has in the histogram.
    pub const fn value(self) -> i64 {
        self as i64
    }
}

/// Records whether the user unlocked the phone by hand.
pub fn record_smart_lock_did_user_manually_unlock_phone(histograms: &Histograms, did_unlock: bool) {
    histograms.record(
        DID_USER_MANUALLY_UNLOCK_PHONE_HISTOGRAM,
        i64::from(did_unlock),
    );
}

/// Records how long the sign-in took. Medium times are recorded in
/// milliseconds.
pub fn record_smart_lock_signin_duration(histograms: &Histograms, duration: TimeDelta) {
    histograms.record(SIGNIN_DURATION_HISTOGRAM, duration.in_millis());
}

/// Records a sign-in event.
///
/// # Panics
///
/// Never, for a value of [`SmartLockAuthEvent`]. The check of the C++ that the
/// value is below the count is kept as an assertion.
pub fn record_smart_lock_signin_event(histograms: &Histograms, event: SmartLockAuthEvent) {
    assert!(event.value() < SMART_LOCK_AUTH_EVENT_COUNT);
    histograms.record(SIGNIN_HISTOGRAM, event.value());
}

/// Records how long the screen unlock took. Medium times are recorded in
/// milliseconds.
pub fn record_smart_lock_screen_unlock_duration(histograms: &Histograms, duration: TimeDelta) {
    histograms.record(UNLOCK_DURATION_HISTOGRAM, duration.in_millis());
}

/// Records a screen unlock event.
///
/// # Panics
///
/// Never, for a value of [`SmartLockAuthEvent`]. The check of the C++ that the
/// value is below the count is kept as an assertion.
pub fn record_smart_lock_screen_unlock_event(histograms: &Histograms, event: SmartLockAuthEvent) {
    assert!(event.value() < SMART_LOCK_AUTH_EVENT_COUNT);
    histograms.record(UNLOCK_HISTOGRAM, event.value());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_boolean_unlock_phone() {
        let histograms = Histograms::default();
        record_smart_lock_did_user_manually_unlock_phone(&histograms, true);
        record_smart_lock_did_user_manually_unlock_phone(&histograms, false);
        assert_eq!(
            histograms.samples("EasyUnlock.AuthEvent.DidUserManuallyUnlockPhone"),
            vec![1, 0]
        );
    }

    #[test]
    fn records_durations_in_milliseconds() {
        let histograms = Histograms::default();
        record_smart_lock_signin_duration(&histograms, TimeDelta::from_millis(1500));
        record_smart_lock_screen_unlock_duration(&histograms, TimeDelta::from_secs(2));
        assert_eq!(
            histograms.samples("EasyUnlock.AuthEvent.SignIn.Duration"),
            vec![1500]
        );
        assert_eq!(
            histograms.samples("EasyUnlock.AuthEvent.Unlock.Duration"),
            vec![2000]
        );
    }

    #[test]
    fn records_events_by_value() {
        let histograms = Histograms::default();
        record_smart_lock_signin_event(&histograms, SmartLockAuthEvent::SmartLockSuccess);
        record_smart_lock_signin_event(
            &histograms,
            SmartLockAuthEvent::PasswordEntryPrimaryUserAbsent,
        );
        record_smart_lock_screen_unlock_event(&histograms, SmartLockAuthEvent::SmartLockFailure);
        assert_eq!(
            histograms.samples("EasyUnlock.AuthEvent.SignIn"),
            vec![0, 22]
        );
        assert_eq!(histograms.samples("EasyUnlock.AuthEvent.Unlock"), vec![1]);
    }

    #[test]
    fn count_is_after_the_last_entry() {
        assert_eq!(SMART_LOCK_AUTH_EVENT_COUNT, 23);
        assert_eq!(
            SmartLockAuthEvent::PasswordEntryPrimaryUserAbsent.value(),
            22
        );
    }
}
