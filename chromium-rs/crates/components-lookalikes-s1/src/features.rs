// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/site_token_provider/features.{h,cc}`.
//!
//! The C++ reads each parameter from the process-wide feature list. Here each
//! parameter is read with the [`FeatureList`] that the caller passes, for
//! example `SITE_TOKEN_ENDPOINT_URL.get_string(&features)`.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `features::kSiteTokenProviderEnabled`.
pub const SITE_TOKEN_PROVIDER_ENABLED: Feature = Feature {
    name: "SiteTokenProviderEnabled",
    enabled_by_default: false,
};

/// `features::kSiteTokenOAuth2Scope`.
pub const SITE_TOKEN_OAUTH2_SCOPE: FeatureParam<&'static str> = FeatureParam {
    feature: &SITE_TOKEN_PROVIDER_ENABLED,
    name: "oauth2_scope",
    default: "",
};

/// `features::kSiteTokenEndpointUrl`.
pub const SITE_TOKEN_ENDPOINT_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &SITE_TOKEN_PROVIDER_ENABLED,
    name: "site_token_endpoint_url",
    default: "",
};

/// `features::kSiteTokenAllowlist`.
pub const SITE_TOKEN_ALLOWLIST: FeatureParam<&'static str> = FeatureParam {
    feature: &SITE_TOKEN_PROVIDER_ENABLED,
    name: "site_token_allowlist",
    default: "",
};

/// `features::kSiteTokenRefreshInterval`: 14 days by default.
pub const SITE_TOKEN_REFRESH_INTERVAL: FeatureParam<TimeDelta> = FeatureParam {
    feature: &SITE_TOKEN_PROVIDER_ENABLED,
    name: "site_token_refresh_interval",
    default: TimeDelta::from_days(14),
};
