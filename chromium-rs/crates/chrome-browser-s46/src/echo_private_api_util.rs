// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/chromeos/extensions/echo_private/echo_private_api_util.{h,cc}`.

use ash_constants_s2::ash_pref_names::ECHO_CHECKED_OFFERS;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// `chromeos::echo_offer::RegisterPrefs()`: registers the EchoCheckedOffers
/// dictionary in Local State.
pub fn register_prefs(registry: &PrefRegistrySimple) {
    registry.register_dictionary_pref(ECHO_CHECKED_OFFERS, NO_REGISTRATION_FLAGS);
}

/// `chromeos::echo_offer::RemoveEmptyValueDicts()`: removes the dictionaries of
/// `dict` that are empty, after their own empty dictionaries are removed. Empty
/// lists are kept.
pub fn remove_empty_value_dicts(dict: &mut Dict) {
    dict.retain(|_, value| match value {
        Value::Dict(sub_dict) => {
            remove_empty_value_dicts(sub_dict);
            !sub_dict.is_empty()
        }
        _ => true,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict_of(pairs: Vec<(&str, Value)>) -> Dict {
        pairs
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect()
    }

    #[test]
    fn removes_nested_empty_dicts_and_keeps_empty_lists() {
        let mut dict = dict_of(vec![
            ("empty", Value::Dict(Dict::new())),
            (
                "nested",
                Value::Dict(dict_of(vec![("inner", Value::Dict(Dict::new()))])),
            ),
            ("list", Value::List(Vec::new())),
            ("text", Value::from("kept")),
            (
                "mixed",
                Value::Dict(dict_of(vec![
                    ("empty", Value::Dict(Dict::new())),
                    ("value", Value::from(1)),
                ])),
            ),
        ]);
        remove_empty_value_dicts(&mut dict);
        let expected = dict_of(vec![
            ("list", Value::List(Vec::new())),
            ("text", Value::from("kept")),
            (
                "mixed",
                Value::Dict(dict_of(vec![("value", Value::from(1))])),
            ),
        ]);
        assert_eq!(dict, expected);
    }
}
