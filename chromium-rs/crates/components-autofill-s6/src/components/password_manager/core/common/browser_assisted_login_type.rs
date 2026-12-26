// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/common/browser_assisted_login_type.h`.

/// `metrics_util::BrowserAssistedLoginType`: how a login was assisted. Used in
/// metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum BrowserAssistedLoginType {
    FedCmPassive = 0,
    FedCmActive = 1,
    NonFedCmOAuth = 2,
    Unknown = 3,
    PasswordFullyAssisted = 4,
    PasswordPartiallyAssisted = 5,
    PasswordManuallyEntered = 6,
    PasswordNeitherManuallyEnteredNorGPMAssisted = 7,
    PasskeyStoredInGPM = 8,
    PasskeyStoredInWindowsHello = 9,
    PasskeyStoredInICloudKeychain = 10,
    PasskeyStoredInChromeProfile = 11,
    PasskeyHybrid = 12,
    PasskeySecurityKey = 13,
    PasskeyHybridOrSecurityKey = 14,
    PasskeyUnknown = 15,
    PasskeyStoredInGPMFacilitatedThroughIOSUI = 16,
}

impl BrowserAssistedLoginType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::PasskeyStoredInGPMFacilitatedThroughIOSUI;
}
