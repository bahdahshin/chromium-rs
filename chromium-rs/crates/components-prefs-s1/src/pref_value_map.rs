// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `PrefValueMap`, from `components/prefs/pref_value_map.h`.

use crate::dotted_path::set_by_dotted_path;
use crate::{Dict, Value};
use std::collections::BTreeMap;
use std::ops::Bound;

/// A sorted map from preference names to values.
#[derive(Clone, Debug, Default)]
pub struct PrefValueMap {
    prefs: BTreeMap<String, Value>,
}

impl PrefValueMap {
    pub fn new() -> Self {
        Self::default()
    }

    /// The value for `key`, if present.
    pub fn get_value(&self, key: &str) -> Option<&Value> {
        self.prefs.get(key)
    }

    /// The value for `key` for changing, if present.
    pub fn get_value_mut(&mut self, key: &str) -> Option<&mut Value> {
        self.prefs.get_mut(key)
    }

    /// Sets the value for `key`. Returns true if the value changed.
    pub fn set_value(&mut self, key: &str, value: Value) -> bool {
        match self.prefs.get_mut(key) {
            Some(existing) => {
                if *existing == value {
                    false
                } else {
                    *existing = value;
                    true
                }
            }
            None => {
                self.prefs.insert(key.to_string(), value);
                true
            }
        }
    }

    /// Removes the value for `key`. Returns true if one was removed.
    pub fn remove_value(&mut self, key: &str) -> bool {
        self.prefs.remove(key).is_some()
    }

    pub fn clear(&mut self) {
        self.prefs.clear();
    }

    /// Removes the values whose keys start with `prefix`. Keys between
    /// `prefix` and `prefix` followed by `'\x7f'` are removed, as in C++, and
    /// later keys are kept.
    pub fn clear_with_prefix(&mut self, prefix: &str) {
        let high = format!("{prefix}\x7f");
        let doomed: Vec<String> = self
            .prefs
            .range::<str, _>((Bound::Included(prefix), Bound::Included(high.as_str())))
            .map(|(key, _)| key.clone())
            .collect();
        for key in doomed {
            self.prefs.remove(&key);
        }
    }

    /// Swaps the contents of two maps.
    pub fn swap(&mut self, other: &mut PrefValueMap) {
        std::mem::swap(&mut self.prefs, &mut other.prefs);
    }

