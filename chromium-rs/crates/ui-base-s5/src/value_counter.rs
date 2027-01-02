// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions::ValueCounter`: counts equal `base::Value`s.

use chromium_base::value::Value;

struct Entry {
    value: Value,
    count: i32,
}

/// Counts values, with equal values sharing one entry.
#[derive(Default)]
pub struct ValueCounter {
    entries: Vec<Entry>,
    total_count: usize,
}

impl ValueCounter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `value`. Returns true if no equal value was counted before, in which
    /// case a copy of `value` is kept.
    pub fn add(&mut self, value: &Value) -> bool {
        self.total_count += 1;
        for entry in &mut self.entries {
            if entry.value == *value {
                entry.count += 1;
                return false;
            }
        }
        self.entries.push(Entry {
            value: value.clone(),
            count: 1,
        });
        true
    }

    /// Removes `value`. Returns true if it removed the last value equal to it.
    pub fn remove(&mut self, value: &Value) -> bool {
        let Some(index) = self.entries.iter().position(|e| e.value == *value) else {
            return false;
        };
        self.total_count -= 1;
        let Some(entry) = self.entries.get_mut(index) else {
            return false;
        };
        entry.count -= 1;
        if entry.count == 0 {
            // `swap_remove` moves the last entry into this slot, as `std::swap`
            // with `back()` and `pop_back()` does in C++.
            self.entries.swap_remove(index);
            return true;
        }
        false
    }

    /// Returns true if no value is counted.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the number of values counted, including duplicates.
    pub fn total_count(&self) -> usize {
        self.total_count
    }

    /// Returns the number of distinct values counted.
    pub fn distinct_count(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Value {
        Value::List(Vec::new())
    }

    fn dict() -> Value {
        Value::Dict(Default::default())
    }

    #[test]
    fn test_adding_same_value() {
        let mut vc = ValueCounter::new();
        let value = list();
        assert!(vc.add(&value));
        assert!(!vc.add(&value));
    }

    #[test]
    fn test_adding_different_value() {
        let mut vc = ValueCounter::new();
        assert!(vc.add(&list()));
        assert!(vc.add(&dict()));
    }

    #[test]
    fn test_removing_same_value() {
        let mut vc = ValueCounter::new();
        let value = list();
        vc.add(&value);
        vc.add(&value);
        assert_eq!(2, vc.total_count());
        assert_eq!(1, vc.distinct_count());
        assert!(!vc.remove(&value));
        assert_eq!(1, vc.total_count());
        assert!(vc.remove(&value));
        assert!(!vc.remove(&value));
        assert_eq!(0, vc.total_count());
    }

    #[test]
    fn test_re_adding_same_value() {
        let mut vc = ValueCounter::new();
        let value = list();
        assert!(!vc.remove(&value));
        assert!(vc.add(&value));
        assert!(vc.remove(&value));
        assert!(vc.add(&value));
        assert!(vc.remove(&value));
        assert!(!vc.remove(&value));
    }

    #[test]
    fn test_is_empty() {
        let mut vc = ValueCounter::new();
        let value1 = list();
        let value2 = dict();
        assert!(vc.is_empty());
        vc.add(&value1);
        assert!(!vc.is_empty());
        vc.remove(&value1);
        assert!(vc.is_empty());
        vc.add(&value1);
        vc.add(&value2);
        assert!(!vc.is_empty());
        vc.remove(&value1);
        assert!(!vc.is_empty());
        vc.remove(&value2);
        assert!(vc.is_empty());
    }
}
