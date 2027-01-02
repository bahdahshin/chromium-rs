// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/local_state/local_state_utils_unittest.cc`.
//!
//! The C++ test registers the preferences in a `TestingPrefServiceSimple`. That
//! fixture is test-only in `components-prefs-s2`, so the preferences are given
//! directly to [`get_prefs_values_as_json`], with the store each one would have.

use chromium_base::value::{JsonOptions, Value};
use components_prefs_s1::pref_value_store::PrefStoreType;
use components_prefs_s2::pref_service::PreferenceValueAndStore;

use super::get_prefs_values_as_json;

/// The preferences of the C++ test, with their values.
fn test_prefs() -> Vec<(&'static str, &'static str)> {
    vec![
        ("valid_pref", "notallowed"),
        ("variations.anything", "allowed"),
        ("user_experience_metrics.anything", "allowed"),
        ("variation", "notallowed"),
        ("user_experience_metric", "notallowed"),
        ("anything", "notallowed"),
    ]
}

fn values() -> Vec<PreferenceValueAndStore> {
    test_prefs()
        .into_iter()
        .map(|(name, value)| PreferenceValueAndStore {
            name: name.to_string(),
            value: Value::String(value.to_string()),
            store: Some(PrefStoreType::User),
        })
        .collect()
}

fn parse(json: &str) -> Value {
    let options = JsonOptions {
        trailing_commas: true,
        ..JsonOptions::default()
    };
    match Value::from_json_with(json, options) {
        Some(value) => value,
        None => panic!("the JSON does not parse: {json}"),
    }
}

#[test]
fn unfilter_prefs() {
    // ASSERT_EQ(GetPreferencesValueAndStore().size(), prefs.size()).
    assert_eq!(values().len(), test_prefs().len());
    let Some(json) = get_prefs_values_as_json(values(), &[]) else {
        panic!("the preferences are not written");
    };
    let unfiltered = parse(&json);
    let Some(dict) = unfiltered.as_dict() else {
        panic!("the JSON is not a dictionary");
    };
    // The top-level keys of the C++ dictionary are the six preference names,
    // because a dotted name is a path. The leaves below them are the preferences.
    assert_eq!(test_prefs().len(), dict.len());
    assert_eq!(test_prefs().len(), count_leaves(dict));
}

#[test]
fn filter_prefs() {
    // ASSERT_EQ(GetPreferencesValueAndStore().size(), prefs.size()).
    assert_eq!(values().len(), test_prefs().len());
    let accepted = vec![
        "variations".to_string(),
        "user_experience_metrics".to_string(),
    ];
    let Some(json) = get_prefs_values_as_json(values(), &accepted) else {
        panic!("the preferences are not written");
    };
    let filtered = parse(&json);
    let Some(dict) = filtered.as_dict() else {
        panic!("the JSON is not a dictionary");
    };
    assert_eq!(2, dict.len());
    for dict_value in dict.values() {
        let Some(inner) = dict_value.as_dict() else {
            panic!("the value is not a dictionary");
        };
        for (key, value) in inner {
            if key == "value" {
                assert_eq!(Some("allowed"), value_as_str(value));
            } else if key == "metadata" {
                assert!(value.as_list().is_some());
            }
        }
    }
}

/// Counts the preferences of the nested dictionaries, each with a `value` key.
fn count_leaves(dict: &chromium_base::value::Dict) -> usize {
    dict.values()
        .map(|child| match child.as_dict() {
            Some(inner) if inner.contains_key("value") => 1,
            Some(inner) => count_leaves(inner),
            None => 0,
        })
        .sum()
}

fn value_as_str(value: &Value) -> Option<&str> {
    match value {
        Value::String(text) => Some(text.as_str()),
        _ => None,
    }
}
