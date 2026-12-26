// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Feature flags.

use std::collections::BTreeMap;

use crate::time::{time_delta_from_string, TimeDelta};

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
    /// `FeatureList::IsFeatureOverridden`: whether the state was set, even to
    /// the default state.
    pub fn is_overridden(&self, feature: &Feature) -> bool {
        self.overrides.contains_key(feature.name)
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

/// `base::FeatureParam<T>`: a parameter of a feature, with its default value.
#[derive(Clone, Copy, Debug)]
pub struct FeatureParam<T> {
    pub feature: &'static Feature,
    pub name: &'static str,
    pub default: T,
}

/// `base::FeatureParam<Enum>`: a parameter whose value is one of the `options`,
/// matched by exact text. Its `Option` list is `options`.
#[derive(Clone, Copy, Debug)]
pub struct EnumFeatureParam<T: Copy + 'static> {
    pub feature: &'static Feature,
    pub name: &'static str,
    pub default: T,
    pub options: &'static [(&'static str, T)],
}

/// Parses the text of a feature parameter. `None` means the value is empty
/// or invalid, and the default is used, as in `base::FeatureParam`.
pub trait ParamValue: Sized {
    fn parse_param(text: &str) -> Option<Self>;
}

impl<T: ParamValue + Copy> FeatureParam<T> {
    /// `base::FeatureParam<T>::Get()`. Returns the default when the feature
    /// is off, the parameter is not set, or its value does not parse.
    pub fn get(&self, features: &FeatureList) -> T {
        features
            .param(self.feature, self.name)
            .and_then(T::parse_param)
            .unwrap_or(self.default)
    }
}

impl FeatureParam<&'static str> {
    /// `base::FeatureParam<std::string>::Get()`. A parameter that is set is
    /// returned as it is, even when empty.
    pub fn get_string(&self, features: &FeatureList) -> String {
        features
            .param(self.feature, self.name)
            .unwrap_or(self.default)
            .to_owned()
    }
}

impl<T: Copy> EnumFeatureParam<T> {
    /// `base::FeatureParam<Enum>::Get()`. An empty or unknown value gives the
    /// default.
    pub fn get(&self, features: &FeatureList) -> T {
        match features.param(self.feature, self.name) {
            None | Some("") => self.default,
            Some(value) => self
                .options
                .iter()
                .find(|(name, _)| *name == value)
                .map_or(self.default, |(_, option)| *option),
        }
    }
}

impl ParamValue for bool {
    fn parse_param(text: &str) -> Option<Self> {
        match text {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }
}

impl ParamValue for i32 {
    fn parse_param(text: &str) -> Option<Self> {
        text.parse().ok()
    }
}

impl ParamValue for f64 {
    fn parse_param(text: &str) -> Option<Self> {
        text.parse().ok()
    }
}

/// `size_t` parameters: a negative value is invalid and gives the default.
impl ParamValue for usize {
    fn parse_param(text: &str) -> Option<Self> {
        usize::try_from(text.parse::<i32>().ok()?).ok()
    }
}

impl ParamValue for TimeDelta {
    fn parse_param(text: &str) -> Option<Self> {
        time_delta_from_string(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_params() {
        const F: Feature = Feature {
            name: "F",
            enabled_by_default: true,
        };
        const N: FeatureParam<i32> = FeatureParam {
            feature: &F,
            name: "n",
            default: 3,
        };
        let mut list = FeatureList::default();
        assert_eq!(3, N.get(&list));
        list.set_param(&F, "n", "-5");
        assert_eq!(-5, N.get(&list));
        list.set_param(&F, "n", "x");
        assert_eq!(3, N.get(&list));
    }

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
