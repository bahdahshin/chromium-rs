// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The dotted-path functions of `base::DictValue` (`base/values.cc`):
//! `FindByDottedPath`, `SetByDottedPath` and the `Find*ByDottedPath` helpers.
//! chromium-base does not have them, so they are here.
//!
//! A path is split on every `.`. A trailing `.` ends the path, so `"a."` is
//! the key `"a"`, and empty pieces in the middle are keys of their own, as in
//! `PathSplitter`.

use chromium_base::value::{Dict, List, Value};

/// `PathSplitter` in `base/values.cc`.
struct PathSplitter<'a> {
    path: &'a str,
    pos: usize,
}

impl<'a> PathSplitter<'a> {
    fn new(path: &'a str) -> Self {
        Self { path, pos: 0 }
    }

    fn has_next(&self) -> bool {
        self.pos < self.path.len()
    }

    /// `PathSplitter::Next`. C++ requires `HasNext()`. Without it, this returns
    /// an empty piece, as the release build of C++ does.
    fn next(&mut self) -> &'a str {
        let start = self.pos;
        let rest = &self.path[start..];
        match rest.find('.') {
            None => {
                self.pos = self.path.len();
                rest
            }
            Some(i) => {
                self.pos = start + i + 1;
                &rest[..i]
            }
        }
    }
}

/// `DictValue::FindByDottedPath(path) const`.
pub(crate) fn find_by_dotted_path<'a>(dict: &'a Dict, path: &str) -> Option<&'a Value> {
    let mut current: &Dict = dict;
    let mut splitter = PathSplitter::new(path);
    loop {
        let value = current.get(splitter.next());
        if !splitter.has_next() {
            return value;
        }
        current = value?.as_dict()?;
    }
}

/// `DictValue::FindByDottedPath(path)`.
pub(crate) fn find_by_dotted_path_mut<'a>(dict: &'a mut Dict, path: &str) -> Option<&'a mut Value> {
    let mut current = dict;
    let mut splitter = PathSplitter::new(path);
    loop {
        let key = splitter.next();
        let cur = current;
        if !splitter.has_next() {
            return cur.get_mut(key);
        }
        let value = cur.get_mut(key)?;
        current = value.as_dict_mut()?;
    }
}

/// `DictValue::SetByDottedPath(path, value)`. A missing piece on the way is
/// made as an empty dictionary. If a piece on the way is a value that is not
/// a dictionary, nothing is set and `None` is returned, as C++ returns null.
pub(crate) fn set_by_dotted_path<'a>(
    dict: &'a mut Dict,
    path: &str,
    value: Value,
) -> Option<&'a mut Value> {
    let mut current = dict;
    let mut splitter = PathSplitter::new(path);
    let mut value = Some(value);
    loop {
        let key = splitter.next();
        let cur = current;
        if !splitter.has_next() {
            let slot = cur.entry(key.to_owned()).or_insert(Value::Null);
            *slot = value.take()?;
            return Some(slot);
        }
        if !cur.contains_key(key) {
            cur.insert(key.to_owned(), Value::Dict(Dict::new()));
        }
        current = cur.get_mut(key)?.as_dict_mut()?;
    }
}

/// `ListValue` access for `Value`: `GetIfList` on a mutable value.
pub(crate) fn as_list_mut(value: &mut Value) -> Option<&mut List> {
    match value {
        Value::List(list) => Some(list),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Dict {
        let mut inner = Dict::new();
        inner.insert("leaf".to_owned(), Value::Int(3));
        let mut outer = Dict::new();
        outer.insert("inner".to_owned(), Value::Dict(inner));
        outer.insert("text".to_owned(), Value::String("t".to_owned()));
        outer
    }

    #[test]
    fn find_follows_dots() {
        let dict = sample();
        assert_eq!(
            find_by_dotted_path(&dict, "inner.leaf"),
            Some(&Value::Int(3))
        );
        assert_eq!(find_by_dotted_path(&dict, "inner.missing"), None);
        assert_eq!(find_by_dotted_path(&dict, "text.leaf"), None);
    }

    #[test]
    fn trailing_dot_is_ignored() {
        let dict = sample();
        assert_eq!(
            find_by_dotted_path(&dict, "text."),
            Some(&Value::String("t".to_owned()))
        );
    }

    #[test]
    fn set_creates_missing_dictionaries() {
        let mut dict = Dict::new();
        set_by_dotted_path(&mut dict, "a.b.c", Value::Bool(true));
        assert_eq!(
            find_by_dotted_path(&dict, "a.b.c"),
            Some(&Value::Bool(true))
        );
        assert!(matches!(dict.get("a"), Some(Value::Dict(_))));
    }

    #[test]
    fn set_through_a_non_dictionary_fails_and_changes_nothing() {
        let mut dict = sample();
        let before = dict.clone();
        assert!(set_by_dotted_path(&mut dict, "text.x", Value::Int(1)).is_none());
        assert_eq!(dict, before);
    }

    #[test]
    fn empty_middle_piece_is_a_key() {
        let mut dict = Dict::new();
        set_by_dotted_path(&mut dict, "a..b", Value::Int(7));
        assert_eq!(find_by_dotted_path(&dict, "a..b"), Some(&Value::Int(7)));
    }
}
