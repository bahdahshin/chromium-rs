// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `url_language_histogram_unittest.cc`.
//!
//! The C++ test uses `TestingPrefServiceSimple` (`components/prefs/
//! testing_pref_service.h`), which no crate has. The service is built here with
//! the factory and the in-memory user store of `components_private_insights_s1`. `RegisterProfilePrefs` takes a
//! `PrefRegistrySimple`, whose registry is not an `Rc`, so the same dictionary
//! preference is registered on the registry of the service.

use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use components_prefs_s1::persistent_pref_store::PersistentPrefStore;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
use components_prefs_s1::writeable_pref_store::LOSSY_PREF_WRITE_FLAG;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_private_insights_s1::in_memory_pref_store::InMemoryPrefStore;

use super::{LanguageInfo, UrlLanguageHistogram};

const LANG1: &str = "en";
const LANG2: &str = "de";
const LANG3: &str = "es";

/// `TestingPrefServiceSimple` with the profile prefs of the histogram.
fn make_prefs() -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    registry.register_preference(
        "language_model_counters",
        Value::Dict(Dict::new()),
        LOSSY_PREF_WRITE_FLAG,
        RegisteredPrefType::Other,
    );
    let store: Rc<dyn PersistentPrefStore> = Rc::new(InMemoryPrefStore::new());
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(store));
    factory.create(registry)
}

/// The language codes of a list, in order. `LanguageInfo`'s equality of the C++
/// test compares only the codes.
fn codes(languages: &[LanguageInfo]) -> Vec<&str> {
    languages
        .iter()
        .map(|language| language.language_code.as_str())
        .collect()
}

fn assert_frequency(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "{actual} is not {expected}"
    );
}

#[test]
fn list_sorted() {
    let prefs = make_prefs();
    let hist = UrlLanguageHistogram::new(&prefs);
    for _ in 0..50 {
        hist.on_page_visited(LANG1);
        hist.on_page_visited(LANG1);
        hist.on_page_visited(LANG1);
        hist.on_page_visited(LANG2);
    }
    let top = hist.get_top_languages();
    assert_eq!(codes(&top), [LANG1, LANG2]);
}

#[test]
fn list_sorted_reversed() {
    let prefs = make_prefs();
    let hist = UrlLanguageHistogram::new(&prefs);
    for _ in 0..50 {
        hist.on_page_visited(LANG2);
        hist.on_page_visited(LANG1);
        hist.on_page_visited(LANG1);
        hist.on_page_visited(LANG1);
    }
    let top = hist.get_top_languages();
    assert_eq!(codes(&top), [LANG1, LANG2]);
}

#[test]
fn right_frequencies() {
    let prefs = make_prefs();
    let hist = UrlLanguageHistogram::new(&prefs);
    for _ in 0..50 {
        hist.on_page_visited(LANG1);
        hist.on_page_visited(LANG1);
        hist.on_page_visited(LANG1);
        hist.on_page_visited(LANG2);
    }
    // Corresponding frequencies are given by the histogram.
    assert_frequency(hist.get_language_frequency(LANG1), 0.75);
    assert_frequency(hist.get_language_frequency(LANG2), 0.25);
    // An unknown language gets frequency 0.
    assert_frequency(hist.get_language_frequency(LANG3), 0.0);
}

#[test]
fn rare_language_discarded() {
    let prefs = make_prefs();
    let hist = UrlLanguageHistogram::new(&prefs);
    hist.on_page_visited(LANG2);
    for _ in 0..900 {
        hist.on_page_visited(LANG1);
    }
    // Lang 2 is in the histogram.
    assert!(hist.get_language_frequency(LANG2) > 0.0);
    // Another 100 visits cause the cleanup (total > 1000).
    for _ in 0..100 {
        hist.on_page_visited(LANG1);
    }
    // Lang 2 is removed from the histogram.
    let top = hist.get_top_languages();
    assert_eq!(codes(&top), [LANG1]);
    assert_frequency(top[0].frequency, 1.0);
}

#[test]
fn should_clear_history_if_all_times() {
    let prefs = make_prefs();
    let hist = UrlLanguageHistogram::new(&prefs);
    for _ in 0..100 {
        hist.on_page_visited(LANG1);
    }
    assert_eq!(hist.get_top_languages().len(), 1);
    assert_frequency(hist.get_language_frequency(LANG1), 1.0);

    hist.clear_history(Time::default(), Time::MAX);
    assert_eq!(hist.get_top_languages().len(), 0);
    assert_frequency(hist.get_language_frequency(LANG1), 0.0);
}

#[test]
fn should_not_clear_history_if_not_all_times() {
    let prefs = make_prefs();
    let hist = UrlLanguageHistogram::new(&prefs);
    for _ in 0..100 {
        hist.on_page_visited(LANG1);
    }
    assert_eq!(hist.get_top_languages().len(), 1);
    assert_frequency(hist.get_language_frequency(LANG1), 1.0);

    // Clearing only the last hour of the history has no effect. The C++ test
    // starts at `Time::Now() - 2h`: any time that is not null is partial here.
    let begin = Time::UNIX_EPOCH + TimeDelta::from_days(20_000);
    hist.clear_history(begin, Time::MAX);
    assert_eq!(hist.get_top_languages().len(), 1);
    assert_frequency(hist.get_language_frequency(LANG1), 1.0);
}
