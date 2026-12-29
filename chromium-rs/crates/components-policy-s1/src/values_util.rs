// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for the component policy values.
//!
//! Ports `components/policy/core/common/values_util.h` and `.cc`.

use crate::policy_namespace::PolicyNamespace;
use chromium_base::hash::hash_ints64;
use chromium_base::value::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};

/// A map that represents component policy values as downloaded by the server.
/// The key is the component, represented as a `PolicyNamespace`, for example a
/// Chrome extension. The value is a JSON value in the format understood by the
/// component policy store.
///
/// The C++ uses a `base::flat_map`, which is a sorted map. Here it is a
/// `BTreeMap`, which has the same order.
pub type ComponentPolicyMap = BTreeMap<PolicyNamespace, Value>;

/// Converts a list of strings to a set of strings. Returns an empty set if
/// `value` is not set. Non-string items are ignored.
pub fn value_to_string_set(value: Option<&Value>) -> BTreeSet<String> {
    match value {
        Some(Value::List(items)) => items
            .iter()
            .filter_map(|item| match item {
                Value::String(text) => Some(text.clone()),
                _ => None,
            })
            .collect(),
        _ => BTreeSet::new(),
    }
}

/// Returns a copy of the provided map.
pub fn copy_component_policy_map(map: &ComponentPolicyMap) -> ComponentPolicyMap {
    map.clone()
}

/// Returns a hash for the given value. The type is mixed into the hash, so that
/// `0.0`, `0` and `false` hash differently.
pub fn policy_value_hash(value: &Value) -> usize {
    policy_value_hash_u64(value) as usize
}

/// The numbers of `base::Value::Type` in the C++, which the hash mixes in.
fn type_number(value: &Value) -> u64 {
    match value {
        Value::Null => 0,
        Value::Bool(_) => 1,
        Value::Int(_) => 2,
        Value::Double(_) => 3,
        Value::String(_) => 4,
        Value::Dict(_) => 6,
        Value::List(_) => 7,
    }
}

fn policy_value_hash_u64(value: &Value) -> u64 {
    // Mixes the type number with the original seed of each type.
    let type_val = type_number(value);
    match value {
        Value::Dict(dict) => {
            let mut hash = hash_ints64(type_val, 0x3e53_0635_6776_11c0);
            for (key, dict_val) in dict {
                hash = hash_ints64(hash, fast_hash(key));
                hash = hash_ints64(hash, policy_value_hash_u64(dict_val));
            }
            hash
        }
        Value::List(items) => {
            let mut hash = hash_ints64(type_val, 0x6d2c_1860_e698_1440);
            for element in items {
                hash = hash_ints64(hash, policy_value_hash_u64(element));
            }
            hash
        }
        Value::Null => hash_ints64(type_val, 0x37e2_3a48_e891_39d0),
        Value::Bool(b) => hash_ints64(type_val, u64::from(*b)),
        Value::Int(n) => hash_ints64(type_val, i64::from(*n) as u64),
        // Like libstdc++, both zeros hash to 0.
        Value::Double(d) => hash_ints64(type_val, if *d == 0.0 { 0 } else { d.to_bits() }),
        Value::String(text) => hash_ints64(type_val, fast_hash(text)),
    }
}

