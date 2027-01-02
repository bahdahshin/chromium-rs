// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/notebooks/public/features.h` and `features.cc`.

use chromium_base::feature::{Feature, FeatureParam};

/// `notebooks::features::kNotebooks`, disabled by default.
pub static NOTEBOOKS: Feature = Feature {
    name: "Notebooks",
    enabled_by_default: false,
};

/// `notebooks::features::kNotebookHomeURL`. The parameter name is the variable
/// name without its leading `k`, as `BASE_FEATURE_PARAM` gives it.
pub static NOTEBOOK_HOME_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &NOTEBOOKS,
    name: "NotebookHomeURL",
    default: "about:blank",
};

/// `notebooks::features::kNotebooksApiBaseURL`: the base URL for the Notebooks
/// API endpoints.
pub static NOTEBOOKS_API_BASE_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &NOTEBOOKS,
    name: "notebooks_api_base_url",
    default: "",
};

/// `notebooks::features::kNotebookSourceURLSuffix`. The URL path suffix for
/// notebook source requests.
pub static NOTEBOOK_SOURCE_URL_SUFFIX: FeatureParam<&'static str> = FeatureParam {
    feature: &NOTEBOOKS,
    name: "notebook_source_url_suffix",
    default: "",
};

/// `notebooks::features::kProvenanceOriginProductId`: the Chrome Notebooks
/// product identifier for backend logs.
pub static PROVENANCE_ORIGIN_PRODUCT_ID: FeatureParam<&'static str> = FeatureParam {
    feature: &NOTEBOOKS,
    name: "provenance_origin_product_id",
    default: "",
};

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;

    use super::*;

    #[test]
    fn defaults_without_overrides() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&NOTEBOOKS));
        assert_eq!(NOTEBOOK_HOME_URL.get_string(&features), "about:blank");
        assert_eq!(NOTEBOOKS_API_BASE_URL.get_string(&features), "");
        assert_eq!(NOTEBOOK_SOURCE_URL_SUFFIX.get_string(&features), "");
        assert_eq!(PROVENANCE_ORIGIN_PRODUCT_ID.get_string(&features), "");
    }

    #[test]
    fn params_read_from_feature_list() {
        let mut features = FeatureList::default();
        features.set_enabled(&NOTEBOOKS, true);
        features.set_param(&NOTEBOOKS, "NotebookHomeURL", "https://example.test/home");
        features.set_param(
            &NOTEBOOKS,
            "notebooks_api_base_url",
            "https://api.example.test",
        );
        assert!(features.is_enabled(&NOTEBOOKS));
        assert_eq!(
            NOTEBOOK_HOME_URL.get_string(&features),
            "https://example.test/home"
        );
        assert_eq!(
            NOTEBOOKS_API_BASE_URL.get_string(&features),
            "https://api.example.test"
        );
    }
}
