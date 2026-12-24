// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Feature flags.

use std::collections::BTreeMap;

/// `base::Feature`. Declare as a `const` with the name and default from C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feature {
    pub name: &'static str,
    pub enabled_by_default: bool,
}

/// `base::FeatureList`, passed explicitly instead of being global.
#[derive(Clone, Debug, Default)]
pub struct FeatureList {
    overrides: BTreeMap<String, bool>,
    params: BTreeMap<(String, String), String>,
}

impl FeatureList {
    pub fn set_enabled(&mut self, feature: &Feature, enabled: bool) {
        self.overrides.insert(feature.name.to_owned(), enabled);
    }
    pub fn is_enabled(&self, feature: &Feature) -> bool {
        self.overrides
            .get(feature.name)
            .copied()
            .unwrap_or(feature.enabled_by_default)
    }
    pub fn set_param(&mut self, feature: &Feature, name: &str, value: &str) {
        self.params
            .insert((feature.name.to_owned(), name.to_owned()), value.to_owned());
    }
    /// `None` when the feature is off or the parameter is not set.
    pub fn param(&self, feature: &Feature, name: &str) -> Option<&str> {
        if !self.is_enabled(feature) {
            return None;
        }
        self.params
            .get(&(feature.name.to_owned(), name.to_owned()))
            .map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_and_params() {
        const F: Feature = Feature {
            name: "F",
            enabled_by_default: false,
        };
        let mut list = FeatureList::default();
        list.set_param(&F, "p", "1");
        assert!(!list.is_enabled(&F));
        assert_eq!(None, list.param(&F, "p"));
        list.set_enabled(&F, true);
        assert_eq!(Some("1"), list.param(&F, "p"));
    }
}
