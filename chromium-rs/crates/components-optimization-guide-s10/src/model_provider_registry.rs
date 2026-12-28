// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/delivery/model_provider_registry.h`
//! and `model_provider_registry.cc`.
//!
//! [`ModelProviderRegistry`] is the basic implementation of
//! [`OptimizationGuideModelProvider`]. It tracks the observers and the current
//! model of each optimization target, and notifies the observers of updates.
//!
//! Differences from the C++:
//! - The C++ constructor takes the logger. The Rust constructor also takes the
//!   histograms, which the C++ records to through the global UMA functions,
//!   and the task queue, which the C++ gets from
//!   `SingleThreadTaskRunner::GetCurrentDefault()`.
//! - [`ModelProviderRegistry::update_model`] posts its notification to the task
//!   queue. The posted task holds a `Weak` reference, so it does nothing once
//!   the registry is dropped, as the C++ weak pointer does.
//! - [`ModelProviderRegistry::get_model`] and
//!   [`ModelProviderRegistry::get_registration_metadata`] return a `Ref` guard
//!   instead of a pointer. The registry is borrowed while the guard lives.
//! - Observers are called with the state not borrowed. An observer that calls
//!   back into the registry during its own notification panics, since its
//!   `RefCell` is still borrowed.
//! - `ModelDeliveryEvent` is a plain enum with the C++ numbers.

use std::cell::{Ref, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_mojom::components::optimization_guide::core::optimization_guide_common::LogSource;
use chromium_mojom::components::optimization_guide::optimization_guide_internals::webui::optimization_guide_internals::DownloadedModelInfo;
use chromium_proto::components::optimization_guide::proto::common_types::Any;
use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
use chromium_proto::wire::EnumType;
use components_optimization_guide_s1::optimization_guide_logger;
use components_optimization_guide_s1::optimization_guide_logger::OptimizationGuideLogger;
use components_optimization_guide_s2::model_info::ModelInfo;
use components_optimization_guide_s2::model_util::get_string_name_for_optimization_target;
use components_optimization_guide_s2::optimization_target_model_observer::OptimizationTargetModelObserver;
use components_optimization_guide_s5::delivery::optimization_guide_model_provider::{
    ModelObserverHandle, OptimizationGuideModelProvider,
};

/// The metadata types that the server allowlist accepts, as in C++.
const SERVER_ALLOWLIST: &[&str] = &[
    "type.googleapis.com/google.internal.chrome.optimizationguide.v1.OnDeviceTailSuggestModelMetadata",
    "type.googleapis.com/google.internal.chrome.optimizationguide.v1.PageTopicsModelMetadata",
    "type.googleapis.com/google.internal.chrome.optimizationguide.v1.SegmentationModelMetadata",
    "type.googleapis.com/google.privacy.webpermissionpredictions.v1.WebPermissionPredictionsModelMetadata",
    "type.googleapis.com/google.internal.chrome.optimizationguide.v1.ClientSidePhishingModelMetadata",
    "type.googleapis.com/lens.prime.csc.VisualSearchModelMetadata",
    "type.googleapis.com/google.internal.chrome.optimizationguide.v1.OnDeviceBaseModelMetadata",
    "type.googleapis.com/google.internal.chrome.optimizationguide.v1.AutofillFieldClassificationModelMetadata",
    "type.googleapis.com/google.internal.chrome.optimizationguide.v1.AutocompleteScoringModelMetadata",
    "type.googleapis.com/google.privacy.webpermissionpredictions.v1.WebPermissionPredictionsClientInfo",
    "type.googleapis.com/google.privacy.webpermissionpredictions.aiv3.v1.PermissionsAiv3ModelMetadata",
];

/// Returns whether the model metadata proto is on the server allowlist.
fn is_model_metadata_type_on_server_allowlist(model_metadata: &Any) -> bool {
    let type_url = model_metadata.type_url.as_deref().unwrap_or("");
    SERVER_ALLOWLIST.contains(&type_url)
}

/// `ModelDeliveryEvent`: the events of the delivery lifecycle of a target.
/// Keep in sync with `OptimizationGuideModelDeliveryEvent` in enums.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ModelDeliveryEvent {
    Unknown = 0,
    /// The model was delivered from immediately or after a successful download.
    ModelDeliveredAtRegistration = 1,
    ModelDelivered = 2,
    /// GetModelsRequest was sent to the optimization guide server.
    GetModelsRequest = 3,
    /// Model was requested to be downloaded using download service.
    DownloadServiceRequest = 4,
    /// Download service started the model download.
    ModelDownloadStarted = 5,
    /// Model got downloaded from the download service.
    ModelDownloaded = 6,
    /// Download service was unavailable.
    DownloadServiceUnavailable = 7,
    /// GetModelsResponse failed.
    GetModelsResponseFailure = 8,
    /// Download URL received from model metadata is invalid.
    DownloadUrlInvalid = 9,
    /// Model download failed due to download service or verifying the
    /// downloaded model.
    ModelDownloadFailure = 10,
    /// Loading the model from store failed.
    ModelLoadFailed = 11,
    /// Model download was attempted after the model load failed.
    ModelDownloadDueToModelLoadFailure = 12,
}

