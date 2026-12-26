// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of
//! `components/optimization_guide/core/delivery/prediction_model_download_observer.h`.
//!
//! The C++ class derives from `base::CheckedObserver`. The observer list is
//! the caller's.

use std::path::Path;

use chromium_proto::components::optimization_guide::proto::models::{
    OptimizationTarget, PredictionModel,
};

/// Observes the prediction model download manager for downloads that have
/// completed.
pub trait PredictionModelDownloadObserver {
    /// Invoked when a model has been downloaded and verified. `base_model_dir`
    /// is the base dir where the model files are available.
    fn on_model_ready(&mut self, base_model_dir: &Path, model: &PredictionModel);

    /// Invoked when a model download started.
    fn on_model_download_started(&mut self, optimization_target: OptimizationTarget);

    /// Invoked when a model download, its extraction, or its verification
    /// failed.
    fn on_model_download_failed(&mut self, optimization_target: OptimizationTarget);
}
