// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/features.h` and `features.cc`. The names
//! are the C++ identifiers, as `BASE_FEATURE` uses them.
//!
//! The Android feature `kTrustedVaultRefreshStalePreEnrollmentKey` is not
//! here: it is compiled only for Android.

use chromium_base::feature::Feature;

/// `kTrustedVaultSharedRecoveryFactorsAndEncryption`.
pub const TRUSTED_VAULT_SHARED_RECOVERY_FACTORS_AND_ENCRYPTION: Feature = Feature {
    name: "kTrustedVaultSharedRecoveryFactorsAndEncryption",
    enabled_by_default: false,
};

/// `kTrustedVaultClearLocalStateOnReset`.
pub const TRUSTED_VAULT_CLEAR_LOCAL_STATE_ON_RESET: Feature = Feature {
    name: "kTrustedVaultClearLocalStateOnReset",
    enabled_by_default: false,
};

/// `kTrustedVaultValidateDownloadedKeyChain`. Built for Linux, ChromeOS and
/// the other desktop systems, where the C++ declares it.
pub const TRUSTED_VAULT_VALIDATE_DOWNLOADED_KEY_CHAIN: Feature = Feature {
    name: "kTrustedVaultValidateDownloadedKeyChain",
    enabled_by_default: true,
};
