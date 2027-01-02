// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/accessibility/phrase_segmentation/dependency_parser_model_loader.{h,cc}`.
//!
//! The service that loads the dependency parser model file, which the
//! Optimization Guide provides. Callers can ask to be notified when the model
//! becomes available.
//!
//! The C++ class is its own observer of the Optimization Guide. Here the
//! observer is a small [`ObserverTarget`] that holds a `Weak` to the loader, so
//! that the provider does not keep the loader alive. The loader is shared
//! through `Rc<RefCell<...>>`, and its methods that run callbacks take that
//! `Rc`, so that no borrow is held while a callback runs.
//!
//! `DCHECK_CALLED_ON_VALID_SEQUENCE` is not ported: the loader and its observer
//! run on the task queue that the caller gives, and `Rc` keeps them on one
//! thread.

use std::cell::RefCell;
use std::fs::File;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromeos_ash_s8::uma::uma_histogram_boolean;
use chromium_base::task::TaskQueue;
use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
use components_optimization_guide_s2::model_info::ModelInfo;
use components_optimization_guide_s2::optimization_target_model_observer::OptimizationTargetModelObserver;
use components_optimization_guide_s5::delivery::optimization_guide_model_provider::{
    ModelObserverHandle, OptimizationGuideModelProvider,
};

use crate::background::post_task_and_reply;

/// `GetModelCallback`: gets the model file. It is not used by the loader itself.
pub type GetModelCallback = Box<dyn FnOnce(File)>;

/// `NotifyModelAvailableCallback`: gets whether the model is available.
pub type NotifyModelAvailableCallback = Box<dyn FnOnce(bool)>;

/// The name of the histogram of the result of loading the model.
const WAS_LOADED_HISTOGRAM: &str =
    "Accessibility.DependencyParserModelLoader.DependencyParserModel.WasLoaded";

/// `kMaxPendingRequestsAllowed`: the number of pending requests the loader keeps.
const K_MAX_PENDING_REQUESTS_ALLOWED: usize = 100;

/// `LoadModelFile`: opens the model file at `model_file_path`, or gives `None`
/// when it does not exist or cannot be opened. Runs on a background thread.
fn load_model_file(model_file_path: PathBuf) -> Option<File> {
    if !model_file_path.exists() {
        return None;
    }
    File::open(model_file_path).ok()
}

/// `CloseModelFile`: closes the file. Runs on the background queue.
fn close_model_file(model_file: File) {
    drop(model_file);
}

/// `ScopedModelLoadingResultRecorder`: records whether the model was loaded
/// when it goes out of scope.
#[derive(Default)]
struct ScopedModelLoadingResultRecorder {
    was_loaded: bool,
}

impl ScopedModelLoadingResultRecorder {
    fn set_loaded(&mut self) {
        self.was_loaded = true;
    }
}

impl Drop for ScopedModelLoadingResultRecorder {
    fn drop(&mut self) {
        uma_histogram_boolean(WAS_LOADED_HISTOGRAM, self.was_loaded);
    }
}

/// Service that manages models required to support dependency parsing in the
/// browser. It relies on the Optimization Guide.
pub struct DependencyParserModelLoader<P: OptimizationGuideModelProvider + 'static> {
    /// `opt_guide_`: the provider of the model files.
    opt_guide: Rc<P>,
    /// `background_task_runner_`: the queue where the loader runs. The file work
    /// happens on background threads, and its replies come back here.
    background_task_queue: TaskQueue,
    /// `dependency_parser_model_file_`: the loaded model file. It is moved out by
    /// `unload_model_file`.
    dependency_parser_model_file: Option<File>,
    /// Whether `dependency_parser_model_file_` has a value, as a `std::optional`
    /// has. It stays set when `unload_model_file` moves the file out.
    model_file_engaged: bool,
    /// `pending_model_requests_`.
    pending_model_requests: Vec<NotifyModelAvailableCallback>,
    /// The observer that is registered with `opt_guide`. It is removed when the
    /// loader is dropped.
    observer: Option<ModelObserverHandle>,
}

