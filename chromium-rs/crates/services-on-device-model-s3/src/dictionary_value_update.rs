// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/preferences/public/cpp/dictionary_value_update.h` and `.cc`.
//!
//! `DictionaryValueUpdate` is a view of a dictionary that reports every change
//! to a callback, with the path of the changed key. C++ returns child views as
//! `unique_ptr`s that point into the dictionary. Here a child borrows from its
//! parent, so the borrow checker enforces what the C++ header asks the caller
//! to keep in mind.

use std::rc::Rc;

use chromium_base::value::{Dict, List, Value};

use crate::dotted_path::{
    as_list_mut, find_by_dotted_path, find_by_dotted_path_mut, set_by_dotted_path,
};

/// `DictionaryValueUpdate::UpdateCallback`: gets the path of a changed key.
pub type UpdateCallback = Rc<dyn Fn(Vec<String>)>;

/// `prefs::DictionaryValueUpdate`.
pub struct DictionaryValueUpdate<'a> {
    report_update: UpdateCallback,
    value: &'a mut Dict,
    path: Vec<String>,
}

/// `DictionaryValueUpdate::SplitPath`: splits on `.`, trims ASCII whitespace
/// from each piece, and drops the pieces that are empty after trimming. The C++
/// `base::SplitStringPiece` with `TRIM_WHITESPACE` uses `kWhitespaceASCII` for
/// a `std::string`, so no Unicode whitespace is trimmed.
fn split_path(path: &str) -> Vec<&str> {
    path.split('.')
        .map(|piece| {
            piece
                .trim_matches(|c: char| matches!(c, '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' '))
        })
        .filter(|piece| !piece.is_empty())
        .collect()
}

/// `DictionaryValueUpdate::ConcatPath`.
fn concat_path(base_path: &[String], path: &[&str]) -> Vec<String> {
    let mut full_path = base_path.to_vec();
    full_path.extend(path.iter().map(|piece| (*piece).to_owned()));
    full_path
}

impl<'a> DictionaryValueUpdate<'a> {
    /// `DictionaryValueUpdate::DictionaryValueUpdate`.
    pub fn new(report_update: UpdateCallback, value: &'a mut Dict, path: Vec<String>) -> Self {
        Self {
            report_update,
            value,
            path,
        }
    }

    /// `DictionaryValueUpdate::HasKey`.
    pub fn has_key(&self, key: &str) -> bool {
        self.value.contains_key(key)
    }

    /// `DictionaryValueUpdate::size`.
    pub fn size(&self) -> usize {
        self.value.len()
    }

    /// `DictionaryValueUpdate::empty`.
    pub fn is_empty(&self) -> bool {
        self.value.is_empty()
    }

    /// `DictionaryValueUpdate::Clear`. Nothing is reported if the dictionary
    /// is already empty.
    pub fn clear(&mut self) {
        if self.is_empty() {
            return;
        }
        self.record_split_path(&[]);
        self.value.clear();
    }

    /// `DictionaryValueUpdate::Set`. Nothing is reported if the value is
    /// already there. If a piece on the way is not a dictionary, the path is
    /// reported and nothing is set, as in C++.
    pub fn set(&mut self, path: &str, in_value: Value) {
        let unchanged = find_by_dotted_path(self.value, path).is_some_and(|old| *old == in_value);
        if unchanged {
            return;
        }
        self.record_path(path);
        set_by_dotted_path(self.value, path, in_value);
    }

    /// `DictionaryValueUpdate::SetBoolean`.
    pub fn set_boolean(&mut self, path: &str, in_value: bool) {
        self.set(path, Value::Bool(in_value));
    }

    /// `DictionaryValueUpdate::SetInteger`.
    pub fn set_integer(&mut self, path: &str, in_value: i32) {
        self.set(path, Value::Int(in_value));
    }

    /// `DictionaryValueUpdate::SetDouble`. `base::Value(double)` stores 0.0 for
    /// NaN and the infinities, so this does too.
    pub fn set_double(&mut self, path: &str, in_value: f64) {
        let stored = if in_value.is_finite() { in_value } else { 0.0 };
        self.set(path, Value::Double(stored));
    }

    /// `DictionaryValueUpdate::SetString(string_view)`.
    pub fn set_string(&mut self, path: &str, in_value: &str) {
        self.set(path, Value::String(in_value.to_owned()));
    }

    /// `DictionaryValueUpdate::SetString(const std::u16string&)`. Invalid UTF-16
    /// is replaced with U+FFFD, as the C++ conversion does.
    pub fn set_string_utf16(&mut self, path: &str, in_value: &[u16]) {
        self.set(path, Value::String(String::from_utf16_lossy(in_value)));
    }

    /// `DictionaryValueUpdate::SetDictionary`. Returns `None` only if a piece
    /// on the way is not a dictionary, where C++ returns a null pointer.
    pub fn set_dictionary(
        &mut self,
        path: &str,
        in_value: Dict,
    ) -> Option<DictionaryValueUpdate<'_>> {
        self.record_path(path);
        let report_update = Rc::clone(&self.report_update);
        let child_path = concat_path(&self.path, &split_path(path));
        let dictionary_value =
            set_by_dotted_path(self.value, path, Value::Dict(in_value))?.as_dict_mut()?;
        Some(DictionaryValueUpdate::new(
            report_update,
            dictionary_value,
            child_path,
        ))
    }

    /// `DictionaryValueUpdate::SetKey`: like `Set`, without the special treatment
    /// of `.`. Returns the value that is now stored under `key`.
    pub fn set_key(&mut self, key: &str, value: Value) -> Option<&mut Value> {
        let unchanged = self.value.get(key).is_some_and(|found| *found == value);
        if unchanged {
            return self.value.get_mut(key);
        }
        self.record_key(key);
        let slot = self.value.entry(key.to_owned()).or_insert(Value::Null);
        *slot = value;
        Some(slot)
    }

    /// `DictionaryValueUpdate::SetWithoutPathExpansion`.
    pub fn set_without_path_expansion(&mut self, key: &str, in_value: Value) {
        let unchanged = self.value.get(key).is_some_and(|old| *old == in_value);
        if unchanged {
            return;
        }
        self.record_key(key);
        self.value.insert(key.to_owned(), in_value);
    }

    /// `DictionaryValueUpdate::SetDictionaryWithoutPathExpansion`. The value is
    /// stored under `path` as one key. Returns `None` only if the stored value
    /// is not a dictionary, which cannot happen after it was just stored.
    pub fn set_dictionary_without_path_expansion(
        &mut self,
        path: &str,
        in_value: Dict,
    ) -> Option<DictionaryValueUpdate<'_>> {
        self.record_key(path);
        let report_update = Rc::clone(&self.report_update);
        let mut full_path = self.path.clone();
        full_path.push(path.to_owned());
        self.value.insert(path.to_owned(), Value::Dict(in_value));
        let dictionary_value = self.value.get_mut(path)?.as_dict_mut()?;
        Some(DictionaryValueUpdate::new(
            report_update,
            dictionary_value,
            full_path,
        ))
    }

    /// `DictionaryValueUpdate::GetBoolean`.
    pub fn get_boolean(&self, path: &str) -> Option<bool> {
        find_by_dotted_path(self.value, path)?.as_bool()
    }

    /// `DictionaryValueUpdate::GetInteger`.
    pub fn get_integer(&self, path: &str) -> Option<i32> {
        find_by_dotted_path(self.value, path)?.as_int()
    }

    /// `DictionaryValueUpdate::GetDouble`. Whole numbers are accepted too.
    pub fn get_double(&self, path: &str) -> Option<f64> {
        find_by_dotted_path(self.value, path)?.as_double()
    }

    /// `DictionaryValueUpdate::GetString`.
    pub fn get_string(&self, path: &str) -> Option<String> {
        find_by_dotted_path(self.value, path)?
            .as_str()
            .map(str::to_owned)
    }

    /// `DictionaryValueUpdate::GetDictionary(path, const DictValue**)`.
    pub fn get_dictionary(&self, path: &str) -> Option<&Dict> {
        find_by_dotted_path(self.value, path)?.as_dict()
    }

    /// `DictionaryValueUpdate::GetDictionary(path, unique_ptr<DictionaryValueUpdate>*)`.
    pub fn get_dictionary_update(&mut self, path: &str) -> Option<DictionaryValueUpdate<'_>> {
        let report_update = Rc::clone(&self.report_update);
        let child_path = concat_path(&self.path, &split_path(path));
        let dictionary_value = find_by_dotted_path_mut(self.value, path)?.as_dict_mut()?;
        Some(DictionaryValueUpdate::new(
            report_update,
            dictionary_value,
            child_path,
        ))
    }

    /// `DictionaryValueUpdate::GetDictionaryWithoutPathExpansion`.
    pub fn get_dictionary_update_without_path_expansion(
        &mut self,
        key: &str,
    ) -> Option<DictionaryValueUpdate<'_>> {
        let report_update = Rc::clone(&self.report_update);
        let mut full_path = self.path.clone();
        full_path.push(key.to_owned());
        let dictionary_value = self.value.get_mut(key)?.as_dict_mut()?;
        Some(DictionaryValueUpdate::new(
            report_update,
            dictionary_value,
            full_path,
        ))
    }

    /// `DictionaryValueUpdate::GetListWithoutPathExpansion`. The key is reported
    /// even when there is no list under it, as in C++.
    pub fn get_list_without_path_expansion(&mut self, key: &str) -> Option<&mut List> {
        self.record_key(key);
        as_list_mut(self.value.get_mut(key)?)
    }

    /// `DictionaryValueUpdate::Remove`. The path is reported only if something
    /// was removed.
    pub fn remove(&mut self, path: &str) -> bool {
        let (parent, last) = match path.rfind('.') {
            Some(i) => (path.get(..i), path.get(i + 1..).unwrap_or_default()),
            None => (None, path),
        };
        let removed = match parent {
            Some(parent) => {
                match find_by_dotted_path_mut(self.value, parent).and_then(Value::as_dict_mut) {
                    Some(current) => current.remove(last).is_some(),
                    None => return false,
                }
            }
            None => self.value.remove(last).is_some(),
        };
        if removed {
            self.record_path(path);
        }
        removed
    }

    /// `DictionaryValueUpdate::RemoveWithoutPathExpansion`. Returns the removed
    /// value. The key is reported only if something was removed.
    pub fn remove_without_path_expansion(&mut self, key: &str) -> Option<Value> {
        let removed = self.value.remove(key)?;
        self.record_key(key);
        Some(removed)
    }

    /// `DictionaryValueUpdate::AsDict`. The whole dictionary is reported as
    /// changed, because the caller may change any part of it.
    pub fn as_dict(&mut self) -> &mut Dict {
        self.record_split_path(&[]);
        self.value
    }

    /// `DictionaryValueUpdate::AsConstDict`.
    pub fn as_const_dict(&self) -> &Dict {
        self.value
    }

    /// `DictionaryValueUpdate::RecordKey`.
    fn record_key(&self, key: &str) {
        self.record_split_path(&[key]);
    }

    /// `DictionaryValueUpdate::RecordPath`.
    fn record_path(&self, path: &str) {
        self.record_split_path(&split_path(path));
    }

    /// `DictionaryValueUpdate::RecordSplitPath`.
    fn record_split_path(&self, path: &[&str]) {
        (*self.report_update)(concat_path(&self.path, path));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Collects every report, as the callback that the pref service gives.
    #[derive(Clone, Default)]
    struct Reports(Rc<RefCell<Vec<Vec<String>>>>);

    impl Reports {
        fn callback(&self) -> UpdateCallback {
            let reports = self.0.clone();
            Rc::new(move |path| reports.borrow_mut().push(path))
        }

        fn take(&self) -> Vec<Vec<String>> {
            std::mem::take(&mut *self.0.borrow_mut())
        }
    }

    fn path(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn set_then_get_with_dots() {
        let reports = Reports::default();
        let mut dict = Dict::new();
        let mut update = DictionaryValueUpdate::new(reports.callback(), &mut dict, Vec::new());
        update.set_integer("a.b", 5);
        assert_eq!(update.get_integer("a.b"), Some(5));
        assert_eq!(update.get_double("a.b"), Some(5.0));
        assert_eq!(update.get_boolean("a.b"), None);
        assert_eq!(reports.take(), vec![path(&["a", "b"])]);
    }

    #[test]
    fn non_finite_doubles_are_stored_as_zero() {
        let reports = Reports::default();
        let mut dict = Dict::new();
        let mut update = DictionaryValueUpdate::new(reports.callback(), &mut dict, Vec::new());
        update.set_double("nan", f64::NAN);
        update.set_double("inf", f64::INFINITY);
        update.set_double("ninf", f64::NEG_INFINITY);
        update.set_double("whole", 2.0);
        assert_eq!(update.get_double("nan"), Some(0.0));
        assert_eq!(update.get_double("inf"), Some(0.0));
        assert_eq!(update.get_double("ninf"), Some(0.0));
        assert_eq!(update.get_double("whole"), Some(2.0));
        assert_eq!(reports.take().len(), 4);
    }

    #[test]
    fn setting_an_equal_value_reports_nothing() {
        let reports = Reports::default();
        let mut dict = Dict::new();
        let mut update = DictionaryValueUpdate::new(reports.callback(), &mut dict, Vec::new());
        update.set_string("k", "v");
        update.set_string("k", "v");
        assert_eq!(reports.take(), vec![path(&["k"])]);
    }

    #[test]
    fn set_through_a_string_reports_the_path_but_changes_nothing() {
        let reports = Reports::default();
        let mut dict = Dict::new();
        dict.insert("s".to_owned(), Value::String("x".to_owned()));
        let mut update = DictionaryValueUpdate::new(reports.callback(), &mut dict, Vec::new());
        update.set_integer("s.n", 1);
        assert_eq!(update.get_string("s"), Some("x".to_owned()));
        assert_eq!(reports.take(), vec![path(&["s", "n"])]);
    }

    #[test]
    fn trailing_dot_sets_the_key_before_it() {
        let reports = Reports::default();
        let mut dict = Dict::new();
        let mut update = DictionaryValueUpdate::new(reports.callback(), &mut dict, Vec::new());
        update.set_integer("a.", 2);
        assert!(update.has_key("a"));
        assert_eq!(update.get_integer("a"), Some(2));
    }

    #[test]
    fn report_path_is_trimmed_and_drops_empty_pieces() {
        let reports = Reports::default();
        let mut dict = Dict::new();
        let mut update = DictionaryValueUpdate::new(reports.callback(), &mut dict, Vec::new());
        update.set_integer(" a . . b ", 1);
        assert_eq!(reports.take(), vec![path(&["a", "b"])]);
    }

    #[test]
    fn report_path_trims_only_ascii_whitespace() {
        let reports = Reports::default();
        let mut dict = Dict::new();
        let mut update = DictionaryValueUpdate::new(reports.callback(), &mut dict, Vec::new());
        update.set_integer("\u{3000}x\u{00A0}.\t\u{0B}\u{0C}\r\ny ", 1);
        assert_eq!(reports.take(), vec![path(&["\u{3000}x\u{00A0}", "y"])]);
    }

    #[test]
    fn child_reports_carry_the_parent_path() {
        let reports = Reports::default();
        let mut dict = Dict::new();
        let mut update = DictionaryValueUpdate::new(reports.callback(), &mut dict, Vec::new());
        match update.set_dictionary("d", Dict::new()) {
            Some(mut child) => child.set_string("x", "y"),
            None => panic!("the dictionary was just set, so it is there"),
        }
        assert_eq!(reports.take(), vec![path(&["d"]), path(&["d", "x"])]);
        assert_eq!(update.get_string("d.x"), Some("y".to_owned()));
    }

    #[test]
    fn clear_reports_only_a_non_empty_dictionary() {
        let reports = Reports::default();
        let mut dict = Dict::new();
        let mut update = DictionaryValueUpdate::new(reports.callback(), &mut dict, path(&["p"]));
        update.clear();
        assert!(reports.take().is_empty());
        update.set_integer("k", 1);
        reports.take();
        update.clear();
        assert_eq!(reports.take(), vec![path(&["p"])]);
        assert!(update.is_empty());
    }

    #[test]
    fn remove_reports_only_when_something_was_removed() {
        let reports = Reports::default();
        let mut dict = Dict::new();
        let mut update = DictionaryValueUpdate::new(reports.callback(), &mut dict, Vec::new());
        update.set_integer("a.b", 1);
        reports.take();
        assert!(!update.remove("a.x"));
        assert!(!update.remove("z.b"));
        assert!(reports.take().is_empty());
        assert!(update.remove("a.b"));
        assert_eq!(reports.take(), vec![path(&["a", "b"])]);
        assert_eq!(update.get_dictionary("a"), Some(&Dict::new()));
    }

    #[test]
    fn list_lookup_reports_the_key_even_when_missing() {
        let reports = Reports::default();
        let mut dict = Dict::new();
        let mut update = DictionaryValueUpdate::new(reports.callback(), &mut dict, Vec::new());
        assert!(update.get_list_without_path_expansion("l").is_none());
        assert_eq!(reports.take(), vec![path(&["l"])]);
        update.set_without_path_expansion("l", Value::List(vec![Value::Int(1)]));
        reports.take();
        let list = update.get_list_without_path_expansion("l");
        assert_eq!(list.map(|l| l.len()), Some(1));
        assert_eq!(reports.take(), vec![path(&["l"])]);
    }

    #[test]
    fn remove_without_path_expansion_takes_the_value() {
        let reports = Reports::default();
        let mut dict = Dict::new();
        let mut update = DictionaryValueUpdate::new(reports.callback(), &mut dict, Vec::new());
        update.set_without_path_expansion("http://a.com", Value::String("x".to_owned()));
        reports.take();
        assert_eq!(update.remove_without_path_expansion("missing"), None);
        assert!(reports.take().is_empty());
        assert_eq!(
            update.remove_without_path_expansion("http://a.com"),
            Some(Value::String("x".to_owned()))
        );
        assert_eq!(reports.take(), vec![path(&["http://a.com"])]);
    }

    #[test]
    fn utf16_strings_are_converted() {
        let reports = Reports::default();
        let mut dict = Dict::new();
        let mut update = DictionaryValueUpdate::new(reports.callback(), &mut dict, Vec::new());
        update.set_string_utf16("s", &[0x61, 0xD800, 0x62]);
        assert_eq!(update.get_string("s"), Some("a\u{FFFD}b".to_owned()));
    }
}
