// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/preferences/public/cpp/scoped_pref_update.h` and `.cc`.
//!
//! A `ScopedDictionaryPrefUpdate` changes a dictionary pref in place. Every
//! path that was changed is collected, and reported to the pref service when
//! the update ends, as the C++ destructor does.
//!
//! The C++ `Get()` returns a `DictionaryValueUpdate` that points into the pref.
//! Here `get` takes a closure that receives it, as the `components-prefs-s2`
//! crate does, so the view cannot outlive the update.
//!
//! The pref service is reached through [`UserPrefDictStore`]. The accessor
//! that C++ uses, `PrefService::GetMutableUserPref`, is `pub(crate)` in
//! `components-prefs-s2`, so this crate cannot call it yet.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::value::Dict;

use crate::dictionary_value_update::{DictionaryValueUpdate, UpdateCallback};

/// The part of `PrefService` that `ScopedDictionaryPrefUpdate` uses.
pub trait UserPrefDictStore {
    /// `PrefService::GetMutableUserPref(path, Value::Type::DICT)`: calls `visit`
    /// with the dictionary that is the user value of `path`, and returns what
    /// `visit` returned, with `true`. If there is no such value and it cannot
    /// be made, `visit` is called with an empty dictionary instead, and the
    /// result is returned with `false`. `visit` is always called exactly once.
    fn with_mutable_user_dict<R>(
        &self,
        path: &str,
        visit: impl FnOnce(&mut Dict) -> R,
    ) -> (R, bool);

    /// `PrefService::ReportUserPrefChanged(path, updated_paths)`.
    fn report_user_pref_changed(&self, path: &str, updated_paths: &BTreeSet<Vec<String>>);
}

/// `prefs::ScopedDictionaryPrefUpdate`.
pub struct ScopedDictionaryPrefUpdate<'a, S: UserPrefDictStore + ?Sized> {
    service: &'a S,
    /// Path of the preference being updated.
    path: String,
    /// The paths that have been modified.
    updated_paths: Rc<RefCell<BTreeSet<Vec<String>>>>,
}

impl<'a, S: UserPrefDictStore + ?Sized> ScopedDictionaryPrefUpdate<'a, S> {
    /// `ScopedDictionaryPrefUpdate::ScopedDictionaryPrefUpdate`.
    pub fn new(service: &'a S, path: &str) -> Self {
        Self {
            service,
            path: path.to_owned(),
            updated_paths: Rc::new(RefCell::new(BTreeSet::new())),
        }
    }

