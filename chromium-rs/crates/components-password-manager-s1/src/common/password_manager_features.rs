// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/common/password_manager_features.h`
//! and `password_manager_features.cc`. The defaults are those of the Linux
//! desktop build.

use chromium_base::feature::Feature;

pub const ACTOR_LOGIN_TREAT_FILLING_AS_USER_INPUT: Feature = Feature {
    name: "kActorLoginTreatFillingAsUserInput",
    enabled_by_default: true,
};

pub const PASSWORD_MANAGER_LIST_SORTING: Feature = Feature {
    name: "kPasswordManagerListSorting",
    enabled_by_default: false,
};

/// Enabled on Linux. Disabled on Android and iOS.
pub const SHOW_SUGGESTIONS_ON_AUTOFOCUS: Feature = Feature {
    name: "kShowSuggestionsOnAutofocus",
    enabled_by_default: true,
};

pub const GENERATION_REQUIREMENTS_FIELD_TRIAL: &str = "PasswordGenerationRequirements";
pub const GENERATION_REQUIREMENTS_VERSION: &str = "version";
pub const GENERATION_REQUIREMENTS_PREFIX_LENGTH: &str = "prefix_length";
pub const GENERATION_REQUIREMENTS_TIMEOUT: &str = "timeout";

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&ACTOR_LOGIN_TREAT_FILLING_AS_USER_INPUT));
        assert!(!features.is_enabled(&PASSWORD_MANAGER_LIST_SORTING));
        assert!(features.is_enabled(&SHOW_SUGGESTIONS_ON_AUTOFOCUS));
    }
}
