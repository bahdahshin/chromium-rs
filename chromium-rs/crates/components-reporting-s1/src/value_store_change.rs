// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/value_store/value_store_change.h` and `.cc`.

use std::collections::BTreeMap;

use chromium_base::value::Value;

/// `value_store::ValueStoreChangeList`.
pub type ValueStoreChangeList = Vec<ValueStoreChange>;

/// `value_store::ValueStoreChange`: a change to a setting. `None` means that
/// the setting had no value before, or has none after the change.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ValueStoreChange {
    pub key: String,
    pub old_value: Option<Value>,
    pub new_value: Option<Value>,
}

impl ValueStoreChange {
    /// Creates a change of the setting `key`.
    pub fn new(key: impl Into<String>, old_value: Option<Value>, new_value: Option<Value>) -> Self {
        Self {
            key: key.into(),
            old_value,
            new_value,
        }
    }

    /// Converts a list of changes into a dictionary of the form
    /// `{ "foo": { "oldValue": "bar", "newValue": "baz" } }`. A later change
    /// of the same key replaces an earlier one.
    pub fn to_value(changes: ValueStoreChangeList) -> Value {
        let mut changes_dict: BTreeMap<String, Value> = BTreeMap::new();
        for change in changes {
            let mut change_dict: BTreeMap<String, Value> = BTreeMap::new();
            if let Some(old_value) = change.old_value {
                change_dict.insert("oldValue".to_string(), old_value);
            }
            if let Some(new_value) = change.new_value {
                change_dict.insert("newValue".to_string(), new_value);
            }
            changes_dict.insert(change.key, Value::Dict(change_dict));
        }
        Value::Dict(changes_dict)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_value() {
        let changes: ValueStoreChangeList = vec![
            ValueStoreChange::new("foo", None, Some(Value::from("bar"))),
            ValueStoreChange::new("baz", Some(Value::from("qux")), None),
        ];

        let mut expected_foo = BTreeMap::new();
        expected_foo.insert("newValue".to_string(), Value::from("bar"));
        let mut expected_baz = BTreeMap::new();
        expected_baz.insert("oldValue".to_string(), Value::from("qux"));
        let mut expected = BTreeMap::new();
        expected.insert("foo".to_string(), Value::Dict(expected_foo));
        expected.insert("baz".to_string(), Value::Dict(expected_baz));

        assert_eq!(ValueStoreChange::to_value(changes), Value::Dict(expected));
    }

    #[test]
    fn to_value_later_change_of_same_key_replaces_earlier() {
        let changes: ValueStoreChangeList = vec![
            ValueStoreChange::new("foo", None, Some(Value::from("a"))),
            ValueStoreChange::new("foo", None, Some(Value::from("b"))),
        ];
        let mut expected_foo = BTreeMap::new();
        expected_foo.insert("newValue".to_string(), Value::from("b"));
        let mut expected = BTreeMap::new();
        expected.insert("foo".to_string(), Value::Dict(expected_foo));
        assert_eq!(ValueStoreChange::to_value(changes), Value::Dict(expected));
    }
}
