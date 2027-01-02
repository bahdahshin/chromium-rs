// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/language_detection/core/browser/language_detection_model_service.{h,cc}`.
//!
//! The C++ class derives from `LanguageDetectionModelProvider`. Here the
//! provider is a field that implements [`LanguageDetectionModelBase`], which
//! holds the two calls that the service makes: `ReplaceModelFile` and
//! `UnloadModelFile`. The real provider of `components-download-s2` implements
//! it.
//!
//! The C++ service is an observer of the Optimization Guide. Here the
//! observer that the guide holds is a small target with a `Weak` reference to
//! the service, so that the guide does not keep the service alive. The
//! destructor of the C++ class removes the observer and then calls `Shutdown`,
//! and so does the `Drop` of this type.
//!
//! The C++ `optimization_guide::OptimizationGuideModelProvider` is a raw
//! pointer that the service does not own. Here the service holds an `Rc` to it.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
use components_download_s2::language_detection_model_provider::LanguageDetectionModelProvider;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_optimization_guide_s2::model_info::ModelInfo;
use components_optimization_guide_s2::optimization_target_model_observer::OptimizationTargetModelObserver;
use components_optimization_guide_s5::delivery::optimization_guide_model_provider::{
    ModelObserverHandle, OptimizationGuideModelProvider,
};

/// The optimization target of the language detection model, the C++
/// `OPTIMIZATION_TARGET_LANGUAGE_DETECTION`.
pub const LANGUAGE_DETECTION_TARGET: OptimizationTarget =
    OptimizationTarget::OPTIMIZATION_TARGET_LANGUAGE_DETECTION;

/// The part of `LanguageDetectionModelProvider` that the service calls.
pub trait LanguageDetectionModelBase {
    /// `LanguageDetectionModelProvider::ReplaceModelFile`: uses `path` as the
    /// model file from now on.
    fn replace_model_file(&self, path: PathBuf);

    /// `LanguageDetectionModelProvider::UnloadModelFile`: unloads the model.
    fn unload_model_file(&self);
}

impl LanguageDetectionModelBase for LanguageDetectionModelProvider {
    fn replace_model_file(&self, path: PathBuf) {
        LanguageDetectionModelProvider::replace_model_file(self, path);
    }

    fn unload_model_file(&self) {
        LanguageDetectionModelProvider::unload_model_file(self);
    }
}

/// The observer that the Optimization Guide holds. It passes the calls on to
/// the service while the service is alive.
struct ServiceObserver<
    G: OptimizationGuideModelProvider + 'static,
    B: LanguageDetectionModelBase + 'static,
> {
    service: Weak<RefCell<LanguageDetectionModelService<G, B>>>,
}

impl<G, B> OptimizationTargetModelObserver for ServiceObserver<G, B>
where
    G: OptimizationGuideModelProvider + 'static,
    B: LanguageDetectionModelBase + 'static,
{
    fn on_model_updated(
        &mut self,
        optimization_target: OptimizationTarget,
        model_info: Option<&ModelInfo>,
    ) {
        // The service may be gone, for example while it is being dropped.
        let Some(service) = self.service.upgrade() else {
            return;
        };
        service
            .borrow()
            .on_model_updated(optimization_target, model_info);
    }
}

/// `LanguageDetectionModelService`: keeps the language detection model file
/// up to date with the model that the Optimization Guide provides.
pub struct LanguageDetectionModelService<G, B>
where
    G: OptimizationGuideModelProvider + 'static,
    B: LanguageDetectionModelBase + 'static,
{
    /// The Optimization Guide. Not used after `shutdown`.
    opt_guide: Rc<G>,
    /// The provider of the model file.
    base: B,
    /// The queue that the Optimization Guide runs model loading on.
    model_task_runner: TaskQueue,
    /// The observer that is registered with `opt_guide`.
    observer: Option<ModelObserverHandle>,
}

