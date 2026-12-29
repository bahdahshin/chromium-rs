// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_quality/model_quality_prefs`.

use components_prefs_s1::pref_registry::LOSSY_PREF;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// Local state prefs, as in C++ `optimization_guide::prefs::localstate`.
pub mod localstate {
    /// An integer pref that contains the user's client id.
    pub const MODEL_QUALITY_LOGGING_CLIENT_ID: &str =
        "optimization_guide.model_quality_logging_client_id";
}

/// Registers the model quality local state prefs.
pub fn register_model_quality_local_state_prefs(registry: &PrefRegistrySimple) {
    registry.register_int64_pref(localstate::MODEL_QUALITY_LOGGING_CLIENT_ID, 0, LOSSY_PREF);
}