/// Hashes a string. The C++ uses `base::FastHash`, which is not in this crate,
/// so the standard library hasher is used. Only equal and unequal strings are
/// relied on.
fn fast_hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Dict;

    fn string_set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    // The C++ tests also add a `base::Value` of type BINARY, which `Value` does
    // not have. The other items are the same.

    #[test]
    fn convert() {
        let value = Value::List(vec![Value::from("1"), Value::from("2"), Value::from("3")]);
        assert_eq!(
            string_set(&["1", "2", "3"]),
            value_to_string_set(Some(&value))
        );
    }

    #[test]
    fn skip_invalid_item() {
        let value = Value::List(vec![
            Value::from("1"),
            Value::Null,
            Value::from(0),
            Value::from(true),
            Value::List(vec![]),
            Value::Dict(Dict::new()),
            Value::from("2"),
            Value::from("3"),
            Value::from(""),
        ]);
        assert_eq!(
            string_set(&["1", "2", "3", ""]),
            value_to_string_set(Some(&value))
        );
    }

    #[test]
    fn invalid_values() {
        // The C++ also has a BINARY value here, which `Value` does not have.
        let values = [
            None,
            Some(Value::Null),
            Some(Value::from(0)),
            Some(Value::from(true)),
            Some(Value::List(vec![])),
            Some(Value::Dict(Dict::new())),
            Some(Value::from("")),
            Some(Value::from("a")),
            Some(Value::from("0")),
        ];
        for value in &values {
            assert_eq!(BTreeSet::new(), value_to_string_set(value.as_ref()));
        }
    }

    #[test]
    fn hash() {
        // Simple types.
        assert_ne!(
            policy_value_hash(&Value::from(true)),
            policy_value_hash(&Value::from(false))
        );
        assert_eq!(
            policy_value_hash(&Value::from(true)),
            policy_value_hash(&Value::from(true))
        );
        assert_ne!(
            policy_value_hash(&Value::from(0)),
            policy_value_hash(&Value::from(1))
        );
        assert_eq!(
            policy_value_hash(&Value::from(1)),
            policy_value_hash(&Value::from(1))
        );
        assert_ne!(
            policy_value_hash(&Value::Double(1.0)),
            policy_value_hash(&Value::Double(2.0))
        );
        assert_eq!(
            policy_value_hash(&Value::Double(1.0)),
            policy_value_hash(&Value::Double(1.0))
        );
        assert_ne!(
            policy_value_hash(&Value::from("foo")),
            policy_value_hash(&Value::from("bar"))
        );
        assert_eq!(
            policy_value_hash(&Value::from("foo")),
            policy_value_hash(&Value::from("foo"))
        );

        // Lists.
        let list1 = Value::List(vec![Value::from(1), Value::from("foo")]);
        let list2 = Value::List(vec![Value::from(1), Value::from("foo")]);
        let list3 = Value::List(vec![Value::from(1), Value::from("bar")]);
        assert_eq!(policy_value_hash(&list1), policy_value_hash(&list2));
        assert_ne!(policy_value_hash(&list2), policy_value_hash(&list3));
        let list4 = Value::List(vec![Value::from(1), Value::from("foo")]);
        let list5 = Value::List(vec![Value::from("foo"), Value::from(1)]);
        assert_ne!(policy_value_hash(&list4), policy_value_hash(&list5));

        // Dictionaries.
        let dict1 = Value::Dict(Dict::from([
            (String::from("foo"), Value::from(1)),
            (String::from("bar"), Value::from("baz")),
        ]));
        let dict2 = dict1.clone();
        let dict3 = Value::Dict(Dict::from([
            (String::from("foo"), Value::from(1)),
            (String::from("bar"), Value::from("qux")),
        ]));
        let dict4 = Value::Dict(Dict::from([(String::from("foo"), Value::from(1))]));
        let dict5 = Value::Dict(Dict::from([(String::from("bar"), Value::from(1))]));
        assert_eq!(policy_value_hash(&dict1), policy_value_hash(&dict2));
        assert_ne!(policy_value_hash(&dict2), policy_value_hash(&dict3));
        assert_ne!(policy_value_hash(&dict4), policy_value_hash(&dict5));

        // Nested values.
        let nested_list1 = Value::List(vec![Value::Dict(Dict::from([(
            String::from("key"),
            Value::from("value"),
        )]))]);
        let nested_list2 = nested_list1.clone();
        let nested_list3 = Value::List(vec![Value::Dict(Dict::from([(
            String::from("key"),
            Value::from("other_value"),
        )]))]);
        assert_eq!(
            policy_value_hash(&nested_list1),
            policy_value_hash(&nested_list2)
        );
        assert_ne!(
            policy_value_hash(&nested_list2),
            policy_value_hash(&nested_list3)
        );

        // Distinct hashes for different empty and zero values.
        let distinct_values = [
            Value::from(0),
            Value::Double(0.0),
            Value::Null,
            Value::from(""),
            Value::from("0"),
            Value::Dict(Dict::new()),
            Value::List(vec![]),
            Value::from(false),
        ];
        for (i, first) in distinct_values.iter().enumerate() {
            for (j, second) in distinct_values.iter().enumerate().skip(i + 1) {
                assert_ne!(
                    policy_value_hash(first),
                    policy_value_hash(second),
                    "Index {i} vs {j}"
                );
            }
        }
    }
}
