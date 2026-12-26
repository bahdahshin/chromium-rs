// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/delivery/optimization_guide_model_provider`.
//!
//! The C++ `download::SchedulingParams` is in `download_params.h`, which no crate
//! has. The trait takes it as the associated type [`OptimizationGuideModelProvider::SchedulingParams`],
//! and the code of this file does not look inside it.
//!
//! Differences from the C++:
//! - The observer is an `Rc<RefCell<dyn OptimizationTargetModelObserver>>`.
//!   Registration compares observers with `Rc::ptr_eq`. The C++ raw pointer is
//!   not owned, and the Rust observation holds the `Rc` so that it cannot dangle.
//! - The model task runner is a [`TaskQueue`].
//! - The C++ `CHECK` on a second observer for the same target, which is a
//!   debug crash in C++, is up to the implementation of the trait.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_proto::components::optimization_guide::proto::common_types::Any;
use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
use components_optimization_guide_s2::model_info::ModelInfo;
use components_optimization_guide_s2::optimization_target_model_observer::OptimizationTargetModelObserver;

/// A shared, mutable observer of model updates. The C++ raw pointer.
pub type ModelObserverHandle = Rc<RefCell<dyn OptimizationTargetModelObserver>>;

/// `optimization_guide::OptimizationGuideModelProvider`: provides models that
/// the Optimization Guide serves for inference.
pub trait OptimizationGuideModelProvider {
    /// `download::SchedulingParams` (`download_params.h`).
    type SchedulingParams;

    /// Adds an observer for updates to the model for `optimization_target`.
    /// Model loading tasks are expected to be performed on `model_task_runner`.
    ///
    /// It is assumed that any model retrieved this way will be passed to the
    /// Machine Learning Service for inference.
    ///
    /// It is also assumed that there will only be one observer per optimization
    /// target.
    fn add_observer_for_optimization_target_model(
        &self,
        optimization_target: OptimizationTarget,
        model_metadata: Option<&Any>,
        model_task_runner: TaskQueue,
        observer: ModelObserverHandle,
    );

    /// Removes an observer for updates to the model for `optimization_target`.
    ///
    /// If `observer` is registered for multiple targets, it must be removed for
    /// all targets that it is added for in order for it to be fully removed from
    /// receiving any calls.
    fn remove_observer_for_optimization_target_model(
        &self,
        optimization_target: OptimizationTarget,
        observer: &ModelObserverHandle,
    );

    /// Sets the scheduling params for a given optimization target. This is
    /// optional and only needs to be called if the default download params are
    /// not sufficient.
    fn set_model_download_scheduling_params(
        &self,
        _optimization_target: OptimizationTarget,
        _params: &Self::SchedulingParams,
    ) {
    }

    /// Overrides the model file sent to observers of `optimization_target`.
    /// For testing purposes only.
    fn override_target_model_for_testing(
        &self,
        _optimization_target: OptimizationTarget,
        _model_info: Option<ModelInfo>,
    ) {
    }
}

/// `OptimizationGuideModelProviderObservation`: a helper that observes model
/// updates for one optimization target, similar to `base::ScopedObservation`. It
/// adds and removes the observer on the provider.
pub struct OptimizationGuideModelProviderObservation<'a, P: OptimizationGuideModelProvider + ?Sized>
{
    model_provider: &'a P,
    model_task_runner: TaskQueue,
    observer: ModelObserverHandle,
    // The optimization target for which the models are being observed. If this is
    // `OPTIMIZATION_TARGET_UNKNOWN`, then the observation is not currently
    // registered.
    optimization_target: OptimizationTarget,
}

impl<'a, P: OptimizationGuideModelProvider + ?Sized>
    OptimizationGuideModelProviderObservation<'a, P>
{
    /// The constructor. Nothing is registered until [`Self::observe`] is called.
    pub fn new(
        model_provider: &'a P,
        model_task_runner: TaskQueue,
        observer: ModelObserverHandle,
    ) -> Self {
        Self {
            model_provider,
            model_task_runner,
            observer,
            optimization_target: OptimizationTarget::OPTIMIZATION_TARGET_UNKNOWN,
        }
    }

    /// Starts observing `optimization_target`.
    pub fn observe(
        &mut self,
        optimization_target: OptimizationTarget,
        model_metadata: Option<&Any>,
    ) {
        self.optimization_target = optimization_target;
        self.model_provider
            .add_observer_for_optimization_target_model(
                optimization_target,
                model_metadata,
                self.model_task_runner.clone(),
                self.observer.clone(),
            );
    }

    /// Stops observing the target, if one is observed.
    pub fn reset(&mut self) {
        if self.optimization_target != OptimizationTarget::OPTIMIZATION_TARGET_UNKNOWN {
            self.model_provider
                .remove_observer_for_optimization_target_model(
                    self.optimization_target,
                    &self.observer,
                );
            self.optimization_target = OptimizationTarget::OPTIMIZATION_TARGET_UNKNOWN;
        }
    }

    /// Whether a target is observed.
    pub fn is_registered(&self) -> bool {
        self.optimization_target != OptimizationTarget::OPTIMIZATION_TARGET_UNKNOWN
    }
}

impl<P: OptimizationGuideModelProvider + ?Sized> Drop
    for OptimizationGuideModelProviderObservation<'_, P>
{
    fn drop(&mut self) {
        self.reset();
    }
}
