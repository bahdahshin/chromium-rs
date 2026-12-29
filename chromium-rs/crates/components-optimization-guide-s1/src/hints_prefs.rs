// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/hints/prefs.h` and `prefs.cc`.

use components_prefs_s1::pref_registry::LOSSY_PREF;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

pub const HINTS_FETCHER_LAST_FETCH_ATTEMPT: &str =
    "optimization_guide.hintsfetcher.last_fetch_attempt";
pub const HINTS_FETCHER_HOSTS_SUCCESSFULLY_FETCHED: &str =
    "optimization_guide.hintsfetcher.hosts_successfully_fetched";
pub const PENDING_HINTS_PROCESSING_VERSION: &str =
    "optimization_guide.pending_hints_processing_version";
pub const PREVIOUSLY_REGISTERED_OPTIMIZATION_TYPES: &str =
    "optimization_guide.previously_registered_optimization_types";
pub const PREVIOUS_OPTIMIZATION_TYPES_WITH_FILTER: &str =
    "optimization_guide.previous_optimization_types_with_filter";

/// `RegisterProfilePrefs`.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    // `base::Time()` is the null time, which is 0 microseconds since the epoch.
    registry.register_int64_pref(HINTS_FETCHER_LAST_FETCH_ATTEMPT, 0, LOSSY_PREF);
    registry.register_dictionary_pref(HINTS_FETCHER_HOSTS_SUCCESSFULLY_FETCHED, LOSSY_PREF);
    registry.register_string_pref(PENDING_HINTS_PROCESSING_VERSION, "", LOSSY_PREF);
    registry.register_dictionary_pref(PREVIOUSLY_REGISTERED_OPTIMIZATION_TYPES, LOSSY_PREF);
    registry.register_dictionary_pref(PREVIOUS_OPTIMIZATION_TYPES_WITH_FILTER, LOSSY_PREF);
}
