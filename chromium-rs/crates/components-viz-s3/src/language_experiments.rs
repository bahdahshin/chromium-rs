// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/language/core/common/language_experiments.{h,cc}`.
//!
//! `kUseButtonTranslateBubbleUi` is declared in the header, but its definition
//! is in no file of the source tree, so it is not ported here.

use chromium_base::feature::{Feature, FeatureParam};

/// Enables setting the application language on Android.
pub const DETAILED_LANGUAGE_SETTINGS: Feature = Feature {
    name: "DetailedLanguageSettings",
    enabled_by_default: true,
};

/// Enables certain trusted Android apps to open a Chrome Custom Tab that
/// translates into a target language automatically.
pub const CCT_AUTO_TRANSLATE: Feature = Feature {
    name: "CCTAutoTranslate",
    enabled_by_default: true,
};

/// Whether any first party app may make a Chrome Custom Tab translate the page.
pub const CCT_AUTO_TRANSLATE_ALLOW_ALL_FIRST_PARTIES: FeatureParam<bool> = FeatureParam {
    feature: &CCT_AUTO_TRANSLATE,
    name: "allow_all_first_parties",
    default: false,
};

/// A pipe separated list of the package names that may make a Chrome Custom
/// Tab translate the page automatically.
pub const CCT_AUTO_TRANSLATE_PACKAGE_NAMES_ALLOWLIST: FeatureParam<&'static str> = FeatureParam {
    feature: &CCT_AUTO_TRANSLATE,
    name: "package_names_allowlist",
    default: "com.google.android.googlequicksearchbox",
};

/// When enabled, the GeoLanguage model is disabled and the user defaults to
/// the fluent language model.
pub const DISABLE_GEO_LANGUAGE_MODEL: Feature = Feature {
    name: "DisableGeoLanguageModel",
    enabled_by_default: true,
};

/// Enables querying ULP languages from GmsCore and the ULP language model.
pub const GMS_CORE_ULP: Feature = Feature {
    name: "GmsCoreUlp",
    enabled_by_default: false,
};

/// Enables localizing the UI with the grammatical gender of the account.
pub const GRAMMATICAL_GENDER_LOCALIZATION: Feature = Feature {
    name: "GrammaticalGenderLocalization",
    enabled_by_default: false,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn feature_defaults_match_the_cc_file() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&DETAILED_LANGUAGE_SETTINGS));
        assert!(features.is_enabled(&CCT_AUTO_TRANSLATE));
        assert!(features.is_enabled(&DISABLE_GEO_LANGUAGE_MODEL));
        assert!(!features.is_enabled(&GMS_CORE_ULP));
        assert!(!features.is_enabled(&GRAMMATICAL_GENDER_LOCALIZATION));
    }

    #[test]
    fn cct_params_use_their_defaults() {
        let features = FeatureList::default();
        assert!(!CCT_AUTO_TRANSLATE_ALLOW_ALL_FIRST_PARTIES.get(&features));
        assert_eq!(
            CCT_AUTO_TRANSLATE_PACKAGE_NAMES_ALLOWLIST.get_string(&features),
            "com.google.android.googlequicksearchbox"
        );
    }
}
