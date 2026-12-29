// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of
//! `components/optimization_guide/core/delivery/optimization_target_model_observer.h`.
//!
//! The C++ class derives from `base::CheckedObserver`. The observer list is
//! the caller's.

use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;

use crate::model_info::ModelInfo;

/// Observes `optimization_guide::OptimizationGuideDecider` for updates to
/// models for a particular optimization target.
pub trait OptimizationTargetModelObserver {
    /// Invoked when a model for `optimization_target` has been updated.
    ///
    /// When this observer is first added, this is called with the model if it
    /// is already on the device. When the model was stopped from being served
    /// and removed from the on-device store, this is called with `None`. The
    /// observers should then stop using the model and remove any persistent
    /// state about the `optimization_target`.
    fn on_model_updated(
        &mut self,
        optimization_target: OptimizationTarget,
        model_info: Option<&ModelInfo>,
    );
}