impl<G, B> LanguageDetectionModelService<G, B>
where
    G: OptimizationGuideModelProvider + 'static,
    B: LanguageDetectionModelBase + 'static,
{
    /// Creates the service and adds its observer to `opt_guide` for the
    /// language detection target, with no model metadata.
    pub fn new(opt_guide: Rc<G>, base: B, model_task_runner: TaskQueue) -> Rc<RefCell<Self>> {
        let service = Rc::new(RefCell::new(Self {
            opt_guide: Rc::clone(&opt_guide),
            base,
            model_task_runner: model_task_runner.clone(),
            observer: None,
        }));
        let observer: ModelObserverHandle = Rc::new(RefCell::new(ServiceObserver {
            service: Rc::downgrade(&service),
        }));
        opt_guide.add_observer_for_optimization_target_model(
            LANGUAGE_DETECTION_TARGET,
            None,
            model_task_runner,
            Rc::clone(&observer),
        );
        service.borrow_mut().observer = Some(observer);
        service
    }

    /// `OnModelUpdated`: a new model file is used. If the model was removed, the
    /// model file is unloaded. Updates for other targets are ignored.
    pub fn on_model_updated(
        &self,
        optimization_target: OptimizationTarget,
        model_info: Option<&ModelInfo>,
    ) {
        if optimization_target != LANGUAGE_DETECTION_TARGET {
            return;
        }
        match model_info {
            // The model was made explicitly unavailable, so the invalid file is
            // returned from now on.
            None => self.base.unload_model_file(),
            Some(info) => self.base.replace_model_file(info.model_file_path.clone()),
        }
    }

    /// The provider of the model file.
    pub fn base(&self) -> &B {
        &self.base
    }

    /// The Optimization Guide that the service observes.
    pub fn opt_guide(&self) -> &Rc<G> {
        &self.opt_guide
    }

    /// The queue that the Optimization Guide runs model loading on.
    pub fn model_task_runner(&self) -> &TaskQueue {
        &self.model_task_runner
    }
}

impl<G, B> KeyedService for LanguageDetectionModelService<G, B>
where
    G: OptimizationGuideModelProvider + 'static,
    B: LanguageDetectionModelBase + 'static,
{
    /// `Shutdown`: unloads the model file. The observer stays registered, as in
    /// the C++ code, until the service is destroyed.
    fn shutdown(&mut self) {
        self.base.unload_model_file();
    }
}