/// The observer that the loader registers with the Optimization Guide. It holds
/// a `Weak` to the loader, so that the provider does not keep it alive.
struct ObserverTarget<P: OptimizationGuideModelProvider + 'static> {
    loader: Weak<RefCell<DependencyParserModelLoader<P>>>,
}

impl<P: OptimizationGuideModelProvider + 'static> OptimizationTargetModelObserver
    for ObserverTarget<P>
{
    fn on_model_updated(
        &mut self,
        optimization_target: OptimizationTarget,
        model_info: Option<&ModelInfo>,
    ) {
        if let Some(loader) = self.loader.upgrade() {
            DependencyParserModelLoader::on_model_updated(&loader, optimization_target, model_info);
        }
    }
}

impl<P: OptimizationGuideModelProvider + 'static> DependencyParserModelLoader<P> {
    /// `DependencyParserModelLoader(opt_guide, background_task_runner)`: registers
    /// the loader as the observer of the dependency parser model.
    pub fn new(opt_guide: Rc<P>, background_task_queue: TaskQueue) -> Rc<RefCell<Self>> {
        let loader = Rc::new_cyclic(|_| {
            RefCell::new(Self {
                opt_guide: Rc::clone(&opt_guide),
                background_task_queue: background_task_queue.clone(),
                dependency_parser_model_file: None,
                model_file_engaged: false,
                pending_model_requests: Vec::new(),
                observer: None,
            })
        });
        let target: ModelObserverHandle = Rc::new(RefCell::new(ObserverTarget {
            loader: Rc::downgrade(&loader),
        }));
        loader.borrow_mut().observer = Some(Rc::clone(&target));
        opt_guide.add_observer_for_optimization_target_model(
            OptimizationTarget::OPTIMIZATION_TARGET_PHRASE_SEGMENTATION,
            None,
            background_task_queue,
            target,
        );
        loader
    }

    /// `Shutdown()`: unloads the model file, and clears the pending requests,
    /// which get `false`.
    pub fn shutdown(this: &Rc<RefCell<Self>>) {
        unload_model_file(this);
        notify_model_updates_and_clear(this, false);
    }

    /// `GetDependencyParserModelFile()`: a duplicate of the model file. It
    /// should be called only when the model is available. `None` if the
    /// duplicate cannot be made.
    ///
    /// # Panics
    ///
    /// Panics unless the model is available, and, after the file was unloaded,
    /// when the file is no longer there: the C++ `CHECK`s do the same.
    pub fn get_dependency_parser_model_file(&self) -> Option<File> {
        assert!(self.is_model_available(), "CHECK(IsModelAvailable())");
        let Some(file) = self.dependency_parser_model_file.as_ref() else {
            panic!("CHECK(dependency_parser_model_file_->IsValid())");
        };
        file.try_clone().ok()
    }

    /// `IsModelAvailable()`: whether a model file was loaded. As in C++, it stays
    /// true after the file is unloaded, until the next file is loaded.
    pub fn is_model_available(&self) -> bool {
        self.model_file_engaged
    }

    /// `NotifyOnModelFileAvailable(callback)`: `callback` gets whether the model
    /// becomes available. When too many requests are pending, the callback gets
    /// `false` at once.
    pub fn notify_on_model_file_available(
        this: &Rc<RefCell<Self>>,
        callback: NotifyModelAvailableCallback,
    ) {
        let rejected = {
            let mut loader = this.borrow_mut();
            assert!(!loader.is_model_available(), "CHECK(!IsModelAvailable())");
            if loader.pending_model_requests.len() < K_MAX_PENDING_REQUESTS_ALLOWED {
                loader.pending_model_requests.push(callback);
                None
            } else {
                Some(callback)
            }
        };
        if let Some(callback) = rejected {
            callback(false);
        }
    }

    /// `OnModelUpdated(optimization_target, model_info)`.
    fn on_model_updated(
        this: &Rc<RefCell<Self>>,
        optimization_target: OptimizationTarget,
        model_info: Option<&ModelInfo>,
    ) {
        if optimization_target != OptimizationTarget::OPTIMIZATION_TARGET_PHRASE_SEGMENTATION {
            return;
        }
        let Some(model_info) = model_info else {
            unload_model_file(this);
            notify_model_updates_and_clear(this, false);
            return;
        };
        let model_file_path = model_info.model_file_path.clone();
        let queue = this.borrow().background_task_queue.clone();
        let weak = Rc::downgrade(this);
        post_task_and_reply(
            &queue,
            move || load_model_file(model_file_path),
            move |model_file| {
                if let Some(this) = weak.upgrade() {
                    on_model_file_loaded(&this, model_file);
                }
            },
        );
    }
}

