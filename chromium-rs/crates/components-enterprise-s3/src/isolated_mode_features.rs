// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/isolated_mode/isolated_mode_features.{h,cc}`.

use chromium_base::feature::{Feature, FeatureList};

/// `kEnableEnterpriseIsolatedMode`: enables Enterprise Isolated Mode.
pub static ENABLE_ENTERPRISE_ISOLATED_MODE: Feature = Feature {
    name: "EnableEnterpriseIsolatedMode",
    enabled_by_default: true,
};

/// `kEnterpriseIsolatedModeMilestone2`.
pub static ENTERPRISE_ISOLATED_MODE_MILESTONE2: Feature = Feature {
    name: "EnterpriseIsolatedModeMilestone2",
    enabled_by_default: false,
};

/// `kEnterpriseIsolatedModeExtensionTelemetry`: kill switch for extension
/// telemetry reporting from Isolated Mode profiles.
pub static ENTERPRISE_ISOLATED_MODE_EXTENSION_TELEMETRY: Feature = Feature {
    name: "EnterpriseIsolatedModeExtensionTelemetry",
    enabled_by_default: true,
};

/// `switches::kForceEnterpriseIsolatedModeReplacesIncognito`.
pub const FORCE_ENTERPRISE_ISOLATED_MODE_REPLACES_INCOGNITO: &str =
    "force-enterprise-isolated-mode";

/// `IsCaaEnabledInIsolatedMode()`. CAA is controlled by Milestone 2 for now.
pub fn is_caa_enabled_in_isolated_mode(features: &FeatureList) -> bool {
    features.is_enabled(&ENTERPRISE_ISOLATED_MODE_MILESTONE2)
}

/// `IsExtensionTelemetryEnabledInIsolatedMode()`.
pub fn is_extension_telemetry_enabled_in_isolated_mode(features: &FeatureList) -> bool {
    features.is_enabled(&ENTERPRISE_ISOLATED_MODE_EXTENSION_TELEMETRY)
}

/// `IsProfileTypeReportingEnabledInIsolatedMode()`. Controlled by Milestone 2
/// for now.
pub fn is_profile_type_reporting_enabled_in_isolated_mode(features: &FeatureList) -> bool {
    features.is_enabled(&ENTERPRISE_ISOLATED_MODE_MILESTONE2)
}