    /// Iterates over the entries in key order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &Value)> {
        self.prefs.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.prefs.is_empty()
    }

    /// The boolean value for `key`, if present and of that type.
    pub fn get_boolean(&self, key: &str) -> Option<bool> {
        self.get_value(key)?.as_bool()
    }

    pub fn set_boolean(&mut self, key: &str, value: bool) {
        self.set_value(key, Value::Bool(value));
    }

    /// The string value for `key`, if present and of that type.
    pub fn get_string(&self, key: &str) -> Option<&str> {
        self.get_value(key)?.as_str()
    }

    pub fn set_string(&mut self, key: &str, value: &str) {
        self.set_value(key, Value::String(value.to_string()));
    }

    /// The integer value for `key`, if present and of that type.
    pub fn get_integer(&self, key: &str) -> Option<i32> {
        self.get_value(key)?.as_int()
    }

    pub fn set_integer(&mut self, key: &str, value: i32) {
        self.set_value(key, Value::Int(value));
    }

    pub fn set_double(&mut self, key: &str, value: f64) {
        self.set_value(key, Value::Double(value));
    }

    /// The keys whose values differ from those in `other`, in key order. Keys
    /// present in only one map count as differing.
    pub fn get_differing_keys(&self, other: &PrefValueMap) -> Vec<String> {
        let mut differing = Vec::new();
        let mut mine = self.prefs.iter().peekable();
        let mut theirs = other.prefs.iter().peekable();
        loop {
            match (mine.peek(), theirs.peek()) {
                (Some((my_key, my_value)), Some((their_key, their_value))) => {
                    match my_key.cmp(their_key) {
                        std::cmp::Ordering::Equal => {
                            if my_value != their_value {
                                differing.push((*my_key).clone());
                            }
                            mine.next();
                            theirs.next();
                        }
                        std::cmp::Ordering::Less => {
                            differing.push((*my_key).clone());
                            mine.next();
                        }
                        std::cmp::Ordering::Greater => {
                            differing.push((*their_key).clone());
                            theirs.next();
                        }
                    }
                }
                (Some((key, _)), None) => {
                    differing.push((*key).clone());
                    mine.next();
                }
                (None, Some((key, _))) => {
                    differing.push((*key).clone());
                    theirs.next();
                }
                (None, None) => break,
            }
        }
        differing
    }

    /// Copies the map into a dictionary. Keys with dots become nested
    /// dictionaries, as `SetByDottedPath`. A key that cannot be set this way
    /// is left out.
    pub fn as_dict(&self) -> Dict {
        let mut dictionary = Dict::new();
        for (key, value) in &self.prefs {
            set_by_dotted_path(&mut dictionary, key, value.clone());
        }
        dictionary
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_value() {
        let mut map = PrefValueMap::new();
        assert_eq!(None, map.get_value("key"));
        assert!(map.set_value("key", Value::String("test".into())));
        assert!(!map.set_value("key", Value::String("test".into())));
        assert!(map.set_value("key", Value::String("hi mom!".into())));
        assert_eq!(Some(&Value::String("hi mom!".into())), map.get_value("key"));
    }

    #[test]
    fn get_and_set_integer_value() {
        let mut map = PrefValueMap::new();
        assert!(map.set_value("key", Value::Int(5)));
        assert_eq!(Some(5), map.get_integer("key"));
        map.set_integer("key", -14);
        assert_eq!(Some(-14), map.get_integer("key"));
    }

    #[test]
    fn set_double_value() {
        let mut map = PrefValueMap::new();
        assert!(map.set_value("key", Value::Double(5.5)));
        let Some(Value::Double(result)) = map.get_value("key") else {
            panic!("expected a double");
        };
        assert!((5.5 - result).abs() < f64::EPSILON);
    }

    #[test]
    fn remove_value() {
        let mut map = PrefValueMap::new();
        assert!(!map.remove_value("key"));
        assert!(map.set_value("key", Value::String("test".into())));
        assert!(map.get_value("key").is_some());
        assert!(map.remove_value("key"));
        assert!(map.get_value("key").is_none());
        assert!(!map.remove_value("key"));
    }

    #[test]
    fn clear() {
        let mut map = PrefValueMap::new();
        assert!(map.set_value("key", Value::String("test".into())));
        assert!(map.get_value("key").is_some());
        map.clear();
        assert!(map.get_value("key").is_none());
    }

    #[test]
    fn clear_with_prefix() {
        let fill = || {
            let mut map = PrefValueMap::new();
            for key in ["a", "b", "bb", "z"] {
                assert!(map.set_value(key, Value::String("test".into())));
            }
            map
        };
        let has = |map: &PrefValueMap, key: &str| map.get_value(key).is_some();

        let mut map = fill();
        map.clear_with_prefix("b");
        assert!(has(&map, "a"));
        assert!(!has(&map, "b"));
        assert!(!has(&map, "bb"));
        assert!(has(&map, "z"));

        let mut map = fill();
        map.clear_with_prefix("z");
        assert!(has(&map, "a"));
        assert!(has(&map, "b"));
        assert!(has(&map, "bb"));
        assert!(!has(&map, "z"));

        let mut map = fill();
        map.clear_with_prefix("c");
        assert!(has(&map, "a"));
        assert!(has(&map, "b"));
        assert!(has(&map, "bb"));
        assert!(has(&map, "z"));
    }

    #[test]
    fn get_differing_keys() {
        let mut reference = PrefValueMap::new();
        assert!(reference.set_value("b", Value::String("test".into())));
        assert!(reference.set_value("c", Value::String("test".into())));
        assert!(reference.set_value("e", Value::String("test".into())));

        let mut check = PrefValueMap::new();
        assert_eq!(vec!["b", "c", "e"], reference.get_differing_keys(&check));

        assert!(check.set_value("a", Value::String("test".into())));
        assert!(check.set_value("c", Value::String("test".into())));
        assert!(check.set_value("d", Value::String("test".into())));
        assert_eq!(
            vec!["a", "b", "d", "e"],
            reference.get_differing_keys(&check)
        );
    }

    #[test]
    fn swap_two_maps() {
        let mut first_map = PrefValueMap::new();
        for key in ["a", "b", "c"] {
            assert!(first_map.set_value(key, Value::String("test".into())));
        }
        let mut second_map = PrefValueMap::new();
        for key in ["d", "e", "f"] {
            assert!(second_map.set_value(key, Value::String("test".into())));
        }
        first_map.swap(&mut second_map);
        for key in ["d", "e", "f"] {
            assert!(first_map.get_value(key).is_some());
        }
        for key in ["a", "b", "c"] {
            assert!(second_map.get_value(key).is_some());
        }
    }

    #[test]
    fn as_dict_nests_dotted_keys() {
        let mut map = PrefValueMap::new();
        map.set_integer("a.b", 1);
        let dict = map.as_dict();
        assert_eq!(
            Some(&Value::Dict(Dict::from([("b".to_string(), Value::Int(1))]))),
            dict.get("a")
        );
    }
}