impl ModelDeliveryEvent {
    /// `kMaxValue`. Add new values above this line.
    pub const MAX_VALUE: Self = Self::ModelDownloadDueToModelLoadFailure;
}

/// The observers and the metadata of one optimization target.
struct ModelRegistrationInfo {
    /// The feature-provided metadata that was registered with the prediction
    /// manager.
    metadata: Option<Any>,
    /// The model observers. Shared, so that a notification can use them
    /// without the registry borrowed.
    model_observers: Rc<ObserverList<RefCell<dyn OptimizationTargetModelObserver>>>,
}

/// The state of the registry. It is shared with the tasks that notify the
/// observers, which hold a `Weak` reference to it.
struct State {
    logger: Rc<OptimizationGuideLogger>,
    histograms: Histograms,
    optimization_target_model_info_map: BTreeMap<OptimizationTarget, ModelInfo>,
    model_registration_info_map: BTreeMap<OptimizationTarget, ModelRegistrationInfo>,
}

/// `ModelProviderRegistry`: tracks the observers and the current models, and
/// notifies the observers of updates.
pub struct ModelProviderRegistry {
    state: Rc<RefCell<State>>,
    task_queue: TaskQueue,
}

impl ModelProviderRegistry {
    /// The constructor. `task_queue` is the queue that the notifications of
    /// [`ModelProviderRegistry::update_model`] run on.
    pub fn new(
        logger: Rc<OptimizationGuideLogger>,
        histograms: Histograms,
        task_queue: TaskQueue,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                logger,
                histograms,
                optimization_target_model_info_map: BTreeMap::new(),
                model_registration_info_map: BTreeMap::new(),
            })),
            task_queue,
        }
    }

    /// Whether any target has an observer.
    pub fn has_registrations(&self) -> bool {
        !self.state.borrow().model_registration_info_map.is_empty()
    }

    /// Whether `target` has an observer.
    pub fn is_registered(&self, target: OptimizationTarget) -> bool {
        self.state
            .borrow()
            .model_registration_info_map
            .contains_key(&target)
    }

    /// Gets the model metadata for the current registration, if any.
    pub fn get_registration_metadata(&self, target: OptimizationTarget) -> Option<Ref<'_, Any>> {
        Ref::filter_map(self.state.borrow(), |state| {
            state
                .model_registration_info_map
                .get(&target)?
                .metadata
                .as_ref()
        })
        .ok()
    }

    /// Gets the set of all registered targets.
    pub fn get_registered_optimization_targets(&self) -> BTreeSet<OptimizationTarget> {
        self.state
            .borrow()
            .model_registration_info_map
            .keys()
            .copied()
            .collect()
    }

    /// Returns the current model for the target, or `None` if one is not
    /// available yet.
    pub fn get_model(&self, target: OptimizationTarget) -> Option<Ref<'_, ModelInfo>> {
        Ref::filter_map(self.state.borrow(), |state| {
            state.optimization_target_model_info_map.get(&target)
        })
        .ok()
    }

    /// Gets information about all the available models.
    pub fn get_downloaded_models_info_for_web_ui(&self) -> Vec<DownloadedModelInfo> {
        self.state
            .borrow()
            .optimization_target_model_info_map
            .iter()
            .map(|(target, model_info)| DownloadedModelInfo {
                optimization_target: target.name().to_string(),
                version: model_info.version,
                file_path: model_info.model_file_path.to_string_lossy().into_owned(),
            })
            .collect()
    }

    /// Updates the model for `target` and notifies the observers as a task of
    /// the task queue. The model is stored at once.
    pub fn update_model(&self, target: OptimizationTarget, model_info: ModelInfo) {
        let weak: Weak<RefCell<State>> = Rc::downgrade(&self.state);
        let posted_info = model_info.clone();
        self.task_queue.post(move || {
            if let Some(state) = weak.upgrade() {
                notify_observers_of_new_model(&state, target, Some(posted_info));
            }
        });
        self.state
            .borrow_mut()
            .optimization_target_model_info_map
            .insert(target, model_info);
    }

    /// Removes the model and notifies the observers at once.
    pub fn remove_model(&self, target: OptimizationTarget) {
        self.state
            .borrow_mut()
            .optimization_target_model_info_map
            .remove(&target);
        notify_observers_of_new_model(&self.state, target, None);
    }

    /// Like [`ModelProviderRegistry::update_model`], but notifies the observers
    /// at once instead of as a task.
    pub fn update_model_immediately_for_testing(
        &self,
        target: OptimizationTarget,
        model_info: ModelInfo,
    ) {
        let info = {
            let mut state = self.state.borrow_mut();
            state
                .optimization_target_model_info_map
                .insert(target, model_info);
            state
                .optimization_target_model_info_map
                .get(&target)
                .cloned()
        };
        notify_observers_of_new_model(&self.state, target, info);
    }

    /// Updates the lifecycle histogram of `target`.
    pub fn record_lifecycle_state(
        histograms: &Histograms,
        target: OptimizationTarget,
        event: ModelDeliveryEvent,
    ) {
        histograms.record(
            &format!(
                "OptimizationGuide.PredictionManager.ModelDeliveryEvents.{}",
                get_string_name_for_optimization_target(target)
            ),
            i64::from(event as i32),
        );
    }
}