    /// `ScopedDictionaryPrefUpdate::Get`, with `visit` in place of the returned
    /// object. If the user value is missing and cannot be made, `visit` gets an
    /// empty dictionary, and nothing is reported. This fallback is a choice of
    /// this port: the C++ `Get` has no such case.
    pub fn get<R>(&mut self, visit: impl FnOnce(&mut DictionaryValueUpdate<'_>) -> R) -> R {
        // The changes go to a scratch set first. They are kept only if the user
        // value was found, so the empty fallback reports nothing.
        let scratch = Rc::new(RefCell::new(BTreeSet::new()));
        let recorded = Rc::clone(&scratch);
        let report: UpdateCallback = Rc::new(move |changed: Vec<String>| {
            record_path(&recorded, changed);
        });
        let (result, found) = self.service.with_mutable_user_dict(&self.path, |dict| {
            let mut update = DictionaryValueUpdate::new(report, dict, Vec::new());
            visit(&mut update)
        });
        if found {
            let changed = std::mem::take(&mut *scratch.borrow_mut());
            self.updated_paths.borrow_mut().extend(changed);
        }
        result
    }
}

/// `ScopedDictionaryPrefUpdate::RecordPath`: adds a changed path to the set.
fn record_path(updated_paths: &RefCell<BTreeSet<Vec<String>>>, path: Vec<String>) {
    updated_paths.borrow_mut().insert(path);
}

impl<S: UserPrefDictStore + ?Sized> Drop for ScopedDictionaryPrefUpdate<'_, S> {
    /// `ScopedDictionaryPrefUpdate::~ScopedDictionaryPrefUpdate`: reports the
    /// changes, if there were any.
    fn drop(&mut self) {
        let updated_paths = std::mem::take(&mut *self.updated_paths.borrow_mut());
        if !updated_paths.is_empty() {
            self.service
                .report_user_pref_changed(&self.path, &updated_paths);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use chromium_base::value::Value;

    use super::*;

    /// A pref service with one dictionary pref, which records its reports.
    struct FakeStore {
        dict: RefCell<Option<Dict>>,
        reports: RefCell<Vec<(String, BTreeSet<Vec<String>>)>>,
    }

    impl FakeStore {
        fn new(dict: Option<Dict>) -> Self {
            Self {
                dict: RefCell::new(dict),
                reports: RefCell::new(Vec::new()),
            }
        }
    }

    impl UserPrefDictStore for FakeStore {
        fn with_mutable_user_dict<R>(
            &self,
            _path: &str,
            visit: impl FnOnce(&mut Dict) -> R,
        ) -> (R, bool) {
            let mut stored = self.dict.borrow_mut();
            match stored.as_mut() {
                Some(dict) => (visit(dict), true),
                None => (visit(&mut Dict::new()), false),
            }
        }

        fn report_user_pref_changed(&self, path: &str, updated_paths: &BTreeSet<Vec<String>>) {
            self.reports
                .borrow_mut()
                .push((path.to_owned(), updated_paths.clone()));
        }
    }

    fn paths(parts: &[&[&str]]) -> BTreeSet<Vec<String>> {
        parts
            .iter()
            .map(|p| p.iter().map(|s| (*s).to_owned()).collect())
            .collect()
    }

    #[test]
    fn changes_are_reported_once_when_the_update_ends() {
        let store = FakeStore::new(Some(Dict::new()));
        {
            let mut update = ScopedDictionaryPrefUpdate::new(&store, "pref");
            update.get(|d| {
                d.set_integer("next_id", 1);
                d.set_string("k.v", "x");
            });
            assert!(store.reports.borrow().is_empty());
        }
        let reports = store.reports.borrow();
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].0, "pref");
        assert_eq!(reports[0].1, paths(&[&["next_id"], &["k", "v"]]));
        assert_eq!(
            store
                .dict
                .borrow()
                .as_ref()
                .and_then(|d| d.get("k").cloned()),
            Some(Value::Dict(
                [("v".to_owned(), Value::String("x".to_owned()))]
                    .into_iter()
                    .collect()
            ))
        );
    }

    #[test]
    fn an_update_without_changes_reports_nothing() {
        let store = FakeStore::new(Some(Dict::new()));
        {
            let mut update = ScopedDictionaryPrefUpdate::new(&store, "pref");
            let read = update.get(|d| d.get_integer("missing"));
            assert_eq!(read, None);
        }
        assert!(store.reports.borrow().is_empty());
    }

    #[test]
    fn a_missing_user_value_gets_an_empty_dictionary_and_no_report() {
        let store = FakeStore::new(None);
        {
            let mut update = ScopedDictionaryPrefUpdate::new(&store, "pref");
            let read = update.get(|d| {
                d.set_boolean("b", true);
                d.get_boolean("b")
            });
            assert_eq!(read, Some(true));
        }
        assert!(store.reports.borrow().is_empty());
        assert!(store.dict.borrow().is_none());
    }

    #[test]
    fn several_gets_in_one_update_accumulate_their_changes() {
        let store = FakeStore::new(Some(Dict::new()));
        {
            let mut update = ScopedDictionaryPrefUpdate::new(&store, "pref");
            update.get(|d| d.set_integer("a", 1));
            update.get(|d| d.set_integer("b", 2));
        }
        let reports = store.reports.borrow();
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].1, paths(&[&["a"], &["b"]]));
    }
}
