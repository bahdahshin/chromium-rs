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
use std::sync::atomic::{AtomicU64, Ordering};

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

/// The replies of the model loads that run on a background thread. A reply is
/// not `Send`: it holds the listener. It is stored on the thread of the
/// listener's queue, and taken out there when the load has finished.
type ModelLoadReply = Box<dyn FnOnce(Option<ModelInfo>)>;

thread_local! {
    static PENDING_MODEL_LOADS: RefCell<BTreeMap<u64, ModelLoadReply>> =
        RefCell::new(BTreeMap::new());
}

/// The key of the next entry of `PENDING_MODEL_LOADS`.
static NEXT_MODEL_LOAD: AtomicU64 = AtomicU64::new(0);

/// Whether a model load of this thread is still waiting for its reply.
#[cfg(test)]
fn model_loads_pending() -> bool {
    PENDING_MODEL_LOADS.with(|pending| !pending.borrow().is_empty())
}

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
    /// The queue of the calling sequence. The replies of the model loads run on
    /// it, as the C++ replies run on the sequence that posted the load.
    reply_queue: TaskQueue,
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
    /// migrated models, and `reply_queue` is the queue of the calling sequence,
    /// where the loaded models are stored.
    pub fn new(
        fallback_provider: Rc<dyn OptimizationGuideModelProvider<SchedulingParams = S>>,
        register_component_callback: RegisterComponentCallback<S>,
        registry: ModelProviderRegistry,
        reply_queue: TaskQueue,
        features: FeatureList,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            registry,
            reply_queue,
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

        let weak = self.weak_self.clone();
        let reply_version = version.clone();
        let on_loaded: ModelLoadReply = Box::new(move |model_info| {
            if let Some(listener) = weak.upgrade() {
                listener.on_model_loaded(target, &reply_version, model_info);
            }
        });
        let install_dir = install_dir.to_path_buf();
        match self.get_task_runner(target) {
            // The C++ posts the load to the task runner of the observer, and
            // replies on the calling sequence.
            Some(queue) => {
                let reply_queue = self.reply_queue.clone();
                queue.post(move || {
                    let model_info = load_and_verify_model_off_thread(target, &install_dir);
                    reply_queue.post(move || on_loaded(model_info));
                });
            }
            // The C++ loads on its thread pool. Here the load runs on a background
            // thread, and its reply is posted to the queue of the calling sequence.
            None => {
                let id = NEXT_MODEL_LOAD.fetch_add(1, Ordering::Relaxed);
                PENDING_MODEL_LOADS.with(|pending| pending.borrow_mut().insert(id, on_loaded));
                let poster = self.reply_queue.remote_poster();
                std::thread::spawn(move || {
                    let model_info = load_and_verify_model_off_thread(target, &install_dir);
                    poster.post(move || {
                        let reply =
                            PENDING_MODEL_LOADS.with(|pending| pending.borrow_mut().remove(&id));
                        if let Some(reply) = reply {
                            reply(model_info);
                        }
                    });
                });
            }
        }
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

    /// `GetTaskRunner`: the task runner of the first observer of the target, if
    /// there is one. `None` means the default thread pool of the C++ code, which
    /// here is a background thread.
    fn get_task_runner(&self, target: OptimizationTarget) -> Option<TaskQueue> {
        self.optimization_target_model_task_runner
            .borrow()
            .get(&target)
            .cloned()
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
        // `emplace` in C++: the runner of the first observer is kept.
        self.optimization_target_model_task_runner
            .borrow_mut()
            .entry(optimization_target)
            .or_insert_with(|| model_task_runner.clone());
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

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::path::{Path, PathBuf};
    use std::rc::{Rc, Weak};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use chromium_base::command_line::CommandLine;
    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use chromium_base::task::TaskQueue;
    use chromium_proto::components::optimization_guide::proto::models::{
        ModelInfo as ModelInfoProto, OptimizationTarget,
    };
    use chromium_proto::wire::Message;
    use components_optimization_guide_s1::optimization_guide_logger::OptimizationGuideLogger;
    use components_optimization_guide_s10::model_provider_registry::ModelProviderRegistry;
    use components_optimization_guide_s12::prediction_model_component_configs::PREDICTION_MODEL_COMPONENT_DELIVERY;
    use components_optimization_guide_s2::model_info::ModelInfo;
    use components_optimization_guide_s2::model_util::{
        get_base_file_name_for_model_info, get_base_file_name_for_models,
    };
    use components_optimization_guide_s2::optimization_target_model_observer::OptimizationTargetModelObserver;
    use components_optimization_guide_s5::delivery::optimization_guide_model_provider::{
        ModelObserverHandle, OptimizationGuideModelProvider,
    };
    use components_update_client_s1::version::Version;

    use super::{PredictionModelComponentUpdateListener, RegisterComponentCallback};

    type Listener = PredictionModelComponentUpdateListener<()>;

    const GEOLOCATION: OptimizationTarget =
        OptimizationTarget::OPTIMIZATION_TARGET_GEOLOCATION_PERMISSION_PREDICTIONS;
    const NOTIFICATION: OptimizationTarget =
        OptimizationTarget::OPTIMIZATION_TARGET_NOTIFICATION_PERMISSION_PREDICTIONS;
    /// Not in the enabled targets, so it goes to the fallback provider.
    const PAGE_TOPICS_V2: OptimizationTarget =
        OptimizationTarget::OPTIMIZATION_TARGET_PAGE_TOPICS_V2;
    /// Not in the enabled targets, so it goes to the fallback provider.
    const PAINFUL_PAGE_LOAD: OptimizationTarget =
        OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD;

    /// A directory that is removed when the test ends. It stands in for
    /// `base::ScopedTempDir`.
    struct TempRoot {
        path: PathBuf,
        next_dir: Cell<usize>,
    }

    impl TempRoot {
        fn new() -> Self {
            static NEXT_ROOT: AtomicUsize = AtomicUsize::new(0);
            let number = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "prediction-model-listener-{}-{number}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create the temporary directory");
            Self {
                path,
                next_dir: Cell::new(0),
            }
        }

        /// `CreateTemporaryDirInDir`: a new directory with a unique name.
        fn new_dir(&self) -> PathBuf {
            let number = self.next_dir.get();
            self.next_dir.set(number + 1);
            let dir = self.path.join(format!("model{number}"));
            std::fs::create_dir_all(&dir).expect("create the model directory");
            dir
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    /// `FakeOptimizationTargetModelObserver`: records the last notification.
    #[derive(Default)]
    struct FakeObserver {
        last_target: Option<OptimizationTarget>,
        last_model_info: Option<ModelInfo>,
        call_count: usize,
    }

    impl FakeObserver {
        fn record(&mut self, target: OptimizationTarget, model_info: Option<&ModelInfo>) {
            self.last_target = Some(target);
            self.last_model_info = model_info.cloned();
            self.call_count += 1;
        }

        fn reset(&mut self) {
            self.last_target = None;
            self.last_model_info = None;
            self.call_count = 0;
        }
    }

    impl OptimizationTargetModelObserver for FakeObserver {
        fn on_model_updated(
            &mut self,
            optimization_target: OptimizationTarget,
            model_info: Option<&ModelInfo>,
        ) {
            self.record(optimization_target, model_info);
        }
    }

    /// `SelfRemovingOptimizationTargetModelObserver`: removes itself from the
    /// listener when it is notified.
    struct SelfRemovingObserver {
        base: FakeObserver,
        listener: Weak<Listener>,
        handle: Option<ModelObserverHandle>,
    }

    impl OptimizationTargetModelObserver for SelfRemovingObserver {
        fn on_model_updated(
            &mut self,
            optimization_target: OptimizationTarget,
            model_info: Option<&ModelInfo>,
        ) {
            self.base.record(optimization_target, model_info);
            if let (Some(listener), Some(handle)) = (self.listener.upgrade(), self.handle.as_ref())
            {
                listener.remove_observer_for_optimization_target_model(optimization_target, handle);
            }
        }
    }

    fn handle<T: OptimizationTargetModelObserver + 'static>(
        observer: &Rc<RefCell<T>>,
    ) -> ModelObserverHandle {
        observer.clone()
    }

    fn new_observer() -> Rc<RefCell<FakeObserver>> {
        Rc::new(RefCell::new(FakeObserver::default()))
    }

    fn new_self_removing_observer(listener: &Rc<Listener>) -> Rc<RefCell<SelfRemovingObserver>> {
        let observer = Rc::new(RefCell::new(SelfRemovingObserver {
            base: FakeObserver::default(),
            listener: Rc::downgrade(listener),
            handle: None,
        }));
        let own_handle = handle(&observer);
        observer.borrow_mut().handle = Some(own_handle);
        observer
    }

    /// The feature list of `InitAndEnableFeatureWithParameters` with the two
    /// enabled targets.
    fn feature_list() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&PREDICTION_MODEL_COMPONENT_DELIVERY, true);
        features.set_param(
            &PREDICTION_MODEL_COMPONENT_DELIVERY,
            "targets",
            &format!("{},{}", GEOLOCATION.0, NOTIFICATION.0),
        );
        features
    }

    /// The registry of the listener, or of the fallback. Its notifications run
    /// on `queue`.
    fn make_registry(queue: &TaskQueue) -> ModelProviderRegistry {
        ModelProviderRegistry::new(
            OptimizationGuideLogger::new(&CommandLine::from_argv(std::iter::empty::<&str>())),
            Histograms::default(),
            queue.clone(),
        )
    }

    fn make_listener(
        fallback: &Rc<ModelProviderRegistry>,
        main: &TaskQueue,
        callback: RegisterComponentCallback<()>,
    ) -> Rc<Listener> {
        let fallback_provider: Rc<dyn OptimizationGuideModelProvider<SchedulingParams = ()>> =
            fallback.clone();
        Listener::new(
            fallback_provider,
            callback,
            make_registry(main),
            main.clone(),
            feature_list(),
        )
    }

    /// The fixture of `PredictionModelComponentUpdateListenerTest`.
    ///
    /// `main` is the sequence of the listener and of the fallback registry. The
    /// C++ tests pass `nullptr` as the model task runner, which means the default
    /// thread pool. An observer here always has a queue, so these tests pass
    /// `background` for it, and the loads of their targets run on that queue.
    /// Loads without an observer run on a background thread.
    struct Fixture {
        main: TaskQueue,
        background: TaskQueue,
        fallback: Rc<ModelProviderRegistry>,
        listener: Rc<Listener>,
        temp: TempRoot,
    }

    impl Fixture {
        fn new() -> Self {
            let main = TaskQueue::default();
            let background = TaskQueue::default();
            let fallback = Rc::new(make_registry(&main));
            let listener = make_listener(&fallback, &main, Box::new(|_, _| {}));
            Self {
                main,
                background,
                fallback,
                listener,
                temp: TempRoot::new(),
            }
        }

        /// Runs the tasks of both queues until neither has any left. This is
        /// the `RunUntil` and `FlushForTesting` of the C++ tests.
        fn run_until_idle(&self) {
            loop {
                self.background.run_until_idle();
                self.main.run_until_idle();
                if self.background.pending_count() > 0 || self.main.pending_count() > 0 {
                    continue;
                }
                if !super::model_loads_pending() {
                    break;
                }
                // A load runs on a background thread. Wait for its reply.
                assert!(
                    self.main.run_until_remote_task(Duration::from_secs(60)),
                    "the background model load replies"
                );
            }
        }

        /// `CreateModelDirectory`: a model file and a serialized model info.
        fn create_model_directory(&self, target: OptimizationTarget, version: i64) -> PathBuf {
            let dir = self.temp.new_dir();
            std::fs::write(dir.join(get_base_file_name_for_models()), "dummy model")
                .expect("write the model file");
            let info = ModelInfoProto {
                optimization_target: Some(target),
                version: Some(version),
                ..Default::default()
            };
            std::fs::write(dir.join(get_base_file_name_for_model_info()), info.encode())
                .expect("write the model info");
            dir
        }

        /// `CreateCorruptModelInfoDirectory`: a model info that does not parse.
        fn create_corrupt_model_info_directory(&self) -> PathBuf {
            let dir = self.temp.new_dir();
            std::fs::write(dir.join(get_base_file_name_for_models()), "dummy model")
                .expect("write the model file");
            std::fs::write(
                dir.join(get_base_file_name_for_model_info()),
                "corrupt proto data",
            )
            .expect("write the model info");
            dir
        }

        fn update(&self, target: OptimizationTarget, version: &str, install_dir: &Path) {
            self.listener
                .maybe_update_model(target, &Version::parse(version), install_dir);
        }

        /// Adds an observer with the default model task runner, which is what
        /// the C++ tests get by passing `nullptr`.
        fn add(&self, target: OptimizationTarget, observer: &ModelObserverHandle) {
            self.add_with_queue(target, &self.background, observer);
        }

        fn add_with_queue(
            &self,
            target: OptimizationTarget,
            queue: &TaskQueue,
            observer: &ModelObserverHandle,
        ) {
            self.listener.add_observer_for_optimization_target_model(
                target,
                None,
                queue.clone(),
                observer.clone(),
            );
        }

        fn remove(&self, target: OptimizationTarget, observer: &ModelObserverHandle) {
            self.listener
                .remove_observer_for_optimization_target_model(target, observer);
        }

        fn model_version(&self, target: OptimizationTarget) -> Option<i64> {
            self.listener
                .get_model_for_testing(target)
                .map(|model| model.version)
        }
    }

    #[test]
    fn add_observer_and_notify() {
        let fx = Fixture::new();
        let target = GEOLOCATION;
        let observer = new_observer();
        let observer_handle = handle(&observer);
        fx.add(target, &observer_handle);
        assert_eq!(observer.borrow().call_count, 0);

        let version = Version::parse("1.2.3.4");
        let install_dir = fx.create_model_directory(target, 123);
        fx.listener
            .maybe_update_model(target, &version, &install_dir);
        fx.run_until_idle();

        let observer_ref = observer.borrow();
        assert_eq!(observer_ref.call_count, 1);
        assert_eq!(observer_ref.last_target, Some(target));
        let model = observer_ref.last_model_info.as_ref().expect("a model");
        assert_eq!(model.version, 123);
        assert_eq!(
            model.model_file_path,
            install_dir.join(get_base_file_name_for_models())
        );
        drop(observer_ref);

        fx.remove(target, &observer_handle);
    }

    #[test]
    fn add_observer_after_ready() {
        let fx = Fixture::new();
        let target = GEOLOCATION;
        let observer = new_observer();
        let observer_handle = handle(&observer);

        let install_dir = fx.create_model_directory(target, 123);
        fx.update(target, "1.2.3.4", &install_dir);
        fx.run_until_idle();
        assert_eq!(fx.model_version(target), Some(123));

        // Notification happens synchronously during AddObserver, because the
        // model is already in the registry.
        fx.add(target, &observer_handle);
        let observer_ref = observer.borrow();
        assert_eq!(observer_ref.call_count, 1);
        assert_eq!(observer_ref.last_target, Some(target));
        assert_eq!(
            observer_ref.last_model_info.as_ref().map(|m| m.version),
            Some(123)
        );
        drop(observer_ref);

        fx.remove(target, &observer_handle);
    }

    #[test]
    fn update_with_older_version() {
        let fx = Fixture::new();
        let target = GEOLOCATION;
        let observer = new_observer();
        let observer_handle = handle(&observer);
        fx.add(target, &observer_handle);

        let install_dir2 = fx.create_model_directory(target, 200);
        fx.update(target, "2.0.0", &install_dir2);
        fx.run_until_idle();
        assert_eq!(observer.borrow().call_count, 1);
        assert_eq!(
            observer
                .borrow()
                .last_model_info
                .as_ref()
                .map(|m| m.version),
            Some(200)
        );
        observer.borrow_mut().reset();

        let install_dir1 = fx.create_model_directory(target, 100);
        fx.update(target, "1.0.0", &install_dir1);
        assert_eq!(observer.borrow().call_count, 0);

        fx.remove(target, &observer_handle);
    }

    #[test]
    fn get_model_without_observer() {
        let fx = Fixture::new();
        let target = GEOLOCATION;
        let install_dir = fx.create_model_directory(target, 123);

        assert_eq!(fx.model_version(target), None);

        fx.update(target, "1.2.3.4", &install_dir);
        fx.run_until_idle();
        assert_eq!(fx.model_version(target), Some(123));
    }

    #[test]
    fn self_removal_during_notification() {
        let fx = Fixture::new();
        let target = GEOLOCATION;
        let observer = new_self_removing_observer(&fx.listener);
        let observer_handle = handle(&observer);

        fx.add(target, &observer_handle);
        assert_eq!(observer.borrow().base.call_count, 0);

        let install_dir = fx.create_model_directory(target, 123);
        fx.update(target, "1.2.3.4", &install_dir);
        fx.run_until_idle();

        {
            let observer_ref = observer.borrow();
            assert_eq!(observer_ref.base.call_count, 1);
            assert_eq!(observer_ref.base.last_target, Some(target));
            assert_eq!(
                observer_ref
                    .base
                    .last_model_info
                    .as_ref()
                    .map(|m| m.version),
                Some(123)
            );
        }

        // Triggering it again does not notify, because the observer was removed.
        let install_dir2 = fx.create_model_directory(target, 200);
        fx.update(target, "2.0.0.0", &install_dir2);
        fx.run_until_idle();
        assert_eq!(fx.model_version(target), Some(200));
        assert_eq!(observer.borrow().base.call_count, 1);
    }

    #[test]
    fn double_notification_mitigation() {
        let fx = Fixture::new();
        let target = GEOLOCATION;
        let observer = new_observer();
        let observer_handle = handle(&observer);

        // Start loading version 1.
        let install_dir1 = fx.create_model_directory(target, 100);
        fx.update(target, "1.0.0", &install_dir1);

        fx.add(target, &observer_handle);
        assert_eq!(observer.borrow().call_count, 0);

        // Update to version 2 before version 1 has finished loading.
        let install_dir2 = fx.create_model_directory(target, 200);
        fx.update(target, "2.0.0", &install_dir2);

        fx.run_until_idle();
        assert_eq!(fx.model_version(target), Some(200));

        // The observer is notified only of version 2. The load of version 1 is
        // discarded, because the expected version is now 2.
        let observer_ref = observer.borrow();
        assert_eq!(observer_ref.call_count, 1);
        assert_eq!(
            observer_ref.last_model_info.as_ref().map(|m| m.version),
            Some(200)
        );
        drop(observer_ref);

        fx.remove(target, &observer_handle);
    }

    #[test]
    fn remove_observer_before_async_notification() {
        let fx = Fixture::new();
        let target = GEOLOCATION;
        let observer = new_observer();
        let observer_handle = handle(&observer);

        let install_dir = fx.create_model_directory(target, 123);
        fx.update(target, "1.2.3.4", &install_dir);

        fx.add(target, &observer_handle);
        assert_eq!(observer.borrow().call_count, 0);

        // Remove the observer before the loading task runs.
        fx.remove(target, &observer_handle);

        fx.run_until_idle();
        assert_eq!(fx.model_version(target), Some(123));
        assert_eq!(observer.borrow().call_count, 0);
    }

    #[test]
    fn on_model_uninstalled() {
        let fx = Fixture::new();
        let target = GEOLOCATION;
        let observer = new_observer();
        let observer_handle = handle(&observer);

        let install_dir = fx.create_model_directory(target, 123);
        fx.update(target, "1.2.3.4", &install_dir);
        fx.run_until_idle();
        assert_eq!(fx.model_version(target), Some(123));

        fx.add(target, &observer_handle);
        assert_eq!(observer.borrow().call_count, 1);

        fx.listener.on_model_uninstalled(target);
        fx.run_until_idle();

        // With the model uninstalled, the observer gets a null model, and the
        // call count goes up.
        let observer_ref = observer.borrow();
        assert_eq!(observer_ref.call_count, 2);
        assert!(observer_ref.last_model_info.is_none());
        drop(observer_ref);
        assert_eq!(fx.model_version(target), None);

        fx.remove(target, &observer_handle);
    }

    #[test]
    fn on_model_uninstalled_cancels_pending_notification() {
        let fx = Fixture::new();
        let target = GEOLOCATION;
        let observer = new_observer();
        let observer_handle = handle(&observer);

        let install_dir = fx.create_model_directory(target, 123);
        fx.update(target, "1.2.3.4", &install_dir);
        fx.add(target, &observer_handle);
        assert_eq!(observer.borrow().call_count, 0);

        // Uninstall before the loading task runs.
        fx.listener.on_model_uninstalled(target);
        fx.run_until_idle();

        // The observer is notified of the uninstall (a null model), but not of
        // the model that was loading.
        let observer_ref = observer.borrow();
        assert_eq!(observer_ref.call_count, 1);
        assert!(observer_ref.last_model_info.is_none());
        drop(observer_ref);

        fx.remove(target, &observer_handle);
    }

    #[test]
    fn self_removal_during_sync_notification() {
        let fx = Fixture::new();
        let target = GEOLOCATION;

        // Set the model as ready.
        let install_dir = fx.create_model_directory(target, 123);
        fx.update(target, "1.2.3.4", &install_dir);
        fx.run_until_idle();
        assert_eq!(fx.model_version(target), Some(123));

        let observer = new_self_removing_observer(&fx.listener);
        let observer_handle = handle(&observer);

        // The observer is notified at once, because the model is ready.
        fx.add(target, &observer_handle);
        {
            let observer_ref = observer.borrow();
            assert_eq!(observer_ref.base.call_count, 1);
            assert_eq!(observer_ref.base.last_target, Some(target));
            assert_eq!(
                observer_ref
                    .base
                    .last_model_info
                    .as_ref()
                    .map(|m| m.version),
                Some(123)
            );
        }

        // Triggering an update does not notify, because the observer was removed.
        let install_dir2 = fx.create_model_directory(target, 200);
        fx.update(target, "2.0.0.0", &install_dir2);
        fx.run_until_idle();
        assert_eq!(fx.model_version(target), Some(200));
        assert_eq!(observer.borrow().base.call_count, 1);
    }

    #[test]
    fn load_failure() {
        let fx = Fixture::new();
        let target = GEOLOCATION;
        let observer = new_observer();
        let observer_handle = handle(&observer);

        // First load a good model.
        let install_dir1 = fx.create_model_directory(target, 100);
        fx.update(target, "1.0.0", &install_dir1);
        fx.run_until_idle();
        assert_eq!(fx.model_version(target), Some(100));

        fx.add(target, &observer_handle);
        assert_eq!(observer.borrow().call_count, 1);
        assert_eq!(
            observer
                .borrow()
                .last_model_info
                .as_ref()
                .map(|m| m.version),
            Some(100)
        );

        // Now update with a directory that does not exist.
        fx.update(target, "2.0.0", Path::new("/invalid_path"));
        fx.run_until_idle();

        // The observer is notified of the model removal.
        let observer_ref = observer.borrow();
        assert_eq!(observer_ref.call_count, 2);
        assert!(observer_ref.last_model_info.is_none());
        drop(observer_ref);

        fx.remove(target, &observer_handle);
    }

    #[test]
    fn empty_install_dir_ignored() {
        let fx = Fixture::new();
        let target = GEOLOCATION;
        let observer = new_observer();
        let observer_handle = handle(&observer);

        // First load a good model.
        let install_dir1 = fx.create_model_directory(target, 100);
        fx.update(target, "1.0.0", &install_dir1);
        fx.run_until_idle();
        assert_eq!(fx.model_version(target), Some(100));

        fx.add(target, &observer_handle);
        assert_eq!(observer.borrow().call_count, 1);
        assert_eq!(
            observer
                .borrow()
                .last_model_info
                .as_ref()
                .map(|m| m.version),
            Some(100)
        );

        // An empty directory is ignored: no task is posted.
        fx.update(target, "2.0.0", Path::new(""));
        fx.run_until_idle();

        // The observer is not notified, and the old model is still active.
        assert_eq!(observer.borrow().call_count, 1);
        assert_eq!(fx.model_version(target), Some(100));

        fx.remove(target, &observer_handle);
    }

    #[test]
    fn corrupt_model_info() {
        let fx = Fixture::new();
        let target = GEOLOCATION;
        let observer = new_observer();
        let observer_handle = handle(&observer);

        // First load a good model.
        let install_dir1 = fx.create_model_directory(target, 100);
        fx.update(target, "1.0.0", &install_dir1);
        fx.run_until_idle();
        assert_eq!(fx.model_version(target), Some(100));

        fx.add(target, &observer_handle);
        assert_eq!(observer.borrow().call_count, 1);
        assert_eq!(
            observer
                .borrow()
                .last_model_info
                .as_ref()
                .map(|m| m.version),
            Some(100)
        );

        // Update with a corrupt model info.
        let install_dir2 = fx.create_corrupt_model_info_directory();
        fx.update(target, "2.0.0", &install_dir2);
        fx.run_until_idle();

        // The observer is notified of the model removal.
        let observer_ref = observer.borrow();
        assert_eq!(observer_ref.call_count, 2);
        assert!(observer_ref.last_model_info.is_none());
        drop(observer_ref);

        fx.remove(target, &observer_handle);
    }

    #[test]
    fn use_observer_task_runner() {
        let fx = Fixture::new();
        let target = GEOLOCATION;
        let observer = new_observer();
        let observer_handle = handle(&observer);
        let observer_queue = TaskQueue::default();

        // Add the observer with its own task runner.
        fx.add_with_queue(target, &observer_queue, &observer_handle);
        assert_eq!(observer.borrow().call_count, 0);

        let install_dir = fx.create_model_directory(target, 123);
        fx.update(target, "1.2.3.4", &install_dir);

        // The load task is posted to the observer's queue, but has not run.
        assert!(observer.borrow().last_model_info.is_none());
        assert!(observer_queue.pending_count() > 0);

        // Run the pending task on the observer's queue. Then the notification
        // runs on the main queue.
        observer_queue.run_until_idle();
        fx.run_until_idle();

        let observer_ref = observer.borrow();
        assert_eq!(observer_ref.call_count, 1);
        assert_eq!(
            observer_ref.last_model_info.as_ref().map(|m| m.version),
            Some(123)
        );
        drop(observer_ref);

        fx.remove(target, &observer_handle);
    }

    #[test]
    fn task_runner_cleared_on_observer_removal() {
        let fx = Fixture::new();
        let target = GEOLOCATION;
        let observer = new_observer();
        let observer_handle = handle(&observer);
        let observer_queue = TaskQueue::default();

        // Add the observer with its own task runner, then remove it. Since it
        // was the only observer, the task runner is cleared.
        fx.add_with_queue(target, &observer_queue, &observer_handle);
        fx.remove(target, &observer_handle);

        let install_dir = fx.create_model_directory(target, 123);
        fx.update(target, "1.2.3.4", &install_dir);

        // The update uses the default task runner, not the observer's queue.
        assert_eq!(observer_queue.pending_count(), 0);

        // The model still loads through the default task runner.
        fx.run_until_idle();
        assert_eq!(fx.model_version(target), Some(123));
    }

    #[test]
    fn register_callback_called() {
        let mut fx = Fixture::new();
        let target = GEOLOCATION;

        // The recorder stands in for the mock callback: it lists each call.
        let registered = Rc::new(RefCell::new(Vec::new()));
        let recorder = registered.clone();
        let callback: RegisterComponentCallback<()> =
            Box::new(move |target, _listener| recorder.borrow_mut().push(target));

        // Re-create the listener with this callback.
        fx.listener = make_listener(&fx.fallback, &fx.main, callback);

        // Adding an observer for a migrated target triggers the callback.
        let observer = new_observer();
        let observer_handle = handle(&observer);
        fx.add(target, &observer_handle);
        assert_eq!(*registered.borrow(), vec![target]);

        // Adding an observer again for the same target does not.
        let observer2 = new_observer();
        let observer2_handle = handle(&observer2);
        fx.add(target, &observer2_handle);
        assert_eq!(*registered.borrow(), vec![target]);

        // Adding an observer for a target that is not migrated does not trigger
        // the callback, and the observer goes to the fallback provider.
        let observer3 = new_observer();
        let observer3_handle = handle(&observer3);
        fx.add(PAGE_TOPICS_V2, &observer3_handle);
        assert_eq!(*registered.borrow(), vec![target]);
        assert!(fx.fallback.is_registered(PAGE_TOPICS_V2));

        fx.remove(target, &observer_handle);
        fx.remove(target, &observer2_handle);
        fx.remove(PAGE_TOPICS_V2, &observer3_handle);
    }

    #[test]
    fn reroute_non_migrated_target() {
        let fx = Fixture::new();
        let target = PAGE_TOPICS_V2;
        let observer = new_observer();
        let observer_handle = handle(&observer);

        fx.add(target, &observer_handle);
        assert!(fx.fallback.is_registered(target));

        fx.remove(target, &observer_handle);
        assert!(!fx.fallback.is_registered(target));
    }

    #[test]
    fn multiple_targets_independent_observers() {
        let fx = Fixture::new();
        let target1 = GEOLOCATION;
        let target2 = NOTIFICATION;

        let observer1 = new_observer();
        let observer1_handle = handle(&observer1);
        let observer2 = new_observer();
        let observer2_handle = handle(&observer2);

        let queue1 = TaskQueue::default();
        let queue2 = TaskQueue::default();

        fx.add_with_queue(target1, &queue1, &observer1_handle);
        fx.add_with_queue(target2, &queue2, &observer2_handle);
        assert_eq!(observer1.borrow().call_count, 0);
        assert_eq!(observer2.borrow().call_count, 0);

        let install_dir1 = fx.create_model_directory(target1, 100);
        let install_dir2 = fx.create_model_directory(target2, 200);
        fx.update(target1, "1.0.0", &install_dir1);
        fx.update(target2, "2.0.0", &install_dir2);

        // Each load task is posted to the queue of its own target.
        assert!(queue1.pending_count() > 0);
        assert!(queue2.pending_count() > 0);

        queue1.run_until_idle();
        queue2.run_until_idle();
        fx.run_until_idle();

        {
            let observer1_ref = observer1.borrow();
            assert_eq!(observer1_ref.call_count, 1);
            assert_eq!(observer1_ref.last_target, Some(target1));
            assert_eq!(
                observer1_ref.last_model_info.as_ref().map(|m| m.version),
                Some(100)
            );
        }
        {
            let observer2_ref = observer2.borrow();
            assert_eq!(observer2_ref.call_count, 1);
            assert_eq!(observer2_ref.last_target, Some(target2));
            assert_eq!(
                observer2_ref.last_model_info.as_ref().map(|m| m.version),
                Some(200)
            );
        }

        // Each target has its own model.
        assert_eq!(fx.model_version(target1), Some(100));
        assert_eq!(fx.model_version(target2), Some(200));

        // Uninstalling target1 affects only target1.
        fx.listener.on_model_uninstalled(target1);
        assert_eq!(observer1.borrow().call_count, 2);
        assert!(observer1.borrow().last_model_info.is_none());
        assert_eq!(fx.model_version(target1), None);
        assert_eq!(observer2.borrow().call_count, 1);
        assert_eq!(fx.model_version(target2), Some(200));

        fx.remove(target1, &observer1_handle);
        fx.remove(target2, &observer2_handle);
    }

    #[test]
    fn override_target_model_for_testing() {
        let fx = Fixture::new();
        let target = GEOLOCATION;
        let observer = new_observer();
        let observer_handle = handle(&observer);
        fx.add(target, &observer_handle);
        assert_eq!(observer.borrow().call_count, 0);

        let override_info = ModelInfo {
            model_file_path: fx.temp.path.join("override_model.tflite"),
            additional_files: Vec::new(),
            version: 42,
            model_metadata: None,
        };
        fx.listener
            .override_target_model_for_testing(target, Some(override_info.clone()));

        {
            let observer_ref = observer.borrow();
            assert_eq!(observer_ref.call_count, 1);
            assert_eq!(observer_ref.last_target, Some(target));
            let model = observer_ref.last_model_info.as_ref().expect("a model");
            assert_eq!(model.version, 42);
            assert_eq!(model.model_file_path, override_info.model_file_path);
        }
        assert_eq!(fx.model_version(target), Some(42));

        // Overriding with None removes the model.
        fx.listener.override_target_model_for_testing(target, None);
        assert_eq!(observer.borrow().call_count, 2);
        assert!(observer.borrow().last_model_info.is_none());
        assert_eq!(fx.model_version(target), None);

        fx.remove(target, &observer_handle);
    }

    #[test]
    fn override_target_model_for_testing_forwards_non_migrated_target() {
        let fx = Fixture::new();
        let target = PAINFUL_PAGE_LOAD;
        let observer = new_observer();
        let observer_handle = handle(&observer);
        fx.add(target, &observer_handle);
        assert_eq!(observer.borrow().call_count, 0);

        let override_info = ModelInfo {
            model_file_path: fx.temp.path.join("fallback_model.tflite"),
            additional_files: Vec::new(),
            version: 99,
            model_metadata: None,
        };
        fx.listener
            .override_target_model_for_testing(target, Some(override_info));

        {
            let observer_ref = observer.borrow();
            assert_eq!(observer_ref.call_count, 1);
            assert_eq!(observer_ref.last_target, Some(target));
            assert_eq!(
                observer_ref.last_model_info.as_ref().map(|m| m.version),
                Some(99)
            );
        }
        assert_eq!(fx.model_version(target), None);
        assert_eq!(
            fx.fallback.get_model(target).map(|model| model.version),
            Some(99)
        );

        // Overriding with None removes the model from the fallback provider.
        fx.listener.override_target_model_for_testing(target, None);
        assert_eq!(observer.borrow().call_count, 2);
        assert!(observer.borrow().last_model_info.is_none());
        assert!(fx.fallback.get_model(target).is_none());

        fx.remove(target, &observer_handle);
    }
}