impl<G, B> Drop for LanguageDetectionModelService<G, B>
where
    G: OptimizationGuideModelProvider + 'static,
    B: LanguageDetectionModelBase + 'static,
{
    /// `~LanguageDetectionModelService`: removes the observer, then shuts down.
    fn drop(&mut self) {
        if let Some(observer) = self.observer.take() {
            self.opt_guide
                .remove_observer_for_optimization_target_model(
                    LANGUAGE_DETECTION_TARGET,
                    &observer,
                );
        }
        KeyedService::shutdown(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use chromium_proto::components::optimization_guide::proto::common_types::Any;

    /// A guide that records the observers that are added and removed.
    #[derive(Default)]
    struct FakeGuide {
        added: RefCell<Vec<(OptimizationTarget, bool, ModelObserverHandle)>>,
        removed: RefCell<Vec<OptimizationTarget>>,
    }

    impl OptimizationGuideModelProvider for FakeGuide {
        type SchedulingParams = ();

        fn add_observer_for_optimization_target_model(
            &self,
            optimization_target: OptimizationTarget,
            model_metadata: Option<&Any>,
            _model_task_runner: TaskQueue,
            observer: ModelObserverHandle,
        ) {
            self.added
                .borrow_mut()
                .push((optimization_target, model_metadata.is_some(), observer));
        }

        fn remove_observer_for_optimization_target_model(
            &self,
            optimization_target: OptimizationTarget,
            observer: &ModelObserverHandle,
        ) {
            let Some(index) = self.added.borrow().iter().position(|(target, _, handle)| {
                *target == optimization_target && Rc::ptr_eq(handle, observer)
            }) else {
                return;
            };
            self.added.borrow_mut().remove(index);
            self.removed.borrow_mut().push(optimization_target);
        }
    }

    /// A base that records the calls of the service.
    #[derive(Default)]
    struct FakeBase {
        replaced: RefCell<Vec<PathBuf>>,
        unloads: Cell<u32>,
    }

    impl LanguageDetectionModelBase for Rc<FakeBase> {
        fn replace_model_file(&self, path: PathBuf) {
            self.replaced.borrow_mut().push(path);
        }

        fn unload_model_file(&self) {
            self.unloads.set(self.unloads.get() + 1);
        }
    }

    fn model_info(path: &str) -> ModelInfo {
        ModelInfo {
            model_file_path: PathBuf::from(path),
            additional_files: Vec::new(),
            version: 1,
            model_metadata: None,
        }
    }

    #[test]
    fn construction_adds_observer_for_language_detection() {
        let guide = Rc::new(FakeGuide::default());
        let base = Rc::new(FakeBase::default());
        let service = LanguageDetectionModelService::new(
            Rc::clone(&guide),
            Rc::clone(&base),
            TaskQueue::default(),
        );
        let added = guide.added.borrow();
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].0, LANGUAGE_DETECTION_TARGET);
        // No model metadata is passed, as the C++ passes std::nullopt.
        assert!(!added[0].1);
        drop(added);
        assert_eq!(service.borrow().base().replaced.borrow().len(), 0);
    }

    #[test]
    fn model_update_replaces_model_file() {
        let guide = Rc::new(FakeGuide::default());
        let base = Rc::new(FakeBase::default());
        let _service = LanguageDetectionModelService::new(
            Rc::clone(&guide),
            Rc::clone(&base),
            TaskQueue::default(),
        );
        let observer = Rc::clone(&guide.added.borrow()[0].2);
        observer
            .borrow_mut()
            .on_model_updated(LANGUAGE_DETECTION_TARGET, Some(&model_info("/models/ld")));
        assert_eq!(*base.replaced.borrow(), vec![PathBuf::from("/models/ld")]);
        assert_eq!(base.unloads.get(), 0);
    }

    #[test]
    fn removed_model_unloads_file() {
        let guide = Rc::new(FakeGuide::default());
        let base = Rc::new(FakeBase::default());
        let _service = LanguageDetectionModelService::new(
            Rc::clone(&guide),
            Rc::clone(&base),
            TaskQueue::default(),
        );
        let observer = Rc::clone(&guide.added.borrow()[0].2);
        observer
            .borrow_mut()
            .on_model_updated(LANGUAGE_DETECTION_TARGET, None);
        assert!(base.replaced.borrow().is_empty());
        assert_eq!(base.unloads.get(), 1);
    }

    #[test]
    fn update_for_another_target_is_ignored() {
        let guide = Rc::new(FakeGuide::default());
        let base = Rc::new(FakeBase::default());
        let _service = LanguageDetectionModelService::new(
            Rc::clone(&guide),
            Rc::clone(&base),
            TaskQueue::default(),
        );
        let observer = Rc::clone(&guide.added.borrow()[0].2);
        let other = OptimizationTarget(0);
        assert_ne!(other, LANGUAGE_DETECTION_TARGET);
        observer
            .borrow_mut()
            .on_model_updated(other, Some(&model_info("/models/other")));
        observer.borrow_mut().on_model_updated(other, None);
        assert!(base.replaced.borrow().is_empty());
        assert_eq!(base.unloads.get(), 0);
    }

    #[test]
    fn shutdown_unloads_model_file() {
        let guide = Rc::new(FakeGuide::default());
        let base = Rc::new(FakeBase::default());
        let service = LanguageDetectionModelService::new(
            Rc::clone(&guide),
            Rc::clone(&base),
            TaskQueue::default(),
        );
        service.borrow_mut().shutdown();
        assert_eq!(base.unloads.get(), 1);
        assert_eq!(guide.removed.borrow().len(), 0);
    }

    #[test]
    fn drop_removes_observer_and_unloads_model_file() {
        let guide = Rc::new(FakeGuide::default());
        let base = Rc::new(FakeBase::default());
        let service = LanguageDetectionModelService::new(
            Rc::clone(&guide),
            Rc::clone(&base),
            TaskQueue::default(),
        );
        let observer = Rc::downgrade(&guide.added.borrow()[0].2);
        drop(service);
        assert_eq!(*guide.removed.borrow(), vec![LANGUAGE_DETECTION_TARGET]);
        assert!(guide.added.borrow().is_empty());
        assert_eq!(base.unloads.get(), 1);
        // The observer is no longer held by the guide, and the service is gone.
        assert!(observer.upgrade().is_none());
    }
}
