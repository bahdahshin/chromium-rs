// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/feature_status.h` and `.cc`.

use std::fmt;

/// Potential status values for the Phone Hub feature. There is no value for
/// "prohibited": when enterprise policy prohibits the feature, Phone Hub logic
/// is not created at all.
///
/// The numbers are recorded in histograms. Entries are only ever added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FeatureStatus {
    /// The devices are not eligible for the feature.
    NotEligibleForFeature = 0,
    /// A phone is eligible, but the opt-in flow has not started.
    EligiblePhoneButNotSetUp = 1,
    /// A phone was selected in the opt-in flow, and setup is not yet complete.
    PhoneSelectedAndPendingSetup = 2,
    /// The feature is disabled, but the user can enable it in settings.
    Disabled = 3,
    /// The feature is enabled, but Bluetooth is off.
    UnavailableBluetoothOff = 4,
    /// The feature is enabled, but there is no active connection to the phone.
    EnabledButDisconnected = 5,
    /// The feature is enabled, and there is an attempt to connect to the phone.
    EnabledAndConnecting = 6,
    /// The feature is enabled, and there is an active connection with the phone.
    EnabledAndConnected = 7,
    /// The feature is unavailable because the device is locked or suspended.
    LockOrSuspended = 8,
}

impl FeatureStatus {
    /// `FeatureStatus::kMaxValue`, for the histograms.
    pub const MAX_VALUE: Self = Self::LockOrSuspended;
}

/// `operator<<(std::ostream&, FeatureStatus)`.
impl fmt::Display for FeatureStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotEligibleForFeature => "[Not eligible for feature]",
            Self::EligiblePhoneButNotSetUp => "[Eligible phone but not set up]",
            Self::PhoneSelectedAndPendingSetup => "[Phone selected and pending setup]",
            Self::Disabled => "[Disabled]",
            Self::UnavailableBluetoothOff => "[Unavailable; Bluetooth off]",
            Self::EnabledButDisconnected => "[Enabled; disconnected]",
            Self::EnabledAndConnecting => "[Enabled; connecting]",
            Self::EnabledAndConnected => "[Enabled; connected]",
            Self::LockOrSuspended => "[Unavailable; lock or suspended]",
        })
    }
}
