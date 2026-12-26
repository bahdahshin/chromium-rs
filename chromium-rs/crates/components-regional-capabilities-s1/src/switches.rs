// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The feature flags of `components/regional_capabilities/
//! regional_capabilities_switches.cc`, as the Linux and ChromeOS builds see
//! them. The switches file is not in any crate yet, so the flags are defined
//! here with their names and defaults from the C++ file. The functions take the
//! feature list, which C++ reads from a global.

use chromium_base::feature::{Feature, FeatureList};

/// `kDynamicProfileCountry`. Disabled by default.
pub const DYNAMIC_PROFILE_COUNTRY: Feature = Feature {
    name: "DynamicProfileCountry",
    enabled_by_default: false,
};

/// `kWaffleRestrictToAssociatedCountries`. Disabled by default.
pub const WAFFLE_RESTRICT_TO_ASSOCIATED_COUNTRIES: Feature = Feature {
    name: "WaffleRestrictToAssociatedCountries",
    enabled_by_default: false,
};

/// `kStrictAssociatedCountriesCheck`. Disabled by default.
pub const STRICT_ASSOCIATED_COUNTRIES_CHECK: Feature = Feature {
    name: "StrictAssociatedCountriesCheck",
    enabled_by_default: false,
};

/// `kPrepopulatedEnginesMigration`. Disabled by default.
pub const PREPOPULATED_ENGINES_MIGRATION: Feature = Feature {
    name: "PrepopulatedEnginesMigration",
    enabled_by_default: false,
};

/// `kPrepopulatedEnginesShadowVariants`. Disabled by default.
pub const PREPOPULATED_ENGINES_SHADOW_VARIANTS: Feature = Feature {
    name: "PrepopulatedEnginesShadowVariants",
    enabled_by_default: false,
};

/// Returns true if the dynamic profile country feature is enabled. This is the
/// Linux and ChromeOS form of `IsDynamicProfileCountryEnabled()`.
pub fn is_dynamic_profile_country_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&DYNAMIC_PROFILE_COUNTRY)
}

/// Returns true if the shadow variants of the prepopulated engines are enabled.
pub fn are_prepopulated_engines_shadow_variants_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&PREPOPULATED_ENGINES_SHADOW_VARIANTS)
}
