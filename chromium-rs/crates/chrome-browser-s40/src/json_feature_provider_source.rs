// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/features/json_feature_provider_source.{h,cc}`.
//!
//! The C++ reads the resource with `ui::ResourceBundle::GetSharedInstance()`.
//! That is the [`DataResourceLoader`] trait here: the caller supplies it.

use chromium_base::value::{Dict, JsonOptions, Value};

/// Loads the text of a data resource by its id. Stands in for
/// `ui::ResourceBundle::LoadDataResourceString`.
pub trait DataResourceLoader {
    /// Returns the text of the resource with `resource_id`.
    fn load_data_resource_string(&self, resource_id: i32) -> String;
}

/// A dictionary of feature definitions, read from JSON resources.
#[derive(Clone, Debug, PartialEq)]
pub struct JsonFeatureProviderSource {
    /// The name of this feature type. Only used in messages.
    name: String,
    dictionary: Dict,
}

impl JsonFeatureProviderSource {
    /// Makes an empty provider with the given name.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            dictionary: Dict::new(),
        }
    }

    /// Adds the JSON dictionary of `resource_id` to this provider. Its values are
    /// merged with the current dictionary. A key that is already there is an
    /// error.
    ///
    /// # Panics
    ///
    /// Panics if the resource is not valid JSON, if its top level is not a
    /// dictionary, or if one of its keys is already in the dictionary. The
    /// C++ has a `CHECK` or `LOG(FATAL)` for each of these. The dictionary is
    /// not changed when it panics.
    pub fn load_json(&mut self, resource_id: i32, resources: &dyn DataResourceLoader) {
        let text = resources.load_data_resource_string(resource_id);
        let value = Value::from_json_with(&text, JsonOptions::CHROMIUM_EXTENSIONS);
        assert!(value.is_some(), "Could not load features: {}", self.name);
        let Some(Value::Dict(value_as_dict)) = value else {
            panic!("{}", self.name);
        };

        // Ensure there are no key collisions.
        for key in value_as_dict.keys() {
            if self.dictionary.contains_key(key) {
                panic!(
                    "Key {key} is defined in {} JSON feature files more than once.",
                    self.name
                );
            }
        }

        // Merge.
        self.dictionary.extend(value_as_dict);
    }

    /// The parsed dictionary.
    pub fn dictionary(&self) -> &Dict {
        &self.dictionary
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    struct FakeResources(BTreeMap<i32, String>);

    impl DataResourceLoader for FakeResources {
        fn load_data_resource_string(&self, resource_id: i32) -> String {
            self.0.get(&resource_id).cloned().unwrap_or_default()
        }
    }

    fn resources(entries: &[(i32, &str)]) -> FakeResources {
        FakeResources(
            entries
                .iter()
                .map(|(id, text)| (*id, text.to_string()))
                .collect(),
        )
    }

    #[test]
    fn new_provider_is_empty() {
        let source = JsonFeatureProviderSource::new("api");
        assert!(source.dictionary().is_empty());
    }

    #[test]
    fn load_json_merges_dictionaries() {
        let loader = resources(&[
            (1, r#"{"a": {"x": 1}, "b": [1, 2]}"#),
            (2, r#"{"c": "value" /* comment */}"#),
        ]);
        let mut source = JsonFeatureProviderSource::new("api");
        source.load_json(1, &loader);
        source.load_json(2, &loader);
        let dictionary = source.dictionary();
        assert_eq!(3, dictionary.len());
        assert_eq!(
            Some(&Value::String("value".to_owned())),
            dictionary.get("c")
        );
        assert!(matches!(dictionary.get("a"), Some(Value::Dict(_))));
    }

    #[test]
    #[should_panic(expected = "Key a is defined in api JSON feature files more than once.")]
    fn key_collision_is_fatal() {
        let loader = resources(&[(1, r#"{"a": 1}"#), (2, r#"{"a": 2}"#)]);
        let mut source = JsonFeatureProviderSource::new("api");
        source.load_json(1, &loader);
        source.load_json(2, &loader);
    }

    #[test]
    #[should_panic(expected = "Could not load features: api")]
    fn invalid_json_is_fatal() {
        let loader = resources(&[(1, "{")]);
        let mut source = JsonFeatureProviderSource::new("api");
        source.load_json(1, &loader);
    }

    #[test]
    // The C++ CHECK(value_as_dict) prints only the name.
    #[should_panic(expected = "api")]
    fn top_level_list_is_fatal() {
        let loader = resources(&[(1, "[1]")]);
        let mut source = JsonFeatureProviderSource::new("api");
        source.load_json(1, &loader);
    }

    #[test]
    fn failed_load_keeps_the_dictionary() {
        let loader = resources(&[(1, r#"{"a": 1}"#), (2, r#"{"a": 2, "b": 3}"#)]);
        let mut source = JsonFeatureProviderSource::new("api");
        source.load_json(1, &loader);
        let before = source.dictionary().clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            source.load_json(2, &loader);
        }));
        assert!(result.is_err());
        assert_eq!(&before, source.dictionary());
    }
}
