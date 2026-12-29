// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`PrefHashFilter`] with a store that records what it is asked to
//! clear. The C++ `pref_hash_filter_unittest.cc` is not ported here yet.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::preferences::public::mojom::tracked_preference_validation_delegate::TrackedPreferenceValidationDelegate_ValueState as ValueState;
use components_prefs_s1::dotted_path::{find_by_dotted_path, set_by_dotted_path};
use components_prefs_s1::pref_filter::PrefFilter;
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;

use super::*;
use crate::features::ENCRYPTED_PREF_HASHING;
use crate::interceptable_pref_filter::SharedInterceptableFilter;

/// A transaction that holds no hashes. Each `clear_authenticators` call is
/// recorded in the log of its store.
struct RecordingTransaction {
    cleared: Rc<RefCell<Vec<String>>>,
}

impl PrefHashStoreTransaction for RecordingTransaction {
    fn get_store_uma_suffix(&self) -> &'static str {
        ""
    }

    fn check_value(
        &self,
        _path: &str,
        _initial_value: Option<&Value>,
        _reporting_id: Option<usize>,
    ) -> ValueState {
        ValueState::UNCHANGED_HMAC
    }

    fn store_hmac(&mut self, _path: &str, _value: Option<&Value>) {}

    fn check_split_value(
        &self,
        _path: &str,
        _initial_split_value: Option<&Dict>,
        _invalid_keys: &mut Vec<String>,
        _reporting_id: Option<usize>,
    ) -> ValueState {
        ValueState::UNCHANGED_HMAC
    }

    fn store_split_hmac(&mut self, _path: &str, _split_value: Option<&Dict>) {}

    fn has_authenticator(&self, _path: &str) -> bool {
        false
    }

    fn import_auth_data(&mut self, _path: &str, _auth_data: &Value) {}

    fn clear_authenticators(&mut self, path: &str) {
        self.cleared.borrow_mut().push(path.to_owned());
    }

    fn is_super_hmac_valid(&self) -> bool {
        true
    }

    fn stamp_super_hmac(&mut self) -> bool {
        false
    }

    fn record_super_encrypted_hash_result(&self) {}

    fn clear_encrypted_hash(&mut self, _path: &str) {}

    fn store_encrypted_hash(&mut self, _path: &str, _value: Option<&Value>) {}

    fn store_split_encrypted_hash(&mut self, _path: &str, _value: Option<&Dict>) {}

    fn get_encrypted_hash(&self, _path: &str) -> Option<String> {
        None
    }

    fn get_hmac(&self, _path: &str) -> Option<String> {
        None
    }

    fn has_encrypted_hash(&self, _path: &str) -> bool {
        false
    }
}

/// A store whose hashes are all empty.
#[derive(Default)]
struct RecordingStore {
    cleared: Rc<RefCell<Vec<String>>>,
}

impl PrefHashStore for RecordingStore {
    fn begin_transaction<'a>(
        &self,
        _storage: &'a mut dyn HashStoreContents,
        _encryptor: Option<Arc<Encryptor>>,
    ) -> Box<dyn PrefHashStoreTransaction + 'a> {
        Box::new(RecordingTransaction {
            cleared: Rc::clone(&self.cleared),
        })
    }

    fn compute_hmac(&self, _path: &str, _value: Option<&Value>) -> String {
        String::new()
    }

    fn compute_split_hmacs(&self, _path: &str, _split_values: Option<&Dict>) -> Dict {
        Dict::new()
    }

    fn compute_encrypted_hash(
        &self,
        _path: &str,
        _value: Option<&Value>,
        _encryptor: &Encryptor,
    ) -> String {
        String::new()
    }

    fn compute_encrypted_hash_dict(
        &self,
        _path: &str,
        _dict: Option<&Dict>,
        _encryptor: &Encryptor,
    ) -> String {
        String::new()
    }

    fn compute_split_encrypted_hashes(
        &self,
        _path: &str,
        _split_values: Option<&Dict>,
        _encryptor: &Encryptor,
    ) -> Dict {
        Dict::new()
    }
}

/// A filter with `ENCRYPTED_PREF_HASHING` off, so that the validation is
/// complete after `finalize_filter_on_load` and no deferred task is posted.
fn new_filter(store: RecordingStore) -> Rc<RefCell<PrefHashFilter>> {
    let mut features = FeatureList::default();
    features.set_enabled(&ENCRYPTED_PREF_HASHING, false);
    PrefHashFilter::new(
        Box::new(store),
        None,
        &[],
        None,
        None,
        0,
        None,
        TaskQueue::default(),
        &features,
        Histograms::default(),
    )
}

#[test]
fn testing_callback_and_post_callback_run_in_order_outside_the_borrow() {
    let filter = new_filter(RecordingStore::default());
    let events: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(Vec::new()));

    // The C++ runs this callback before it hands the contents back. Here the
    // callback reads the filter, which would panic if the filter were still
    // borrowed by `finalize_filter_on_load`.
    let weak = Rc::downgrade(&filter);
    let testing_events = Rc::clone(&events);
    filter
        .borrow_mut()
        .set_on_deferred_revalidation_complete_for_testing(Box::new(move || {
            let filter = weak.upgrade().expect("the filter is alive");
            let _tracked = filter.borrow().tracked_paths.len();
            testing_events.borrow_mut().push("testing");
        }));

    let post_events = Rc::clone(&events);
    let mut shared = SharedInterceptableFilter(Rc::clone(&filter));
    shared.filter_on_load(
        Box::new(move |_contents, _prefs_altered| {
            post_events.borrow_mut().push("post");
        }),
        Dict::new(),
    );

    assert_eq!(*events.borrow(), vec!["testing", "post"]);
}

#[test]
fn deprecated_prefs_are_removed_and_their_authenticators_cleared() {
    PrefHashFilter::set_deprecated_prefs_for_testing(&["old.pref"]);
    let store = RecordingStore::default();
    let cleared = Rc::clone(&store.cleared);
    let filter = new_filter(store);

    let mut contents = Dict::new();
    set_by_dotted_path(&mut contents, "old.pref", Value::Int(1));
    set_by_dotted_path(&mut contents, "kept.pref", Value::Int(2));

    let loaded: Rc<RefCell<Option<Dict>>> = Rc::new(RefCell::new(None));
    let out = Rc::clone(&loaded);
    let mut shared = SharedInterceptableFilter(Rc::clone(&filter));
    shared.filter_on_load(
        Box::new(move |contents, _prefs_altered| {
            *out.borrow_mut() = Some(contents);
        }),
        contents,
    );

    let contents = loaded.borrow_mut().take().expect("the post callback ran");
    assert!(find_by_dotted_path(&contents, "old.pref").is_none());
    assert_eq!(
        find_by_dotted_path(&contents, "kept.pref"),
        Some(&Value::Int(2))
    );
    assert_eq!(*cleared.borrow(), vec!["old.pref".to_owned()]);
    PrefHashFilter::set_deprecated_prefs_for_testing(&[]);
}
