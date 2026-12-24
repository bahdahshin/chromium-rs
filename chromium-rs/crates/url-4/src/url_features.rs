// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! URL feature flags from `url/url_features.h` and `url_features.cc`.
//!
//! The C++ code reads the global `base::FeatureList`. Here the list is passed
//! in. `None` means the list is not available yet, and then each feature uses
//! its default state. This is the same fallback the C++ code uses during
//! early startup.

use chromium_base::feature::{Feature, FeatureList};

pub const DISALLOW_SPACE_CHARACTER_IN_URL_HOST_PARSING: Feature = Feature {
    name: "DisallowSpaceCharacterInURLHostParsing",
    enabled_by_default: false,
};

pub const USE_IDNA_CONTEXT_J_RULES: Feature = Feature {
    name: "UseIDNAContextJRules",
    enabled_by_default: true,
};

pub const NON_SPECIAL_LEADING_SLASH_HANDLING: Feature = Feature {
    name: "NonSpecialLeadingSlashHandling",
    enabled_by_default: true,
};

pub const PRESERVE_PERCENT_ENCODED_DOT_IN_PATH: Feature = Feature {
    name: "PreservePercentEncodedDotInPath",
    enabled_by_default: true,
};

/// Declared in the C++ header, with no accessor function in the .cc file.
pub const CACHE_GURL_SCHEME_IS_HTTP_OR_HTTPS_RESULT: Feature = Feature {
    name: "CacheGurlSchemeIsHttpOrHttpsResult",
    enabled_by_default: false,
};

/// The state of `feature`. Without a feature list, the default state is used.
fn is_feature_enabled(features: Option<&FeatureList>, feature: &Feature) -> bool {
    match features {
        Some(list) => list.is_enabled(feature),
        None => feature.enabled_by_default,
    }
}

/// True if space characters are invalid in URL host parsing.
pub fn is_disallowing_space_character_in_url_host_parsing(features: Option<&FeatureList>) -> bool {
    is_feature_enabled(features, &DISALLOW_SPACE_CHARACTER_IN_URL_HOST_PARSING)
}

/// True if IDNA ContextJ rules apply in URL host parsing.
pub fn is_using_idna_context_j_rules(features: Option<&FeatureList>) -> bool {
    is_feature_enabled(features, &USE_IDNA_CONTEXT_J_RULES)
}

/// True if non-special URLs handle leading slashes as the URL Standard says.
pub fn is_non_special_leading_slash_handling_enabled(features: Option<&FeatureList>) -> bool {
    is_feature_enabled(features, &NON_SPECIAL_LEADING_SLASH_HANDLING)
}

/// True if %2E is kept in URL paths instead of being decoded to a dot.
pub fn is_preserving_percent_encoded_dot_in_path(features: Option<&FeatureList>) -> bool {
    is_feature_enabled(features, &PRESERVE_PERCENT_ENCODED_DOT_IN_PATH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_feature_list_uses_defaults() {
        assert!(!is_disallowing_space_character_in_url_host_parsing(None));
        assert!(is_using_idna_context_j_rules(None));
        assert!(is_non_special_leading_slash_handling_enabled(None));
        assert!(is_preserving_percent_encoded_dot_in_path(None));
    }

    #[test]
    fn feature_list_overrides_defaults() {
        let mut list = FeatureList::default();
        list.set_enabled(&DISALLOW_SPACE_CHARACTER_IN_URL_HOST_PARSING, true);
        list.set_enabled(&USE_IDNA_CONTEXT_J_RULES, false);
        assert!(is_disallowing_space_character_in_url_host_parsing(Some(
            &list
        )));
        assert!(!is_using_idna_context_j_rules(Some(&list)));
        assert!(is_non_special_leading_slash_handling_enabled(Some(&list)));
    }
}
