// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/delivery/prefs.h` and `.cc`.

use chromium_base::time::{Time, TimeDelta};
use components_prefs_s1::pref_registry::LOSSY_PREF;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// `optimization_guide::prefs::localstate`.
pub mod localstate {
    /// `kModelLastFetchAttempt`.
    pub const K_MODEL_LAST_FETCH_ATTEMPT: &str =
        "optimization_guide.predictionmodelfetcher.last_fetch_attempt";
    /// `kModelLastFetchSuccess`.
    pub const K_MODEL_LAST_FETCH_SUCCESS: &str =
        "optimization_guide.predictionmodelfetcher.last_fetch_success";
    /// `kModelStoreMetadata`.
    pub const K_MODEL_STORE_METADATA: &str = "optimization_guide.model_store_metadata";
    /// `kModelCacheKeyMapping`.
    pub const K_MODEL_CACHE_KEY_MAPPING: &str = "optimization_guide.model_cache_key_mapping";
    /// `kStoreFilePathsToDelete`.
    pub const K_STORE_FILE_PATHS_TO_DELETE: &str = "optimization_guide.store_file_paths_to_delete";
}

/// `RegisterLocalStatePrefs`.
pub fn register_local_state_prefs(registry: &PrefRegistrySimple) {
    registry.register_time_pref(
        localstate::K_MODEL_LAST_FETCH_ATTEMPT,
        Time::from_origin(TimeDelta::MIN),
        LOSSY_PREF,
    );
    registry.register_time_pref(
        localstate::K_MODEL_LAST_FETCH_SUCCESS,
        Time::from_origin(TimeDelta::MIN),
        LOSSY_PREF,
    );
    registry.register_dictionary_pref(localstate::K_MODEL_STORE_METADATA, 0);
    registry.register_dictionary_pref(localstate::K_MODEL_CACHE_KEY_MAPPING, 0);
    registry.register_dictionary_pref(localstate::K_STORE_FILE_PATHS_TO_DELETE, 0);
}