impl<P: OptimizationGuideModelProvider + 'static> Drop for DependencyParserModelLoader<P> {
    /// The C++ destructor: removes the observer, and clears the pending requests,
    /// which get `false`.
    fn drop(&mut self) {
        if let Some(observer) = self.observer.take() {
            self.opt_guide
                .remove_observer_for_optimization_target_model(
                    OptimizationTarget::OPTIMIZATION_TARGET_PHRASE_SEGMENTATION,
                    &observer,
                );
        }
        for callback in std::mem::take(&mut self.pending_model_requests) {
            callback(false);
        }
    }
}

/// `UnloadModelFile()`: closes the loaded model on the background queue.
fn unload_model_file<P: OptimizationGuideModelProvider + 'static>(
    this: &Rc<RefCell<DependencyParserModelLoader<P>>>,
) {
    let (file, queue) = {
        let mut loader = this.borrow_mut();
        (
            loader.dependency_parser_model_file.take(),
            loader.background_task_queue.clone(),
        )
    };
    if let Some(file) = file {
        // The file is closed on the background queue, as in C++.
        queue.post(move || close_model_file(file));
    }
}

/// `NotifyModelUpdatesAndClear(is_model_available)`: runs the pending requests in
/// order, then clears them. No borrow is held while they run.
fn notify_model_updates_and_clear<P: OptimizationGuideModelProvider + 'static>(
    this: &Rc<RefCell<DependencyParserModelLoader<P>>>,
    is_model_available: bool,
) {
    let requests = std::mem::take(&mut this.borrow_mut().pending_model_requests);
    for request in requests {
        request(is_model_available);
    }
}