/// `NotifyObserversOfNewModel`. `model_info` is `None` when the model was
/// removed.
fn notify_observers_of_new_model(
    state: &Rc<RefCell<State>>,
    target: OptimizationTarget,
    model_info: Option<ModelInfo>,
) {
    let (observers, logger, histograms) = {
        let state = state.borrow();
        let Some(registration) = state.model_registration_info_map.get(&target) else {
            return;
        };
        (
            registration.model_observers.clone(),
            state.logger.clone(),
            state.histograms.clone(),
        )
    };
    ModelProviderRegistry::record_lifecycle_state(
        &histograms,
        target,
        ModelDeliveryEvent::ModelDelivered,
    );
    observers.notify(|observer| {
        observer
            .borrow_mut()
            .on_model_updated(target, model_info.as_ref());
    });
    if logger.should_enable_debug_logs() {
        match &model_info {
            Some(info) => {
                let path = info.model_file_path.to_string_lossy().into_owned();
                let has_metadata = if info.model_metadata.is_some() {
                    "True"
                } else {
                    "False"
                };
                optimization_guide_logger!(LogSource::MODEL_MANAGEMENT, Some(&logger))
                    .push("OnModelFileUpdated for target: ")
                    .push(target.number().to_string().as_str())
                    .push("\nFile path: ")
                    .push(path.as_str())
                    .push("\nHas metadata: ")
                    .push(has_metadata);
            }
            None => {
                optimization_guide_logger!(LogSource::MODEL_MANAGEMENT, Some(&logger))
                    .push("OnModelFileUpdated for target: ")
                    .push(target.number().to_string().as_str())
                    .push(" for model removed");
            }
        }
    }
}

impl OptimizationGuideModelProvider for ModelProviderRegistry {
    /// The C++ `download::SchedulingParams` is not in any crate, and this
    /// registry does not use it.
    type SchedulingParams = ();

