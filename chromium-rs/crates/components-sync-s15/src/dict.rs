// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Typed reads and writes on `base::DictValue`, which is `chromium_base::value::Dict`.
//!
//! `FindInt`, `FindBool`, `FindStr`, `FindDict` and `FindList` find a value
//! only when it has that type. `FindDouble` is not needed here.

use chromium_base::value::{Dict, List, Value};

/// The lookups of `base::DictValue`.
pub trait DictExt {
    /// `FindInt`: only an integer value.
    fn find_int(&self, key: &str) -> Option<i32>;
    /// `FindBool`: only a boolean value.
    fn find_bool(&self, key: &str) -> Option<bool>;
    /// `FindStr`: only a string value.
    fn find_str(&self, key: &str) -> Option<&str>;
    /// `FindDict`: only a dictionary value.
    fn find_dict(&self, key: &str) -> Option<&Dict>;
    /// `FindList`: only a list value.
    fn find_list(&self, key: &str) -> Option<&List>;
    /// `FindDict` for update.
    fn find_dict_mut(&mut self, key: &str) -> Option<&mut Dict>;
    /// `Set`: stores the value, replacing any value under the key.
    fn set(&mut self, key: &str, value: impl Into<Value>);
    /// `Remove`: returns whether the key was there.
    fn remove_key(&mut self, key: &str) -> bool;
}

impl DictExt for Dict {
    fn find_int(&self, key: &str) -> Option<i32> {
        self.get(key).and_then(Value::as_int)
    }

    fn find_bool(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(Value::as_bool)
    }

    fn find_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Value::as_str)
    }

    fn find_dict(&self, key: &str) -> Option<&Dict> {
        self.get(key).and_then(Value::as_dict)
    }

    fn find_list(&self, key: &str) -> Option<&List> {
        self.get(key).and_then(Value::as_list)
    }

    fn find_dict_mut(&mut self, key: &str) -> Option<&mut Dict> {
        self.get_mut(key).and_then(Value::as_dict_mut)
    }

    fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.insert(key.to_string(), value.into());
    }

    fn remove_key(&mut self, key: &str) -> bool {
        self.remove(key).is_some()
    }
}
