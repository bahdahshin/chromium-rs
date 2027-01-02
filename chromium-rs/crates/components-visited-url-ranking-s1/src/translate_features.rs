// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/translate/core/common/translate_features.h` and `.cc`.

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList, FeatureParam};

/// `base/base_switches.h`: `kEnableBenchmarking`.
const ENABLE_BENCHMARKING_SWITCH: &str = "enable-benchmarking";

/// `kEnableTranslatePdf`.
pub static ENABLE_TRANSLATE_PDF: Feature = Feature {
    name: "EnableTranslatePdf",
    enabled_by_default: false,
};

/// `kTranslateSimplifiedHindi`.
pub static TRANSLATE_SIMPLIFIED_HINDI: Feature = Feature {
    name: "TranslateSimplifiedHindi",
    enabled_by_default: false,
};

/// `kTranslateLanguageSearchUI`.
pub static TRANSLATE_LANGUAGE_SEARCH_UI: Feature = Feature {
    name: "TranslateLanguageSearchUI",
    enabled_by_default: true,
};

/// `kTranslateElementExperimentFeatures`.
pub static TRANSLATE_ELEMENT_EXPERIMENT_FEATURES: Feature = Feature {
    name: "TranslateElementExperimentFeatures",
    enabled_by_default: false,
};

/// `kTranslateElementExperimentFeaturesParam`: a `base::FeatureParam<std::string>`
/// named "ef", with the default "".
pub static TRANSLATE_ELEMENT_EXPERIMENT_FEATURES_PARAM: FeatureParam<&'static str> = FeatureParam {
    feature: &TRANSLATE_ELEMENT_EXPERIMENT_FEATURES,
    name: "ef",
    default: "",
};

/// `kTranslateElementRegionalization`.
pub static TRANSLATE_ELEMENT_REGIONALIZATION: Feature = Feature {
    name: "TranslateElementRegionalization",
    enabled_by_default: false,
};

/// `kPartialTranslateUseOnePlatformApi`.
pub static PARTIAL_TRANSLATE_USE_ONE_PLATFORM_API: Feature = Feature {
    name: "PartialTranslateUseOnePlatformApi",
    enabled_by_default: false,
};

/// `kTranslateTrigger`.
pub static TRANSLATE_TRIGGER: Feature = Feature {
    name: "TranslateTrigger",
    enabled_by_default: true,
};

/// `IsTranslateTriggerEnabled`. The feature must be on. With
/// `--enable-benchmarking` it must also be turned on from the command line.
///
/// The Rust `FeatureList` does not tell a command-line override from another
/// override, so an override that turns the feature on counts as one.
pub fn is_translate_trigger_enabled(features: &FeatureList, command_line: &CommandLine) -> bool {
    if !features.is_enabled(&TRANSLATE_TRIGGER) {
        return false;
    }
    if !command_line.has_switch(ENABLE_BENCHMARKING_SWITCH) {
        return true;
    }
    features.is_overridden(&TRANSLATE_TRIGGER) && features.is_enabled(&TRANSLATE_TRIGGER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_defaults_match_cpp() {
        assert!(!ENABLE_TRANSLATE_PDF.enabled_by_default);
        assert!(!TRANSLATE_SIMPLIFIED_HINDI.enabled_by_default);
        assert!(TRANSLATE_LANGUAGE_SEARCH_UI.enabled_by_default);
        assert!(!TRANSLATE_ELEMENT_EXPERIMENT_FEATURES.enabled_by_default);
        assert!(!TRANSLATE_ELEMENT_REGIONALIZATION.enabled_by_default);
        assert!(!PARTIAL_TRANSLATE_USE_ONE_PLATFORM_API.enabled_by_default);
        assert!(TRANSLATE_TRIGGER.enabled_by_default);
    }

    #[test]
    fn experiment_param_defaults_to_empty() {
        let features = FeatureList::default();
        assert_eq!(
            TRANSLATE_ELEMENT_EXPERIMENT_FEATURES_PARAM.get_string(&features),
            ""
        );
    }

    #[test]
    fn trigger_is_enabled_by_default() {
        let features = FeatureList::default();
        let command_line = CommandLine::from_argv(["chrome"]);
        assert!(is_translate_trigger_enabled(&features, &command_line));
    }

    #[test]
    fn trigger_off_disables_it() {
        let mut features = FeatureList::default();
        features.set_enabled(&TRANSLATE_TRIGGER, false);
        let command_line = CommandLine::from_argv(["chrome"]);
        assert!(!is_translate_trigger_enabled(&features, &command_line));
    }

    #[test]
    fn benchmarking_needs_an_override_to_enable() {
        let command_line = CommandLine::from_argv(["chrome", "--enable-benchmarking"]);
        let features = FeatureList::default();
        assert!(!is_translate_trigger_enabled(&features, &command_line));
        let mut overridden = FeatureList::default();
        overridden.set_enabled(&TRANSLATE_TRIGGER, true);
        assert!(is_translate_trigger_enabled(&overridden, &command_line));
    }
}
