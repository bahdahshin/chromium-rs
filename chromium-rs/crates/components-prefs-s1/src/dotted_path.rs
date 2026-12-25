// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Dotted paths in a dictionary, as `base::DictValue::FindByDottedPath` and
//! `SetByDottedPath` in `base/values.cc`. Chromium's `base` is not ported, so
//! these are small stand-ins for the calls the ports use.

use crate::{Dict, Value};

/// Splits `path` at dots, as `PathSplitter`. A final dot does not start an
/// empty component: "a." is ["a"], and "a.." is ["a", ""]. An empty path
/// has no components.
fn split_path(path: &str) -> Option<Vec<&str>> {
    if path.is_empty() {
        return None;
    }
    let mut parts: Vec<&str> = path.split('.').collect();
    if path.ends_with('.') {
        parts.pop();
    }
    Some(parts)
}

/// The value at `path`, or `None`. A component that is not a dictionary
/// stops the search.
pub fn find_by_dotted_path<'a>(dict: &'a Dict, path: &str) -> Option<&'a Value> {
    let parts = split_path(path)?;
    let (last, intermediate) = parts.split_last()?;
    let mut current = dict;
    for key in intermediate {
        match current.get(*key)? {
            Value::Dict(inner) => current = inner,
            _ => return None,
        }
    }
    current.get(*last)
}

/// Sets the value at `path`, creating missing dictionaries on the way. Returns
/// the value that was set, or `None` if an existing component is not a
/// dictionary, in which case nothing is set.
pub fn set_by_dotted_path<'a>(
    dict: &'a mut Dict,
    path: &str,
    value: Value,
) -> Option<&'a mut Value> {
    let parts = split_path(path)?;
    let (last, intermediate) = parts.split_last()?;
    let mut current = dict;
    for key in intermediate {
        let entry = current
            .entry((*key).to_string())
            .or_insert_with(|| Value::Dict(Dict::new()));
        match entry {
            Value::Dict(inner) => current = inner,
            _ => return None,
        }
    }
    let slot = current.entry((*last).to_string()).or_insert(Value::Null);
    *slot = value;
    Some(slot)
}

/// The value at `path` for changing, as [`find_by_dotted_path`].
pub fn find_by_dotted_path_mut<'a>(dict: &'a mut Dict, path: &str) -> Option<&'a mut Value> {
    let parts = split_path(path)?;
    let (last, intermediate) = parts.split_last()?;
    let mut current = dict;
    for key in intermediate {
        match current.get_mut(*key)? {
            Value::Dict(inner) => current = inner,
            _ => return None,
        }
    }
    current.get_mut(*last)
}

/// Removes the value at `path` and returns it, as `ExtractByDottedPath`. A
/// dictionary that becomes empty is removed too. Returns `None`, and removes
/// nothing, if there is no value at `path`.
pub fn extract_by_dotted_path(dict: &mut Dict, path: &str) -> Option<Value> {
    let parts = split_path(path)?;
    let (last, intermediate) = parts.split_last()?;
    extract_parts(dict, intermediate, last)
}

fn extract_parts(dict: &mut Dict, intermediate: &[&str], last: &str) -> Option<Value> {
    match intermediate.split_first() {
        None => dict.remove(last),
        Some((first, rest)) => {
            let Value::Dict(inner) = dict.get_mut(*first)? else {
                return None;
            };
            let extracted = extract_parts(inner, rest, last)?;
            if inner.is_empty() {
                dict.remove(*first);
            }
            Some(extracted)
        }
    }
}

/// Removes the value at `path`. Returns whether there was one.
pub fn remove_by_dotted_path(dict: &mut Dict, path: &str) -> bool {
    extract_by_dotted_path(dict, path).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_and_finds_nested_values() {
        let mut dict = Dict::new();
        set_by_dotted_path(&mut dict, "a.b.c", Value::Int(3));
        assert_eq!(Some(&Value::Int(3)), find_by_dotted_path(&dict, "a.b.c"));
        assert!(find_by_dotted_path(&dict, "a.b").is_some());
    }

    #[test]
    fn a_non_dictionary_component_stops_setting() {
        let mut dict = Dict::new();
        set_by_dotted_path(&mut dict, "a", Value::Int(1));
        assert!(set_by_dotted_path(&mut dict, "a.b", Value::Int(2)).is_none());
        assert_eq!(Some(&Value::Int(1)), dict.get("a"));
        assert_eq!(None, find_by_dotted_path(&dict, "a.b"));
    }

    #[test]
    fn trailing_dot_names_the_component_before_it() {
        let mut dict = Dict::new();
        set_by_dotted_path(&mut dict, "a.", Value::Bool(true));
        assert_eq!(Some(&Value::Bool(true)), dict.get("a"));
    }

    #[test]
    fn removing_prunes_empty_dictionaries() {
        let mut dict = Dict::new();
        set_by_dotted_path(&mut dict, "a.b.c", Value::Int(1));
        set_by_dotted_path(&mut dict, "a.x", Value::Int(2));
        assert!(remove_by_dotted_path(&mut dict, "a.b.c"));
        assert_eq!(
            Some(&Value::Int(2)),
            dict.get("a").and_then(|a| match a {
                Value::Dict(d) => d.get("x"),
                _ => None,
            })
        );
        assert!(remove_by_dotted_path(&mut dict, "a.x"));
        assert!(dict.is_empty());
        assert!(!remove_by_dotted_path(&mut dict, "a.x"));
    }

    #[test]
    fn mutable_find_changes_the_value() {
        let mut dict = Dict::new();
        set_by_dotted_path(&mut dict, "a.b", Value::Int(1));
        if let Some(value) = find_by_dotted_path_mut(&mut dict, "a.b") {
            *value = Value::Int(9);
        }
        assert_eq!(Some(&Value::Int(9)), find_by_dotted_path(&dict, "a.b"));
    }

    #[test]
    fn empty_path_has_no_value() {
        let mut dict = Dict::new();
        assert!(set_by_dotted_path(&mut dict, "", Value::Null).is_none());
        assert_eq!(None, find_by_dotted_path(&dict, ""));
    }
}
