// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/privacy_sandbox/privacy_sandbox_features.h` and `.cc`.

use chromium_base::feature::Feature;

/// `privacy_sandbox::kPrivacySandboxAdPrivacyUxDeprecation`, enabled by
/// default.
pub static PRIVACY_SANDBOX_AD_PRIVACY_UX_DEPRECATION: Feature = Feature {
    name: "PrivacySandboxAdPrivacyUxDeprecation",
    enabled_by_default: true,
};