    /// `AddObserverForOptimizationTargetModel`. The C++ `model_task_runner` is
    /// not used by the registry, so it is dropped here.
    ///
    /// # Panics
    ///
    /// Panics if `model_metadata` is not on the server allowlist, as the C++
    /// `CHECK` does.
    fn add_observer_for_optimization_target_model(
        &self,
        optimization_target: OptimizationTarget,
        model_metadata: Option<&Any>,
        _model_task_runner: TaskQueue,
        observer: ModelObserverHandle,
    ) {
        if let Some(metadata) = model_metadata {
            assert!(
                is_model_metadata_type_on_server_allowlist(metadata),
                "model metadata type must be on the server allowlist"
            );
        }
        let (logger, histograms, existing_info) = {
            let mut state = self.state.borrow_mut();
            let registration = state
                .model_registration_info_map
                .entry(optimization_target)
                .or_insert_with(|| ModelRegistrationInfo {
                    metadata: model_metadata.cloned(),
                    model_observers: Rc::new(ObserverList::default()),
                });
            registration.model_observers.add(&observer);
            let existing_info = state
                .optimization_target_model_info_map
                .get(&optimization_target)
                .cloned();
            (
                state.logger.clone(),
                state.histograms.clone(),
                existing_info,
            )
        };
        if logger.should_enable_debug_logs() {
            optimization_guide_logger!(LogSource::MODEL_MANAGEMENT, Some(&logger))
                .push("Observer added for OptimizationTarget: ")
                .push(optimization_target.number().to_string().as_str());
        }
        // Notify the observer of the existing model file path.
        if let Some(model_info) = existing_info {
            observer
                .borrow_mut()
                .on_model_updated(optimization_target, Some(&model_info));
            if logger.should_enable_debug_logs() {
                let path = model_info.model_file_path.to_string_lossy().into_owned();
                let has_metadata = if model_metadata.is_some() {
                    "True"
                } else {
                    "False"
                };
                optimization_guide_logger!(LogSource::MODEL_MANAGEMENT, Some(&logger))
                    .push("OnModelFileUpdated for OptimizationTarget: ")
                    .push(optimization_target.number().to_string().as_str())
                    .push("\nFile path: ")
                    .push(path.as_str())
                    .push("\nHas metadata: ")
                    .push(has_metadata);
            }
            Self::record_lifecycle_state(
                &histograms,
                optimization_target,
                ModelDeliveryEvent::ModelDeliveredAtRegistration,
            );
        }
    }

    /// `RemoveObserverForOptimizationTargetModel`.
    ///
    /// # Panics
    ///
    /// Panics if `optimization_target` has no registration, as the C++ `CHECK`
    /// does.
    fn remove_observer_for_optimization_target_model(
        &self,
        optimization_target: OptimizationTarget,
        observer: &ModelObserverHandle,
    ) {
        let mut state = self.state.borrow_mut();
        let is_empty = {
            let registration = state.model_registration_info_map.get(&optimization_target);
            assert!(
                registration.is_some(),
                "the target must have a registration"
            );
            let Some(registration) = registration else {
                return;
            };
            debug_assert!(registration.model_observers.has(observer));
            registration.model_observers.remove(observer);
            registration.model_observers.is_empty()
        };
        if is_empty {
            state
                .model_registration_info_map
                .remove(&optimization_target);
        }
    }

    /// `OverrideTargetModelForTesting`.
    fn override_target_model_for_testing(
        &self,
        optimization_target: OptimizationTarget,
        model_info: Option<ModelInfo>,
    ) {
        match model_info {
            Some(info) => self.update_model_immediately_for_testing(optimization_target, info),
            None => self.remove_model(optimization_target),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_accepts_known_types_only() {
        let known = Any {
            type_url: Some(
                "type.googleapis.com/google.internal.chrome.optimizationguide.v1.PageTopicsModelMetadata"
                    .to_string(),
            ),
            ..Default::default()
        };
        let unknown = Any {
            type_url: Some("type.googleapis.com/unknown.Type".to_string()),
            ..Default::default()
        };
        assert!(is_model_metadata_type_on_server_allowlist(&known));
        assert!(!is_model_metadata_type_on_server_allowlist(&unknown));
    }

    #[test]
    fn lifecycle_values_match_the_enum() {
        assert_eq!(ModelDeliveryEvent::MAX_VALUE as i32, 12);
        assert_eq!(ModelDeliveryEvent::ModelDelivered as i32, 2);
    }
}
