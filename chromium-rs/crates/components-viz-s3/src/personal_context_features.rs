// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/personal_context/core/personal_context_features.{h,cc}`.
//!
//! `chromium-base` has no features that depend on the country, so
//! [`FeatureWithCountryRestriction`] is defined here. Its default state follows
//! the `FeatureList` code of the C++: an override wins, and otherwise the feature
//! is enabled only for the listed countries. The country is passed in, since
//! there is no variation country in the `FeatureList` of `chromium-base`.

use chromium_base::feature::{Feature, FeatureList};

/// `base::FeatureWithCountryRestriction` with `FEATURE_ENABLED_FOR_COUNTRIES`:
/// enabled by default only for the listed countries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeatureWithCountryRestriction {
    name: &'static str,
    countries: &'static [&'static str],
}

impl FeatureWithCountryRestriction {
    /// `BASE_FEATURE_WITH_COUNTRY_RESTRICTIONS(name, FEATURE_ENABLED_FOR_COUNTRIES, ...)`.
    pub const fn enabled_for_countries(
        name: &'static str,
        countries: &'static [&'static str],
    ) -> Self {
        Self { name, countries }
    }

    /// The name of the feature, as the C++ macro gives it.
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// The listed countries.
    pub const fn countries(&self) -> &'static [&'static str] {
        self.countries
    }

    /// Whether the feature is enabled. An override in `features` decides. Without
    /// one, the feature is enabled when `variation_country` is one of the listed
    /// countries.
    pub fn is_enabled(&self, features: &FeatureList, variation_country: &str) -> bool {
        let feature = self.as_feature();
        if features.is_overridden(&feature) {
            return features.is_enabled(&feature);
        }
        self.countries.contains(&variation_country)
    }

    /// The feature without its country restriction, for the overrides.
    const fn as_feature(&self) -> Feature {
        Feature {
            name: self.name,
            enabled_by_default: false,
        }
    }
}

/// `features::kPersonalContextLogNonEligibilityUma`.
pub const PERSONAL_CONTEXT_LOG_NON_ELIGIBILITY_UMA: FeatureWithCountryRestriction =
    FeatureWithCountryRestriction::enabled_for_countries(
        "PersonalContextLogNonEligibilityUma",
        &["us"],
    );

/// `features::kPersonalContextHandleEncryptedPayloads`.
pub const PERSONAL_CONTEXT_HANDLE_ENCRYPTED_PAYLOADS: FeatureWithCountryRestriction =
    FeatureWithCountryRestriction::enabled_for_countries(
        "PersonalContextHandleEncryptedPayloads",
        &["us"],
    );

/// `features::kPersonalContextRequireSettingsToggleForEncryption`.
pub const PERSONAL_CONTEXT_REQUIRE_SETTINGS_TOGGLE_FOR_ENCRYPTION: Feature = Feature {
    name: "PersonalContextRequireSettingsToggleForEncryption",
    enabled_by_default: false,
};

/// `features::kAutofillAmbientAutofillDriversLicense`.
pub const AUTOFILL_AMBIENT_AUTOFILL_DRIVERS_LICENSE: FeatureWithCountryRestriction =
    FeatureWithCountryRestriction::enabled_for_countries(
        "AutofillAmbientAutofillDriversLicense",
        &["us"],
    );

/// `features::kAutofillAmbientAutofillPassport`.
pub const AUTOFILL_AMBIENT_AUTOFILL_PASSPORT: FeatureWithCountryRestriction =
    FeatureWithCountryRestriction::enabled_for_countries(
        "AutofillAmbientAutofillPassport",
        &["us"],
    );

/// `features::kPersonalContextWorkspaceScopes`.
pub const PERSONAL_CONTEXT_WORKSPACE_SCOPES: Feature = Feature {
    name: "PersonalContextWorkspaceScopes",
    enabled_by_default: false,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_the_constant_names_without_k() {
        assert_eq!(
            PERSONAL_CONTEXT_LOG_NON_ELIGIBILITY_UMA.name(),
            "PersonalContextLogNonEligibilityUma"
        );
        assert_eq!(
            PERSONAL_CONTEXT_HANDLE_ENCRYPTED_PAYLOADS.name(),
            "PersonalContextHandleEncryptedPayloads"
        );
        assert_eq!(
            PERSONAL_CONTEXT_REQUIRE_SETTINGS_TOGGLE_FOR_ENCRYPTION.name,
            "PersonalContextRequireSettingsToggleForEncryption"
        );
        assert_eq!(
            AUTOFILL_AMBIENT_AUTOFILL_DRIVERS_LICENSE.name(),
            "AutofillAmbientAutofillDriversLicense"
        );
        assert_eq!(
            AUTOFILL_AMBIENT_AUTOFILL_PASSPORT.name(),
            "AutofillAmbientAutofillPassport"
        );
        assert_eq!(
            PERSONAL_CONTEXT_WORKSPACE_SCOPES.name,
            "PersonalContextWorkspaceScopes"
        );
    }

    #[test]
    fn country_restricted_features_are_enabled_only_in_the_listed_countries() {
        let features = FeatureList::default();
        for feature in [
            PERSONAL_CONTEXT_LOG_NON_ELIGIBILITY_UMA,
            PERSONAL_CONTEXT_HANDLE_ENCRYPTED_PAYLOADS,
            AUTOFILL_AMBIENT_AUTOFILL_DRIVERS_LICENSE,
            AUTOFILL_AMBIENT_AUTOFILL_PASSPORT,
        ] {
            assert_eq!(feature.countries(), ["us"]);
            assert!(feature.is_enabled(&features, "us"));
            assert!(!feature.is_enabled(&features, "de"));
            assert!(!feature.is_enabled(&features, ""));
        }
    }

    #[test]
    fn an_override_decides_in_any_country() {
        let mut features = FeatureList::default();
        let feature = PERSONAL_CONTEXT_HANDLE_ENCRYPTED_PAYLOADS;
        features.set_enabled(
            &Feature {
                name: feature.name(),
                enabled_by_default: false,
            },
            true,
        );
        assert!(feature.is_enabled(&features, "de"));

        let mut features = FeatureList::default();
        features.set_enabled(
            &Feature {
                name: feature.name(),
                enabled_by_default: false,
            },
            false,
        );
        assert!(!feature.is_enabled(&features, "us"));
    }

    #[test]
    fn plain_features_are_disabled_by_default() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&PERSONAL_CONTEXT_REQUIRE_SETTINGS_TOGGLE_FOR_ENCRYPTION));
        assert!(!features.is_enabled(&PERSONAL_CONTEXT_WORKSPACE_SCOPES));
    }
}
