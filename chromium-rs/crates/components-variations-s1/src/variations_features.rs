// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/variations/variations_features.{h,cc}`.
//!
//! `kOptimizeVariationsIpc` is declared in the header. Its definition is in
//! `variations_ids_provider.cc`, which is not in this slice. Its constant is
//! here, with the same name and default (disabled).

use chromium_base::feature::Feature;

/// Skips invalidating cached variation headers when a finalized field trial has
/// no associated `VariationID`, and skips notifying observers when regenerated
/// headers are unchanged.
pub const OPTIMIZE_VARIATIONS_IPC: Feature = Feature {
    name: "OptimizeVariationsIpc",
    enabled_by_default: false,
};

/// Controls user opt-in for experiment overlays.
pub const ENABLE_EXPERIMENT_OVERLAY: Feature = Feature {
    name: "EnableExperimentOverlay",
    enabled_by_default: false,
};

/// Remote kill switch for experiment overlays.
pub const EXPERIMENT_OVERLAY_KILL_SWITCH: Feature = Feature {
    name: "ExperimentOverlayKillSwitch",
    enabled_by_default: false,
};

/// Moves safe-seed validation and next-session seed simulation off the UI thread
/// after storing a newly fetched variations seed.
pub const OFF_THREAD_VARIATIONS_SEED_POST_PROCESSING: Feature = Feature {
    name: "OffThreadVariationsSeedPostProcessing",
    enabled_by_default: false,
};
