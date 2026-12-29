// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/common/features.{h,cc}`, the
//! `features` namespace. The Android-only feature
//! `kDarkenWebsitesCheckboxInThemesSetting` is not ported.

use chromium_base::feature::{Feature, FeatureParam};

/// `content_settings::features::kSafetyCheckUnusedSitePermissions`: enabled
/// by default (not Android).
pub static SAFETY_CHECK_UNUSED_SITE_PERMISSIONS: Feature = Feature {
    name: "SafetyCheckUnusedSitePermissions",
    enabled_by_default: true,
};

/// `kActiveContentSettingExpiry`: enabled by default.
pub static ACTIVE_CONTENT_SETTING_EXPIRY: Feature = Feature {
    name: "ActiveContentSettingExpiry",
    enabled_by_default: true,
};

/// `kEagerStorageAccessPermissionCheck`: disabled by default.
pub static EAGER_STORAGE_ACCESS_PERMISSION_CHECK: Feature = Feature {
    name: "EagerStorageAccessPermissionCheck",
    enabled_by_default: false,
};

/// `kSafetyCheckUnusedSitePermissionsNoDelay`. Default: false.
pub static SAFETY_CHECK_UNUSED_SITE_PERMISSIONS_NO_DELAY: FeatureParam<bool> = FeatureParam {
    feature: &SAFETY_CHECK_UNUSED_SITE_PERMISSIONS,
    name: "unused-site-permissions-no-delay-for-testing",
    default: false,
};

/// `kSafetyCheckUnusedSitePermissionsWithDelay`. Default: false.
pub static SAFETY_CHECK_UNUSED_SITE_PERMISSIONS_WITH_DELAY: FeatureParam<bool> = FeatureParam {
    feature: &SAFETY_CHECK_UNUSED_SITE_PERMISSIONS,
    name: "unused-site-permissions-with-delay-for-testing",
    default: false,
};

/// `kApproximateGeolocationPermission`: disabled by default (not Android).
pub static APPROXIMATE_GEOLOCATION_PERMISSION: Feature = Feature {
    name: "ApproximateGeolocationPermission",
    enabled_by_default: false,
};

/// `kLeftHandSideSensorActivityIndicators`: disabled by default.
pub static LEFT_HAND_SIDE_SENSOR_ACTIVITY_INDICATORS: Feature = Feature {
    name: "LeftHandSideSensorActivityIndicators",
    enabled_by_default: false,
};

/// `kBlockV8OptimizerOnUnfamiliarSites`: disabled by default.
pub static BLOCK_V8_OPTIMIZER_ON_UNFAMILIAR_SITES: Feature = Feature {
    name: "BlockV8OptimizerOnUnfamiliarSites",
    enabled_by_default: false,
};
