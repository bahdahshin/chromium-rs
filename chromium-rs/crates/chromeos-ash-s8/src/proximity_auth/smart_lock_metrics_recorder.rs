// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/proximity_auth/smart_lock_metrics_recorder.h`
//! and `.cc`.
//!
//! The enum values are recorded in histograms. The numbers that the C++ enums do
//! not have are not in the Rust enums either.

use crate::uma::{uma_histogram_boolean, uma_histogram_enumeration};

/// Why a Smart Lock authentication attempt failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmartLockAuthResultFailureReason {
    UnlockNotAllowed = 0,
    EmptyUserAccount = 2,
    InvalidAccoundId = 3,
    AuthAttemptCannotStart = 4,
    NoPendingOrActiveHost = 5,
    AuthenticatedChannelDropped = 6,
    FailedToSendUnlockRequest = 7,
    FailedtoNotifyHostDeviceThatSmartLockWasUsed = 9,
    AuthAttemptTimedOut = 10,
    UnlockEventSentButNotAttemptingAuth = 11,
    UnlockRequestSentButNotAttemptingAuth = 12,
}

impl SmartLockAuthResultFailureReason {
    pub const MAX_VALUE: Self = Self::UnlockRequestSentButNotAttemptingAuth;
}

/// The choice of the authentication method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmartLockAuthMethodChoice {
    SmartLock = 0,
    Other = 1,
}

impl SmartLockAuthMethodChoice {
    pub const MAX_VALUE: Self = Self::Other;
}

/// The state of the password when the auth method was chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmartLockAuthEventPasswordState {
    UnknownState = 0,
    ServiceNotActive = 4,
    NoBluetooth = 5,
    BluetoothConnecting = 6,
    CouldNotConnectToPhone = 7,
    NotAuthenticated = 8,
    PhoneLocked = 9,
    RssiTooLow = 10,
    AuthenticatedPhone = 11,
    PhoneLockedAndRssiTooLow = 15,
    PhoneNotLockable = 18,
    PrimaryUserAbsent = 19,
}

impl SmartLockAuthEventPasswordState {
    pub const MAX_VALUE: Self = Self::PrimaryUserAbsent;
}

/// Records the Smart Lock metrics. The C++ class has only static functions.
#[derive(Clone, Copy, Debug, Default)]
pub struct SmartLockMetricsRecorder;

impl SmartLockMetricsRecorder {
    pub fn record_smart_lock_unlock_auth_method_choice(
        auth_method_choice: SmartLockAuthMethodChoice,
    ) {
        uma_histogram_enumeration(
            "SmartLock.AuthMethodChoice.Unlock",
            auth_method_choice as i64,
        );
    }

    /// `RecordAuthResultUnlockSuccess`. The C++ default argument is `true`, which
    /// callers pass here.
    pub fn record_auth_result_unlock_success(success: bool) {
        Self::record_auth_result_success(success);
        uma_histogram_boolean("SmartLock.AuthResult.Unlock", success);
    }

    pub fn record_auth_result_unlock_failure(failure_reason: SmartLockAuthResultFailureReason) {
        Self::record_auth_result_unlock_success(false);
        uma_histogram_enumeration("SmartLock.AuthResult.Unlock.Failure", failure_reason as i64);
    }

    pub fn record_auth_method_choice_unlock_password_state(
        password_state: SmartLockAuthEventPasswordState,
    ) {
        uma_histogram_enumeration(
            "SmartLock.AuthMethodChoice.Unlock.PasswordState",
            password_state as i64,
        );
    }

    fn record_auth_result_success(success: bool) {
        uma_histogram_boolean("SmartLock.AuthResult", success);
    }
}
