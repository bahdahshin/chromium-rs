// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `input_method_options_observer.rs`, ported from
//! `input_method_options_observer_unittest.cc`.

use std::cell::Cell;
use std::rc::Rc;

use crate::pref_test_support::{make_service, register};
use ash_constants_s2::ash_pref_names::{
    LABS_ADVANCED_FILESYSTEM_ENABLED, LANGUAGE_INPUT_METHOD_SPECIFIC_SETTINGS,
    SHOW_MOBILE_DATA_NOTIFICATION,
};
use chromium_base::value::{Dict, Value};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;

use super::*;

/// `base::Value::Dict::SetByDottedPath`. The path `xkb:us::eng.foo` is the key
/// `xkb:us::eng` with the key `foo` inside it.
fn set_by_dotted_path(dict: &mut Dict, path: &str, value: Value) {
    match path.split_once('.') {
        None => {
            dict.insert(path.to_owned(), value);
        }
        Some((head, rest)) => {
            let entry = dict
                .entry(head.to_owned())
                .or_insert_with(|| Value::Dict(Dict::new()));
            if !matches!(entry, Value::Dict(_)) {
                *entry = Value::Dict(Dict::new());
            }
            if let Value::Dict(child) = entry {
                set_by_dotted_path(child, rest, value);
            }
        }
    }
}

fn set_autocorrect_level(pref_service: &PrefService, autocorrect_level: i32) {
    ScopedDictPrefUpdate::new(pref_service, LANGUAGE_INPUT_METHOD_SPECIFIC_SETTINGS).get(|dict| {
        set_by_dotted_path(
            dict,
            "xkb:us::eng.physicalKeyboardAutoCorrectionLevel",
            Value::Int(autocorrect_level),
        );
    });
}

fn set_predictive_writing(pref_service: &PrefService, enabled: bool) {
    ScopedDictPrefUpdate::new(pref_service, LANGUAGE_INPUT_METHOD_SPECIFIC_SETTINGS).get(|dict| {
        set_by_dotted_path(
            dict,
            "xkb:us::eng.physicalKeyboardEnabledPredictiveWriting",
            Value::Bool(enabled),
        );
    });
}

/// The profile's prefs: the input method settings and two unrelated prefs.
fn make_prefs() -> Rc<PrefService> {
    let (service, _store) = make_service(|registry| {
        register(
            registry,
            LANGUAGE_INPUT_METHOD_SPECIFIC_SETTINGS,
            Value::Dict(Dict::new()),
        );
        register(
            registry,
            LABS_ADVANCED_FILESYSTEM_ENABLED,
            Value::Bool(false),
        );
        register(registry, SHOW_MOBILE_DATA_NOTIFICATION, Value::Bool(false));
    });
    service
}

#[test]
fn invokes_callback_whenever_settings_are_changed() {
    let num_calls_received = Rc::new(Cell::new(0));
    let pref_service = make_prefs();
    let observer = InputMethodOptionsObserver::new(&pref_service);
    let counter = Rc::clone(&num_calls_received);
    observer.observe(Rc::new(move |_pref_path: &str| {
        counter.set(counter.get() + 1);
    }));

    // Start making changes to the preferences that should be observed.
    set_autocorrect_level(&pref_service, 0);
    set_autocorrect_level(&pref_service, 1);
    set_autocorrect_level(&pref_service, 2);
    set_predictive_writing(&pref_service, false);
    set_predictive_writing(&pref_service, true);
    assert_eq!(num_calls_received.get(), 5);
}

#[test]
fn does_not_invoke_callback_when_irrelevant_settings_are_changed() {
    let num_calls_received = Rc::new(Cell::new(0));
    let pref_service = make_prefs();
    let observer = InputMethodOptionsObserver::new(&pref_service);
    let counter = Rc::clone(&num_calls_received);
    observer.observe(Rc::new(move |_pref_path: &str| {
        counter.set(counter.get() + 1);
    }));

    // Update some random preferences that should not be observed.
    pref_service.set(LABS_ADVANCED_FILESYSTEM_ENABLED, Value::Bool(true));
    pref_service.set(LABS_ADVANCED_FILESYSTEM_ENABLED, Value::Bool(false));
    pref_service.set(SHOW_MOBILE_DATA_NOTIFICATION, Value::Bool(true));
    pref_service.set(SHOW_MOBILE_DATA_NOTIFICATION, Value::Bool(false));
    assert_eq!(num_calls_received.get(), 0);
}

#[test]
fn stops_observing_when_observer_falls_out_of_scope() {
    let num_calls_received = Rc::new(Cell::new(0));
    let pref_service = make_prefs();
    {
        let observer = InputMethodOptionsObserver::new(&pref_service);
        let counter = Rc::clone(&num_calls_received);
        observer.observe(Rc::new(move |_pref_path: &str| {
            counter.set(counter.get() + 1);
        }));
    }

    // Start making changes to the preferences that should be observed.
    set_autocorrect_level(&pref_service, 0);
    set_autocorrect_level(&pref_service, 1);
    set_autocorrect_level(&pref_service, 2);
    set_predictive_writing(&pref_service, false);
    set_predictive_writing(&pref_service, true);
    assert_eq!(num_calls_received.get(), 0);
}