/// `OnModelFileLoaded(model_file)`: keeps the file when it is valid, and
/// notifies the pending requests.
fn on_model_file_loaded<P: OptimizationGuideModelProvider + 'static>(
    this: &Rc<RefCell<DependencyParserModelLoader<P>>>,
    model_file: Option<File>,
) {
    let mut result_recorder = ScopedModelLoadingResultRecorder::default();
    let Some(model_file) = model_file else {
        return;
    };
    unload_model_file(this);
    {
        let mut loader = this.borrow_mut();
        loader.dependency_parser_model_file = Some(model_file);
        loader.model_file_engaged = true;
    }
    result_recorder.set_loaded();
    notify_model_updates_and_clear(this, true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::path::Path;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use chromium_proto::components::optimization_guide::proto::common_types::Any;

    /// The provider: it keeps the observers that are added, and counts the
    /// removals.
    #[derive(Default)]
    struct FakeProvider {
        observers: RefCell<Vec<ModelObserverHandle>>,
        removals: Cell<usize>,
    }

    impl OptimizationGuideModelProvider for FakeProvider {
        type SchedulingParams = ();

        fn add_observer_for_optimization_target_model(
            &self,
            _optimization_target: OptimizationTarget,
            _model_metadata: Option<&Any>,
            _model_task_runner: TaskQueue,
            observer: ModelObserverHandle,
        ) {
            self.observers.borrow_mut().push(observer);
        }

        fn remove_observer_for_optimization_target_model(
            &self,
            _optimization_target: OptimizationTarget,
            observer: &ModelObserverHandle,
        ) {
            self.removals.set(self.removals.get() + 1);
            self.observers
                .borrow_mut()
                .retain(|registered| !Rc::ptr_eq(registered, observer));
        }
    }

    /// A model file in the temporary directory, which is removed at the end.
    struct TempModel {
        path: PathBuf,
    }

    impl TempModel {
        fn new(name: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let path = std::env::temp_dir().join(format!(
                "dependency_parser_{}_{nanos}_{name}",
                std::process::id()
            ));
            std::fs::write(&path, b"model").expect("write the model file");
            Self { path }
        }
    }

    impl Drop for TempModel {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    fn model_info(path: &Path) -> ModelInfo {
        ModelInfo {
            model_file_path: path.to_path_buf(),
            additional_files: Vec::new(),
            version: 1,
            model_metadata: None,
        }
    }

    fn phrase_segmentation() -> OptimizationTarget {
        OptimizationTarget::OPTIMIZATION_TARGET_PHRASE_SEGMENTATION
    }

    /// Runs the tasks of `queue` until `done` is true, for a while at most.
    fn run_until(queue: &TaskQueue, done: impl Fn() -> bool) {
        for _ in 0..1000 {
            if done() {
                return;
            }
            queue.run_until_remote_task(Duration::from_secs(5));
        }
    }

    /// A loader whose model file was loaded, and then unloaded by an update
    /// without a model.
    fn unloaded_loader(
        queue: &TaskQueue,
        provider: &Rc<FakeProvider>,
    ) -> Rc<RefCell<DependencyParserModelLoader<FakeProvider>>> {
        let loader = DependencyParserModelLoader::new(Rc::clone(provider), queue.clone());
        let model = TempModel::new("unloaded");
        let observer = provider.observers.borrow()[0].clone();
        observer
            .borrow_mut()
            .on_model_updated(phrase_segmentation(), Some(&model_info(&model.path)));
        run_until(queue, || loader.borrow().is_model_available());
        assert!(loader.borrow().is_model_available());
        observer
            .borrow_mut()
            .on_model_updated(phrase_segmentation(), None);
        loader
    }

    #[test]
    fn unloaded_model_stays_available_as_in_cpp() {
        let queue = TaskQueue::default();
        let provider = Rc::new(FakeProvider::default());
        let loader = unloaded_loader(&queue, &provider);
        assert!(loader.borrow().is_model_available());
    }

    #[test]
    #[should_panic(expected = "CHECK(dependency_parser_model_file_->IsValid())")]
    fn getting_the_file_after_unload_panics_as_the_cpp_check_does() {
        let queue = TaskQueue::default();
        let provider = Rc::new(FakeProvider::default());
        let loader = unloaded_loader(&queue, &provider);
        let _ = loader.borrow().get_dependency_parser_model_file();
    }

    #[test]
    fn dropping_the_loader_removes_the_observer_and_answers_pending_requests() {
        let queue = TaskQueue::default();
        let provider = Rc::new(FakeProvider::default());
        let loader = DependencyParserModelLoader::new(Rc::clone(&provider), queue);
        let answer = Rc::new(Cell::new(None));
        let answer_in = Rc::clone(&answer);
        DependencyParserModelLoader::notify_on_model_file_available(
            &loader,
            Box::new(move |available| answer_in.set(Some(available))),
        );
        assert_eq!(answer.get(), None);
        drop(loader);
        assert_eq!(answer.get(), Some(false));
        assert_eq!(provider.removals.get(), 1);
        assert!(provider.observers.borrow().is_empty());
    }
}
