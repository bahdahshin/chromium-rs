// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/delivery/prediction_model_component_update_listener.h`
//! and `prediction_model_component_update_listener.cc`.
//!
//! [`PredictionModelComponentUpdateListener`] receives the models that the
//! component updater installs. A target that has a component configuration is
//! handled here. Any other target goes to the fallback provider.
//!
//! The listener is created with [`PredictionModelComponentUpdateListener::new`],
//! which returns it in an `Rc`, so that the `WeakPtr` of the C++ class can be
//! given out as a `Weak`.
//!
//! The C++ `base::FeatureList` is global. Here the listener keeps the feature
//! list it is given. The `SEQUENCE_CHECKER` checks are not ported, since the
//! listener is used on one thread.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_proto::components::optimization_guide::proto::common_types::Any;
use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
use components_optimization_guide_s10::model_provider_registry::ModelProviderRegistry;
use components_optimization_guide_s12::prediction_model_component_configs::get_prediction_model_component_config;
use components_optimization_guide_s2::model_info::{load_and_verify_model_off_thread, ModelInfo};
use components_optimization_guide_s5::delivery::optimization_guide_model_provider::{
    ModelObserverHandle, OptimizationGuideModelProvider,
};
use components_update_client_s1::version::Version;

/// `PredictionModelComponentUpdateListener::RegisterComponentCallback`: asks the
/// component updater to register `target`, and gives the listener that
/// receives its updates.
pub type RegisterComponentCallback<S> =
    Box<dyn Fn(OptimizationTarget, Weak<PredictionModelComponentUpdateListener<S>>)>;

/// The version and the install directory of an installed component.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ComponentInfo {
    version: Version,
    install_dir: PathBuf,
}

/// `PredictionModelComponentUpdateListener`. `S` is the scheduling parameters
/// type of the providers.
pub struct PredictionModelComponentUpdateListener<S: 'static> {
    /// `registry_`: the models of the targets that are migrated.
    registry: ModelProviderRegistry,
    /// `default_model_task_runner_`.
    default_model_task_runner: TaskQueue,
    /// `optimization_target_model_task_runner_`.
    optimization_target_model_task_runner: RefCell<BTreeMap<OptimizationTarget, TaskQueue>>,
    /// `component_info_map_`.
    component_info_map: RefCell<BTreeMap<OptimizationTarget, ComponentInfo>>,
    /// `fallback_provider_`: the provider of the targets that are not migrated.
    fallback_provider: Rc<dyn OptimizationGuideModelProvider<SchedulingParams = S>>,
    /// `register_component_callback_`.
    register_component_callback: RegisterComponentCallback<S>,
    /// `registered_targets_`.
    registered_targets: RefCell<BTreeSet<OptimizationTarget>>,
    /// The feature list that decides whether a target is migrated.
    features: FeatureList,
    /// `weak_ptr_factory_`: the weak reference that `GetWeakPtr` gives out.
    weak_self: Weak<Self>,
}

