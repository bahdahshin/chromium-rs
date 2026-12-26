// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/safe_browsing/core/common/phishing_classifier/features.{h,cc}`.
//!
//! A feature is a string with a value between 0 and 1. [`FeatureMap`] is the
//! intermediate storage of the features of one URL. The constants are the
//! feature names.

use std::collections::HashMap;

/// Container for a map of features to values, which enforces behavior such as a
/// maximum number of features in the map.
#[derive(Debug, Default)]
pub struct FeatureMap {
    features: HashMap<String, f64>,
}

impl FeatureMap {
    /// This is an upper bound on the number of features that will be extracted.
    /// It is a sanity check to prevent the map from growing too large.
    pub const MAX_FEATURE_MAP_SIZE: usize = 10000;

    /// Creates an empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a boolean feature with a value of 1.0. Returns false if the map has
    /// reached [`Self::MAX_FEATURE_MAP_SIZE`].
    pub fn add_boolean_feature(&mut self, name: &str) -> bool {
        self.add_real_feature(name, 1.0)
    }

    /// Adds a real-valued feature with the given value. Values must be in the
    /// range [0.0, 1.0]. Returns false if the map has reached
    /// [`Self::MAX_FEATURE_MAP_SIZE`] or the value is outside the range. A NaN
    /// value passes the range check, as in the C++.
    pub fn add_real_feature(&mut self, name: &str, value: f64) -> bool {
        // If we hit this case, either MAX_FEATURE_MAP_SIZE is too small, or a bug
        // adds too many features. The classification then fails silently.
        if self.features.len() >= Self::MAX_FEATURE_MAP_SIZE {
            return false;
        }
        // Features are expected in the range [0.0, 1.0]. This is written out, not
        // as a range check, because a NaN value must pass, as in the C++.
        #[allow(clippy::manual_range_contains)]
        let out_of_range = value < 0.0 || value > 1.0;
        if out_of_range {
            return false;
        }
        self.features.insert(name.to_string(), value);
        true
    }

    /// Provides read-only access to the current set of features.
    pub fn features(&self) -> &HashMap<String, f64> {
        &self.features
    }

    /// Clears the set of features in the map.
    pub fn clear(&mut self) {
        self.features.clear();
    }
}

/// Constants for the feature names that are used.
///
/// When adding features, update the allowed list in
/// chrome/browser/safe_browsing/client_side_detection_service.cc if the feature
/// should be sent in sanitized pingbacks.
pub mod features {
    // URL host features

    /// Set if the URL's hostname is an IP address.
    pub const URL_HOST_IS_IP_ADDRESS: &str = "UrlHostIsIpAddress";
    /// Token feature containing the portion of the hostname controlled by a
    /// registrar, for example "com" or "co.uk".
    pub const URL_TLD_TOKEN: &str = "UrlTld=";
    /// Token feature containing the first host component below the registrar.
    pub const URL_DOMAIN_TOKEN: &str = "UrlDomain=";
    /// Token feature containing each host component below the domain.
    pub const URL_OTHER_HOST_TOKEN: &str = "UrlOtherHostToken=";

    // Aggregate features for URL host tokens

    /// Set if the number of "other" host tokens for a URL is greater than one.
    pub const URL_NUM_OTHER_HOST_TOKENS_GT_ONE: &str = "UrlNumOtherHostTokens>1";
    /// Set if the number of "other" host tokens for a URL is greater than three.
    pub const URL_NUM_OTHER_HOST_TOKENS_GT_THREE: &str = "UrlNumOtherHostTokens>3";

    // URL path token features

    /// Token feature containing each alphanumeric string in the path that is at
    /// least 3 characters long.
    pub const URL_PATH_TOKEN: &str = "UrlPathToken=";

    // DOM HTML form features

    /// Set if the page has any <form> elements.
    pub const PAGE_HAS_FORMS: &str = "PageHasForms";
    /// The fraction of form elements whose action attribute points to a URL on
    /// a different domain from the document URL.
    pub const PAGE_ACTION_OTHER_DOMAIN_FREQ: &str = "PageActionOtherDomainFreq";
    /// Token feature containing each URL that an action attribute points to.
    pub const PAGE_ACTION_URL: &str = "PageActionURL=";
    /// Set if the page has any <input type="text"> elements.
    pub const PAGE_HAS_TEXT_INPUTS: &str = "PageHasTextInputs";
    /// Set if the page has any <input type="password"> elements.
    pub const PAGE_HAS_PSWD_INPUTS: &str = "PageHasPswdInputs";
    /// Set if the page has any <input type="radio"> elements.
    pub const PAGE_HAS_RADIO_INPUTS: &str = "PageHasRadioInputs";
    /// Set if the page has any <input type="checkbox"> elements.
    pub const PAGE_HAS_CHECK_INPUTS: &str = "PageHasCheckInputs";

    // DOM HTML link features

    /// The fraction of links in the page which point to a domain other than the
    /// domain of the document.
    pub const PAGE_EXTERNAL_LINKS_FREQ: &str = "PageExternalLinksFreq";
    /// Token feature containing each external domain that is linked to.
    pub const PAGE_LINK_DOMAIN: &str = "PageLinkDomain=";
    /// Fraction of links in the page that use https.
    pub const PAGE_SECURE_LINKS_FREQ: &str = "PageSecureLinksFreq";

    // DOM HTML script features

    /// Set if the number of <script> elements in the page is greater than 1.
    pub const PAGE_NUM_SCRIPT_TAGS_GT_ONE: &str = "PageNumScriptTags>1";
    /// Set if the number of <script> elements in the page is greater than 6.
    pub const PAGE_NUM_SCRIPT_TAGS_GT_SIX: &str = "PageNumScriptTags>6";

    // Other DOM HTML features

    /// The fraction of images whose src attribute points to an external domain.
    pub const PAGE_IMG_OTHER_DOMAIN_FREQ: &str = "PageImgOtherDomainFreq";

    // Page term features

    /// Token feature for a term (whitespace-delimited) on a page.
    pub const PAGE_TERM: &str = "PageTerm=";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn too_many_features() {
        let mut features = FeatureMap::new();
        for i in 0..FeatureMap::MAX_FEATURE_MAP_SIZE {
            assert!(features.add_boolean_feature(&format!("Feature{i}")));
        }
        assert_eq!(FeatureMap::MAX_FEATURE_MAP_SIZE, features.features().len());
        // Attempting to add more features should fail.
        for i in 0..3 {
            assert!(!features.add_boolean_feature(&format!("Extra{i}")));
        }
        assert_eq!(FeatureMap::MAX_FEATURE_MAP_SIZE, features.features().len());
    }

    #[test]
    fn illegal_feature_value() {
        let mut features = FeatureMap::new();
        assert!(!features.add_real_feature("toosmall", -0.1));
        assert!(features.add_real_feature("zero", 0.0));
        assert!(features.add_real_feature("pointfive", 0.5));
        assert!(features.add_real_feature("one", 1.0));
        assert!(!features.add_real_feature("toolarge", 1.1));

        let mut expected = FeatureMap::new();
        assert!(expected.add_real_feature("zero", 0.0));
        assert!(expected.add_real_feature("pointfive", 0.5));
        assert!(expected.add_real_feature("one", 1.0));
        assert_eq!(features.features(), expected.features());
    }
}
