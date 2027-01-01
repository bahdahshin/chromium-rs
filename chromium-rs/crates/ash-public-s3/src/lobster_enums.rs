// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/lobster/lobster_enums.h`.

/// `ash::LobsterMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobsterMode {
    Insert,
    Download,
}

/// `ash::LobsterConsentStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobsterConsentStatus {
    /// Users have neither approved nor declined the Lobster consent.
    Unset,
    /// Users have approved the Lobster consent.
    Approved,
    /// Users have declined the Lobster consent.
    Declined,
}

/// `ash::LobsterStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobsterStatus {
    /// The feature requires user consent before use.
    ConsentNeeded,
    /// The feature is enabled for use.
    Enabled,
    /// The feature is blocked from use.
    Blocked,
}

/// `ash::LobsterEnterprisePolicyValue`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum LobsterEnterprisePolicyValue {
    /// The policy allows the feature to run with model improvement.
    AllowedWithModelImprovement = 0,
    /// The policy allows the feature to run without model improvement.
    AllowedWithoutModelImprovement = 1,
    Disabled = 2,
}

/// `ash::LobsterSystemCheck`: why the system check of Lobster fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LobsterSystemCheck {
    MinValue = 0,
    InvalidConsent = 1,
    InvalidAccountCapabilities = 2,
    InvalidAccountType = 3,
    InvalidRegion = 4,
    InvalidInputField = 5,
    SettingsOff = 6,
    NoInternetConnection = 7,
    InvalidInputMethod = 8,
    /// The feature flag is disabled.
    InvalidFeatureFlags = 9,
    UnsupportedHardware = 10,
    /// In Kiosk mode.
    UnsupportedInKioskMode = 11,
    UnsupportedFormFactor = 12,
    UnsupportedPolicy = 13,
    ForcedDisabledOnManagedUsers = 14,
}

impl LobsterSystemCheck {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ForcedDisabledOnManagedUsers;
}

/// `ash::LobsterErrorCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobsterErrorCode {
    NoInternetConnection,
    BlockedOutputs,
    Unknown,
    ResourceExhausted,
    InvalidArgument,
    BackendFailure,
    UnsupportedLanguage,
    RestrictedRegion,
    ContainsPeople,
}