impl<S: 'static> PredictionModelComponentUpdateListener<S> {
    /// The constructor of the C++ class. `registry` is the registry of the
    /// migrated models, and `default_model_task_runner` is the queue that loads
    /// the models of the targets without a queue of their own.
    pub fn new(
        fallback_provider: Rc<dyn OptimizationGuideModelProvider<SchedulingParams = S>>,
        register_component_callback: RegisterComponentCallback<S>,
        registry: ModelProviderRegistry,
        default_model_task_runner: TaskQueue,
        features: FeatureList,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            registry,
            default_model_task_runner,
            optimization_target_model_task_runner: RefCell::new(BTreeMap::new()),
            component_info_map: RefCell::new(BTreeMap::new()),
            fallback_provider,
            register_component_callback,
            registered_targets: RefCell::new(BTreeSet::new()),
            features,
            weak_self: weak.clone(),
        })
    }

    /// `GetWeakPtr`.
    pub fn get_weak_ptr(&self) -> Weak<Self> {
        self.weak_self.clone()
    }

    /// `IsMigrated`: whether the target has a component configuration.
    fn is_migrated(&self, optimization_target: OptimizationTarget) -> bool {
        get_prediction_model_component_config(&self.features, optimization_target).is_some()
    }

    /// `MaybeUpdateModel`: records the component, then loads its model in the
    /// background. An empty install directory is ignored.
    ///
    /// # Panics
    ///
    /// Panics when `version` is not valid, as the C++ `CHECK` does.
    pub fn maybe_update_model(
        &self,
        target: OptimizationTarget,
        version: &Version,
        install_dir: &Path,
    ) {
        assert!(version.is_valid(), "the component version must be valid");
        if install_dir.as_os_str().is_empty() {
            return;
        }
        {
            let mut map = self.component_info_map.borrow_mut();
            let info = ComponentInfo {
                version: version.clone(),
                install_dir: install_dir.to_path_buf(),
            };
            map.insert(target, info);
        }

        // Load the model in the background. The C++ posts the load and replies
        // with `OnModelLoaded`. Here both run on the queue of the target.
        let task_runner = self.get_task_runner(target);
        let weak = self.weak_self.clone();
        let install_dir = install_dir.to_path_buf();
        let version = version.clone();
        task_runner.post(move || {
            let model_info = load_and_verify_model_off_thread(target, &install_dir);
            if let Some(listener) = weak.upgrade() {
                listener.on_model_loaded(target, &version, model_info);
            }
        });
    }

    /// `OnModelLoaded`: stores the model when the component is still installed
    /// at this version.
    fn on_model_loaded(
        &self,
        target: OptimizationTarget,
        version: &Version,
        model_info: Option<ModelInfo>,
    ) {
        // Check if this target is still expected and the version matches.
        let matches = self
            .component_info_map
            .borrow()
            .get(&target)
            .is_some_and(|info| info.version == *version);
        if !matches {
            // Discard because it was uninstalled or a newer version is loading.
            return;
        }
        match model_info {
            // The model is invalid. It is kept in the component map, since it was
            // loaded, but it is reported to the observers as removed.
            None => self.registry.remove_model(target),
            Some(model_info) => self.registry.update_model(target, model_info),
        }
    }

    /// `OnModelUninstalled`: forgets the component and removes its model.
    pub fn on_model_uninstalled(&self, target: OptimizationTarget) {
        self.component_info_map.borrow_mut().remove(&target);
        self.registry.remove_model(target);
    }

    /// `GetTaskRunner`: the queue of the target, or the default queue.
    fn get_task_runner(&self, target: OptimizationTarget) -> TaskQueue {
        match self
            .optimization_target_model_task_runner
            .borrow()
            .get(&target)
        {
            Some(runner) => runner.clone(),
            None => self.default_model_task_runner.clone(),
        }
    }

    /// `GetModelForTesting`: the model of the target in the registry.
    pub fn get_model_for_testing(
        &self,
        target: OptimizationTarget,
    ) -> Option<std::cell::Ref<'_, ModelInfo>> {
        self.registry.get_model(target)
    }
}

impl<S: 'static> OptimizationGuideModelProvider for PredictionModelComponentUpdateListener<S> {
    type SchedulingParams = S;

    /// `AddObserverForOptimizationTargetModel`. A target that is not migrated
    /// goes to the fallback provider. The first observer of a migrated target
    /// registers it with the component updater.
    fn add_observer_for_optimization_target_model(
        &self,
        optimization_target: OptimizationTarget,
        model_metadata: Option<&Any>,
        model_task_runner: TaskQueue,
        observer: ModelObserverHandle,
    ) {
        if !self.is_migrated(optimization_target) {
            self.fallback_provider
                .add_observer_for_optimization_target_model(
                    optimization_target,
                    model_metadata,
                    model_task_runner,
                    observer,
                );
            return;
        }
        let newly_registered = self
            .registered_targets
            .borrow_mut()
            .insert(optimization_target);
        if newly_registered {
            (self.register_component_callback)(optimization_target, self.get_weak_ptr());
        }
        self.optimization_target_model_task_runner
            .borrow_mut()
            .insert(optimization_target, model_task_runner.clone());
        self.registry.add_observer_for_optimization_target_model(
            optimization_target,
            model_metadata,
            model_task_runner,
            observer,
        );
    }

    /// `RemoveObserverForOptimizationTargetModel`.
    fn remove_observer_for_optimization_target_model(
        &self,
        optimization_target: OptimizationTarget,
        observer: &ModelObserverHandle,
    ) {
        if !self.is_migrated(optimization_target) {
            self.fallback_provider
                .remove_observer_for_optimization_target_model(optimization_target, observer);
            return;
        }
        self.registry
            .remove_observer_for_optimization_target_model(optimization_target, observer);
        if !self.registry.is_registered(optimization_target) {
            self.optimization_target_model_task_runner
                .borrow_mut()
                .remove(&optimization_target);
        }
    }

    /// `SetModelDownloadSchedulingParams`. Only the fallback provider keeps the
    /// scheduling parameters, so a migrated target does nothing.
    fn set_model_download_scheduling_params(
        &self,
        optimization_target: OptimizationTarget,
        params: &S,
    ) {
        if !self.is_migrated(optimization_target) {
            self.fallback_provider
                .set_model_download_scheduling_params(optimization_target, params);
        }
    }

    /// `OverrideTargetModelForTesting`.
    fn override_target_model_for_testing(
        &self,
        optimization_target: OptimizationTarget,
        model_info: Option<ModelInfo>,
    ) {
        if !self.is_migrated(optimization_target) {
            self.fallback_provider
                .override_target_model_for_testing(optimization_target, model_info);
            return;
        }
        self.component_info_map
            .borrow_mut()
            .remove(&optimization_target);
        match model_info {
            Some(model_info) => self
                .registry
                .update_model_immediately_for_testing(optimization_target, model_info),
            None => self.registry.remove_model(optimization_target),
        }
    }
}
