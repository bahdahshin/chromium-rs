// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/service/model_load_manager.h` and `.cc`.
//!
//! `ModelLoadManager` loads the models of the data types that the user wants,
//! and stops the others. It tells its delegate when all types that are wanted
//! are ready to configure.
//!
//! The C++ `WeakPtr`s that are invalidated by `Stop()` and by
//! `LoadDesiredTypes()` are generation numbers here: a callback does its work
//! only while the generation it was made in is the current one.
//!
//! The C++ `base::OneShotTimer` and `base::ElapsedTimer` use the sequence of the
//! manager. Here the caller gives the [`TaskQueue`], and the timer is a delayed
//! task on it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use components_sync_base_2::data_type::{data_type_histogram_value, DataType, DataTypeSet};
use components_sync_s1::base::deletion_origin::Location;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s2::model::model_error::{ModelError, ModelErrorType};
use components_sync_s2::service::configure_context::ConfigureContext;
use components_sync_s3::service::sync_error::SyncError;
use components_sync_s9::data_type_controller::{
    DataTypeController, ModelLoadCallback, PreconditionContext, PreconditionState, State, TypeMap,
};

/// `FROM_HERE` of this file.
macro_rules! from_here {
    () => {
        Location {
            file_name: file!(),
            line_number: line!() as i32,
        }
    };
}

/// `kSyncLoadModelsTimeoutDuration`.
pub const SYNC_LOAD_MODELS_TIMEOUT_DURATION: TimeDelta = TimeDelta::from_secs(30);

thread_local! {
    static UMA_HISTOGRAMS: Histograms = Histograms::default();
}

/// The histograms that the manager recorded on this thread.
pub fn uma_histograms() -> Histograms {
    UMA_HISTOGRAMS.with(|histograms| histograms.clone())
}

/// `ModelLoadManagerDelegate`.
pub trait ModelLoadManagerDelegate {
    /// All types that are wanted can be configured.
    fn on_all_data_types_ready_for_configure(&mut self);
    /// A type is about to stop, with the error that stops it, if any.
    fn on_single_data_type_will_stop(&mut self, data_type: DataType, error: Option<&SyncError>);
}

/// The delegate, shared with the owner of the manager.
pub type Delegate = Rc<RefCell<dyn ModelLoadManagerDelegate>>;

/// The state of the manager. Callbacks reach it through a `Weak`.
struct Inner<P: ?Sized + 'static> {
    controllers: Rc<TypeMap<P>>,
    delegate: Delegate,
    task_queue: Rc<TaskQueue>,
    configure_context: Option<ConfigureContext>,
    preferred_types_without_errors: DataTypeSet,
    load_models_timeout_task: Option<TaskId>,
    /// `load_models_elapsed_timer_`: set while the models are loading.
    load_models_start: Option<TimeTicks>,
    delegate_waiting_for_ready_for_configure: bool,
    /// The generation of `weak_ptr_factory_`: `Stop()` changes it.
    weak_generation: u64,
    /// The generation of `load_models_weak_ptr_factory_`: `LoadDesiredTypes()`
    /// and `Stop()` change it.
    load_models_generation: u64,
}

type Shared<P> = Rc<RefCell<Inner<P>>>;

/// `ModelLoadManager`.
pub struct ModelLoadManager<P: ?Sized + 'static> {
    shared: Shared<P>,
}

/// `ModelIsLoadedOrFailed`.
fn model_is_loaded_or_failed(state: State) -> bool {
    match state {
        State::NotRunning | State::ModelStarting | State::Stopping => false,
        State::ModelLoaded | State::Running | State::Failed => true,
    }
}

/// `StopDatatypeImpl`: tells the delegate, then stops the controller.
fn stop_datatype_impl<P: ?Sized + 'static>(
    delegate: &Delegate,
    error: Option<&SyncError>,
    metadata_fate: SyncStopMetadataFate,
    dtc: &DataTypeController<P>,
    callback: Box<dyn FnOnce()>,
) {
    delegate
        .borrow_mut()
        .on_single_data_type_will_stop(dtc.data_type(), error);
    dtc.stop(metadata_fate, callback);
}

/// `NotifyDelegateIfReadyForConfigure`.
fn notify_delegate_if_ready_for_configure<P: ?Sized + 'static>(shared: &Shared<P>) {
    let delegate = {
        let mut inner = shared.borrow_mut();
        if !inner.delegate_waiting_for_ready_for_configure {
            return;
        }
        let all_loaded_or_failed = inner
            .preferred_types_without_errors
            .iter()
            .all(|data_type| {
                inner
                    .controllers
                    .get(&data_type)
                    .is_some_and(|dtc| model_is_loaded_or_failed(dtc.state()))
            });
        if !all_loaded_or_failed {
            return;
        }
        if let Some(start) = inner.load_models_start.take() {
            let elapsed = inner.task_queue.now_ticks() - start;
            UMA_HISTOGRAMS.with(|histograms| {
                histograms.record(
                    "Sync.ModelLoadManager.LoadModelsElapsedTime",
                    elapsed.in_millis(),
                )
            });
        }
        if let Some(task) = inner.load_models_timeout_task.take() {
            inner.task_queue.cancel(task);
        }
        inner.delegate_waiting_for_ready_for_configure = false;
        inner.delegate.clone()
    };
    delegate
        .borrow_mut()
        .on_all_data_types_ready_for_configure();
}

/// `ModelLoadCallback(type, error)`: the models of `data_type` are loaded, or
/// they failed to load.
fn model_load_callback<P: ?Sized + 'static>(
    shared: &Shared<P>,
    data_type: DataType,
    error: Option<&ModelError>,
) {
    if let Some(error) = error {
        let (controllers, delegate) = {
            let mut inner = shared.borrow_mut();
            inner.preferred_types_without_errors.remove(data_type);
            (inner.controllers.clone(), inner.delegate.clone())
        };
        if let Some(dtc) = controllers.get(&data_type) {
            let sync_error = SyncError::create_from_model_error(error);
            stop_datatype_impl(
                &delegate,
                Some(&sync_error),
                SyncStopMetadataFate::KeepMetadata,
                dtc.as_ref(),
                Box::new(|| {}),
            );
        }
        notify_delegate_if_ready_for_configure(shared);
        return;
    }
    let is_preferred = shared
        .borrow()
        .preferred_types_without_errors
        .has(data_type);
    if !is_preferred {
        return;
    }
    notify_delegate_if_ready_for_configure(shared);
}

/// `LoadModelsForType`.
fn load_models_for_type<P: ?Sized + 'static>(shared: &Shared<P>, data_type: DataType) {
    let (controllers, configure_context, weak_generation) = {
        let inner = shared.borrow();
        (
            inner.controllers.clone(),
            inner.configure_context.clone(),
            inner.weak_generation,
        )
    };
    let Some(dtc) = controllers.get(&data_type) else {
        return;
    };
    if dtc.state() == State::Failed {
        let error = ModelError::new(
            from_here!(),
            ModelErrorType::ModelLoadManagerDataTypeInFailedState,
        );
        model_load_callback(shared, data_type, Some(&error));
        return;
    }
    assert_eq!(dtc.state(), State::NotRunning);
    let Some(configure_context) = configure_context else {
        return;
    };
    let weak: Weak<RefCell<Inner<P>>> = Rc::downgrade(shared);
    let callback: ModelLoadCallback = Rc::new(move |error: &Option<ModelError>| {
        let Some(shared) = weak.upgrade() else {
            return;
        };
        if shared.borrow().weak_generation != weak_generation {
            return;
        }
        model_load_callback(&shared, data_type, error.as_ref());
    });
    dtc.load_models(&configure_context, callback);
}

/// `LoadDesiredTypes`.
fn load_desired_types<P: ?Sized + 'static>(shared: &Shared<P>) {
    let (types, controllers, load_models_generation) = {
        let mut inner = shared.borrow_mut();
        inner.load_models_generation += 1;
        inner.load_models_start = Some(inner.task_queue.now_ticks());
        (
            inner.preferred_types_without_errors,
            inner.controllers.clone(),
            inner.load_models_generation,
        )
    };
    for data_type in types.iter() {
        let Some(dtc) = controllers.get(&data_type) else {
            continue;
        };
        match dtc.state() {
            State::NotRunning => load_models_for_type(shared, data_type),
            State::Stopping => {
                let weak = Rc::downgrade(shared);
                dtc.stop(
                    SyncStopMetadataFate::KeepMetadata,
                    Box::new(move || {
                        let Some(shared) = weak.upgrade() else {
                            return;
                        };
                        if shared.borrow().load_models_generation != load_models_generation {
                            return;
                        }
                        load_models_for_type(&shared, data_type);
                    }),
                );
            }
            _ => {}
        }
    }
    start_load_models_timeout(shared);
    notify_delegate_if_ready_for_configure(shared);
}

/// `load_models_timeout_timer_.Start(...)`: restarts the timeout.
fn start_load_models_timeout<P: ?Sized + 'static>(shared: &Shared<P>) {
    let (task_queue, previous) = {
        let mut inner = shared.borrow_mut();
        (
            inner.task_queue.clone(),
            inner.load_models_timeout_task.take(),
        )
    };
    if let Some(previous) = previous {
        task_queue.cancel(previous);
    }
    let weak = Rc::downgrade(shared);
    let task = task_queue.post_delayed(SYNC_LOAD_MODELS_TIMEOUT_DURATION, move || {
        if let Some(shared) = weak.upgrade() {
            on_load_models_timeout(&shared);
        }
    });
    shared.borrow_mut().load_models_timeout_task = Some(task);
}

/// `OnLoadModelsTimeout`: the types that have not loaded in time are removed.
fn on_load_models_timeout<P: ?Sized + 'static>(shared: &Shared<P>) {
    {
        let mut inner = shared.borrow_mut();
        inner.load_models_timeout_task = None;
        let types = inner.preferred_types_without_errors;
        for data_type in types.iter() {
            let loaded = inner
                .controllers
                .get(&data_type)
                .is_some_and(|dtc| model_is_loaded_or_failed(dtc.state()));
            if !loaded {
                UMA_HISTOGRAMS.with(|histograms| {
                    histograms.record(
                        "Sync.ModelLoadManager.LoadModelsTimeout",
                        data_type_histogram_value(data_type) as i64,
                    )
                });
                inner.preferred_types_without_errors.remove(data_type);
            }
        }
    }
    notify_delegate_if_ready_for_configure(shared);
}

impl<P: ?Sized + 'static> ModelLoadManager<P> {
    /// `ModelLoadManager::ModelLoadManager`. `controllers` holds the data type
    /// controllers, and `task_queue` runs the timeout.
    pub fn new(controllers: Rc<TypeMap<P>>, delegate: Delegate, task_queue: Rc<TaskQueue>) -> Self {
        Self {
            shared: Rc::new(RefCell::new(Inner {
                controllers,
                delegate,
                task_queue,
                configure_context: None,
                preferred_types_without_errors: DataTypeSet::default(),
                load_models_timeout_task: None,
                load_models_start: None,
                delegate_waiting_for_ready_for_configure: false,
                weak_generation: 0,
                load_models_generation: 0,
            })),
        }
    }

    /// `Configure`: stops the types that are not wanted, and loads the wanted
    /// ones. `preferred_types_without_errors` is a subset of `preferred_types`.
    pub fn configure(
        &self,
        preferred_types_without_errors: DataTypeSet,
        preferred_types: DataTypeSet,
        context: &ConfigureContext,
    ) {
        debug_assert!(preferred_types.has_all(preferred_types_without_errors));
        let (controllers, delegate, sync_mode_changed) = {
            let mut inner = self.shared.borrow_mut();
            let sync_mode_changed = inner
                .configure_context
                .as_ref()
                .is_some_and(|previous| previous.sync_mode != context.sync_mode);
            inner.configure_context = Some(context.clone());
            let mut wanted = DataTypeSet::default();
            for data_type in preferred_types_without_errors.iter() {
                if let Some(dtc) = inner.controllers.get(&data_type) {
                    assert_ne!(dtc.state(), State::Failed);
                    wanted.put(data_type);
                }
            }
            inner.preferred_types_without_errors = wanted;
            inner.delegate_waiting_for_ready_for_configure = true;
            (
                inner.controllers.clone(),
                inner.delegate.clone(),
                sync_mode_changed,
            )
        };
        if sync_mode_changed {
            for dtc in controllers.values() {
                stop_datatype_impl(
                    &delegate,
                    None,
                    SyncStopMetadataFate::ClearMetadata,
                    dtc.as_ref(),
                    Box::new(|| {}),
                );
            }
        } else {
            let wanted = self.shared.borrow().preferred_types_without_errors;
            for dtc in controllers.values() {
                if wanted.has(dtc.data_type()) {
                    continue;
                }
                let mut metadata_fate = SyncStopMetadataFate::KeepMetadata;
                let precondition = dtc.get_precondition_state(&PreconditionContext {
                    account_managed_status: context.account_managed_status,
                });
                if !preferred_types.has(dtc.data_type())
                    || precondition == PreconditionState::MustStopAndClearData
                {
                    metadata_fate = SyncStopMetadataFate::ClearMetadata;
                }
                stop_datatype_impl(
                    &delegate,
                    None,
                    metadata_fate,
                    dtc.as_ref(),
                    Box::new(|| {}),
                );
            }
        }
        load_desired_types(&self.shared);
    }

    /// `StopDatatype`: stops one type with `error`. A type without a controller
    /// is not stopped.
    pub fn stop_datatype(
        &self,
        data_type: DataType,
        metadata_fate: SyncStopMetadataFate,
        error: SyncError,
    ) {
        let (controllers, delegate) = {
            let mut inner = self.shared.borrow_mut();
            inner.preferred_types_without_errors.remove(data_type);
            (inner.controllers.clone(), inner.delegate.clone())
        };
        if let Some(dtc) = controllers.get(&data_type) {
            stop_datatype_impl(
                &delegate,
                Some(&error),
                metadata_fate,
                dtc.as_ref(),
                Box::new(|| {}),
            );
        }
        notify_delegate_if_ready_for_configure(&self.shared);
    }

    /// `Stop`: stops all types, and cancels all pending loads and timeouts.
    pub fn stop(&self, metadata_fate: SyncStopMetadataFate) {
        let (controllers, delegate) = {
            let mut inner = self.shared.borrow_mut();
            inner.weak_generation += 1;
            inner.load_models_generation += 1;
            (inner.controllers.clone(), inner.delegate.clone())
        };
        for dtc in controllers.values() {
            stop_datatype_impl(
                &delegate,
                None,
                metadata_fate,
                dtc.as_ref(),
                Box::new(|| {}),
            );
        }
        let mut inner = self.shared.borrow_mut();
        if let Some(task) = inner.load_models_timeout_task.take() {
            inner.task_queue.cancel(task);
        }
        inner.delegate_waiting_for_ready_for_configure = false;
        inner.preferred_types_without_errors = DataTypeSet::default();
    }
}

impl<P: ?Sized + 'static> Drop for ModelLoadManager<P> {
    fn drop(&mut self) {
        // The C++ timer stops when it is destroyed.
        if let Ok(mut inner) = self.shared.try_borrow_mut() {
            if let Some(task) = inner.load_models_timeout_task.take() {
                inner.task_queue.cancel(task);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! Ports of `model_load_manager_unittest.cc`. The fake model is
    //! `FakeDataTypeControllerDelegate`, the fake delegate of the manager
    //! records the calls, and the timeout runs on the mock clock of the
    //! [`TaskQueue`].

    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_base::value::List;
    use components_sync_base_2::data_type::{DataType, DataTypeSet};
    use components_sync_s1::base::deletion_origin::Location;
    use components_sync_s1::base::sync_mode::SyncMode;
    use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
    use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
    use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
    use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
    use components_sync_s2::model::model_error::{ModelError, ModelErrorHandler, ModelErrorType};
    use components_sync_s2::service::configure_context::ConfigureContext;
    use components_sync_s3::service::sync_error::{ErrorType, SyncError};
    use components_sync_s7::engine::data_type_activation_response::DataTypeActivationResponse;
    use components_sync_s9::data_type_controller::{
        DataTypeController, DelegateRef, State, TypeMap,
    };

    use super::{ModelLoadManager, ModelLoadManagerDelegate, SYNC_LOAD_MODELS_TIMEOUT_DURATION};

    type Response = DataTypeActivationResponse<()>;

    /// The `FROM_HERE` of the test error, `ModelError(FROM_HERE, kGenericTestError)`.
    fn generic_error() -> ModelError {
        ModelError::new(from_here!(), ModelErrorType::GenericTestError)
    }

    /// `BuildConfigureContext(sync_mode)`.
    fn ctx(sync_mode: SyncMode) -> ConfigureContext {
        ConfigureContext {
            sync_mode,
            cache_guid: "test_cache_guid".to_owned(),
            ..ConfigureContext::default()
        }
    }

    fn set(types: &[DataType]) -> DataTypeSet {
        DataTypeSet::from_types(types)
    }

    /// `FakeDataTypeControllerDelegate`: the model of one sync mode.
    struct FakeModel {
        data_type: DataType,
        manual_model_start_enabled: bool,
        sync_started: bool,
        clear_metadata_count: usize,
        start_callback: Option<Box<dyn FnOnce(Box<Response>)>>,
        error_handler: ModelErrorHandler,
        model_error: Option<ModelError>,
    }

    impl DataTypeControllerDelegate for FakeModel {
        type ActivationResponse = Response;

        fn on_sync_starting(
            &mut self,
            request: &DataTypeActivationRequest,
            callback: Box<dyn FnOnce(Box<Response>)>,
        ) {
            self.sync_started = true;
            self.error_handler = request.error_handler.clone();
            // If the model has already experienced the error, report it at once.
            if let Some(error) = self.model_error.clone() {
                if let Some(handler) = self.error_handler.clone() {
                    handler(&error);
                }
                return;
            }
            if self.manual_model_start_enabled {
                self.start_callback = Some(callback);
            } else {
                callback(Box::<Response>::default());
            }
        }

        fn on_sync_stopping(&mut self, metadata_fate: SyncStopMetadataFate) {
            if metadata_fate == SyncStopMetadataFate::ClearMetadata {
                self.clear_metadata_count += 1;
            }
            self.sync_started = false;
        }

        fn get_unsynced_data_count(&mut self, callback: Box<dyn FnOnce(usize)>) {
            callback(0);
        }

        fn get_all_nodes_for_debugging(&mut self, callback: Box<dyn FnOnce(List)>) {
            callback(List::new());
        }

        fn get_type_entities_count_for_debugging(
            &self,
            callback: Box<dyn FnOnce(&TypeEntitiesCount)>,
        ) {
            callback(&TypeEntitiesCount::new(self.data_type));
        }

        fn record_memory_usage_and_counts_histograms(&mut self) {}

        fn clear_metadata_if_stopped(&mut self) {
            // If Sync is not actually stopped, the call is ignored.
            if self.sync_started {
                return;
            }
            self.clear_metadata_count += 1;
        }

        fn report_bridge_error_for_test(&mut self) {
            let error = generic_error();
            self.model_error = Some(error.clone());
            self.start_callback = None;
            if let Some(handler) = self.error_handler.clone() {
                handler(&error);
            }
        }
    }

    /// A handle to a fake model that the test drives.
    #[derive(Clone)]
    struct Model(Rc<RefCell<FakeModel>>);

    impl Model {
        fn enable_manual_model_start(&self) {
            self.0.borrow_mut().manual_model_start_enabled = true;
        }

        /// `SimulateModelStartFinished()`. The callback runs after the borrow
        /// ends, since it can start or stop the controller again.
        fn simulate_model_start_finished(&self) {
            assert!(self.0.borrow().manual_model_start_enabled);
            let callback = self.0.borrow_mut().start_callback.take();
            if let Some(callback) = callback {
                callback(Box::<Response>::default());
            }
        }

        /// `SimulateModelError(ModelError(FROM_HERE, kGenericTestError))`. The
        /// handler runs after the borrow ends.
        fn simulate_model_error(&self) {
            let error = generic_error();
            let handler = {
                let mut model = self.0.borrow_mut();
                model.model_error = Some(error.clone());
                model.start_callback = None;
                model.error_handler.clone()
            };
            if let Some(handler) = handler {
                handler(&error);
            }
        }

        fn clear_metadata_count(&self) -> usize {
            self.0.borrow().clear_metadata_count
        }
    }

    /// `MockModelLoadManagerDelegate`: counts the calls.
    #[derive(Default)]
    struct MockDelegate {
        ready_calls: usize,
        stopped_types: Vec<DataType>,
    }

    impl ModelLoadManagerDelegate for MockDelegate {
        fn on_all_data_types_ready_for_configure(&mut self) {
            self.ready_calls += 1;
        }

        fn on_single_data_type_will_stop(
            &mut self,
            data_type: DataType,
            _error: Option<&SyncError>,
        ) {
            self.stopped_types.push(data_type);
        }
    }

    /// The controllers, their models and the delegate of one test. The
    /// controllers are added before [`Harness::start`], as the C++ test adds them
    /// to `controllers_` before it builds the manager.
    struct Harness {
        controllers: TypeMap<()>,
        shared_controllers: Option<Rc<TypeMap<()>>>,
        models: BTreeMap<DataType, (Model, Option<Model>)>,
        delegate: Rc<RefCell<MockDelegate>>,
        task_queue: Rc<TaskQueue>,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                controllers: BTreeMap::new(),
                shared_controllers: None,
                models: BTreeMap::new(),
                delegate: Rc::new(RefCell::new(MockDelegate::default())),
                task_queue: Rc::new(TaskQueue::default()),
            }
        }

        /// `controllers_[type] = FakeDataTypeController(type)`.
        fn add(&mut self, data_type: DataType) {
            self.add_with_transport(data_type, false);
        }

        /// `FakeDataTypeController(type, enable_transport_only_model)`.
        fn add_with_transport(&mut self, data_type: DataType, enable_transport: bool) {
            let full = Rc::new(RefCell::new(FakeModel {
                data_type,
                manual_model_start_enabled: false,
                sync_started: false,
                clear_metadata_count: 0,
                start_callback: None,
                error_handler: None,
                model_error: None,
            }));
            let full_delegate: DelegateRef<()> = full.clone();
            let mut transport_model = None;
            let mut transport_delegate: Option<DelegateRef<()>> = None;
            if enable_transport {
                let model = Rc::new(RefCell::new(FakeModel {
                    data_type,
                    manual_model_start_enabled: false,
                    sync_started: false,
                    clear_metadata_count: 0,
                    start_callback: None,
                    error_handler: None,
                    model_error: None,
                }));
                transport_delegate = Some(model.clone());
                transport_model = Some(Model(model));
            }
            let controller =
                DataTypeController::new(data_type, full_delegate, transport_delegate, None);
            self.controllers.insert(data_type, Box::new(controller));
            self.models
                .insert(data_type, (Model(full), transport_model));
        }

        /// Builds the manager on the controllers that were added.
        fn start(&mut self) -> ModelLoadManager<()> {
            let controllers = Rc::new(std::mem::take(&mut self.controllers));
            self.shared_controllers = Some(controllers.clone());
            ModelLoadManager::new(controllers, self.delegate.clone(), self.task_queue.clone())
        }

        /// `GetController(type)->state()`.
        fn state(&self, data_type: DataType) -> State {
            self.controllers()
                .get(&data_type)
                .expect("controller was added")
                .state()
        }

        fn controllers(&self) -> &TypeMap<()> {
            self.shared_controllers
                .as_deref()
                .expect("start() was called")
        }

        /// `GetController(type)->model()`: the model of the full sync mode.
        fn model(&self, data_type: DataType) -> Model {
            self.models
                .get(&data_type)
                .expect("controller was added")
                .0
                .clone()
        }

        /// `GetController(type)->model(SyncMode::kTransportOnly)`.
        fn transport_model(&self, data_type: DataType) -> Model {
            self.models
                .get(&data_type)
                .expect("controller was added")
                .1
                .clone()
                .expect("transport model was enabled")
        }

        /// The calls of `OnAllDataTypesReadyForConfigure` since the last call.
        fn take_ready(&self) -> usize {
            std::mem::take(&mut self.delegate.borrow_mut().ready_calls)
        }

        /// The calls of `OnSingleDataTypeWillStop` since the last call.
        fn take_stopped(&self) -> Vec<DataType> {
            std::mem::take(&mut self.delegate.borrow_mut().stopped_types)
        }
    }

    /// Checks the types of `actual` against `expected`, in any order.
    fn assert_types(actual: Vec<DataType>, expected: &[DataType]) {
        assert_eq!(actual.len(), expected.len(), "{actual:?} vs {expected:?}");
        for data_type in expected {
            assert!(actual.contains(data_type), "{actual:?} vs {expected:?}");
        }
    }

    #[test]
    fn simple_model_start() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        h.add(DataType::Apps);
        let manager = h.start();
        let types = set(&[DataType::Bookmarks, DataType::Apps]);
        assert_eq!(h.state(DataType::Bookmarks), State::NotRunning);
        assert_eq!(h.state(DataType::Apps), State::NotRunning);

        // Configure() kicks off model loading.
        manager.configure(types, types, &ctx(SyncMode::Full));

        assert_eq!(h.take_ready(), 1);
        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);
        assert_eq!(h.state(DataType::Apps), State::ModelLoaded);
    }

    #[test]
    fn stop_after_finish() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        let manager = h.start();
        let types = set(&[DataType::Bookmarks]);
        manager.configure(types, types, &ctx(SyncMode::Full));
        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);

        manager.stop(SyncStopMetadataFate::KeepMetadata);

        assert_types(h.take_stopped(), &[DataType::Bookmarks]);
        assert_eq!(h.state(DataType::Bookmarks), State::NotRunning);
        assert_eq!(h.model(DataType::Bookmarks).clear_metadata_count(), 0);
    }

    #[test]
    fn model_load_fail() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        h.model(DataType::Bookmarks).simulate_model_error();
        let manager = h.start();
        let types = set(&[DataType::Bookmarks]);

        manager.configure(types, types, &ctx(SyncMode::Full));

        assert_types(h.take_stopped(), &[DataType::Bookmarks]);
        assert_eq!(h.state(DataType::Bookmarks), State::Failed);
    }

    #[test]
    fn stop_after_configuration() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        let manager = h.start();
        let types = set(&[DataType::Bookmarks]);
        manager.configure(types, types, &ctx(SyncMode::Full));
        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);
        assert!(h.take_stopped().is_empty());

        // A runtime error stops the type.
        h.model(DataType::Bookmarks).simulate_model_error();

        assert_types(h.take_stopped(), &[DataType::Bookmarks]);
        assert_eq!(h.state(DataType::Bookmarks), State::Failed);
    }

    #[test]
    fn on_all_data_types_ready_for_configure() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        h.add(DataType::Apps);
        h.model(DataType::Bookmarks).enable_manual_model_start();
        h.model(DataType::Apps).enable_manual_model_start();
        let manager = h.start();
        let types = set(&[DataType::Bookmarks, DataType::Apps]);

        manager.configure(types, types, &ctx(SyncMode::Full));

        // Apps is still loading, so the delegate is not told yet.
        assert_eq!(h.state(DataType::Bookmarks), State::ModelStarting);
        assert_eq!(h.state(DataType::Apps), State::ModelStarting);
        assert_eq!(h.take_ready(), 0);

        // Finish loading Bookmarks, but Apps is still loading.
        h.model(DataType::Bookmarks).simulate_model_start_finished();
        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);
        assert_eq!(h.take_ready(), 0);

        // Finishing Apps triggers OnAllDataTypesReadyForConfigure.
        h.model(DataType::Apps).simulate_model_start_finished();
        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);
        assert_eq!(h.state(DataType::Apps), State::ModelLoaded);
        assert_eq!(h.take_ready(), 1);

        // A reduced set of types whose models are loaded is ready at once.
        let reduced_types = set(&[DataType::Apps]);
        manager.configure(reduced_types, reduced_types, &ctx(SyncMode::Full));

        assert_eq!(h.state(DataType::Bookmarks), State::NotRunning);
        assert_eq!(h.state(DataType::Apps), State::ModelLoaded);
        assert_eq!(h.take_ready(), 1);
        assert_eq!(h.model(DataType::Bookmarks).clear_metadata_count(), 1);
    }

    #[test]
    fn on_all_data_types_ready_for_configure_failed_load_models() {
        let mut h = Harness::new();
        h.add(DataType::Apps);
        h.model(DataType::Apps).enable_manual_model_start();
        let manager = h.start();
        let types = set(&[DataType::Apps]);

        manager.configure(types, types, &ctx(SyncMode::Full));

        assert_eq!(h.state(DataType::Apps), State::ModelStarting);
        assert_eq!(h.take_ready(), 0);

        // The model error finishes the load, so the delegate is told.
        h.model(DataType::Apps).simulate_model_error();

        assert_eq!(h.state(DataType::Apps), State::Failed);
        assert_eq!(h.take_ready(), 1);
        assert_types(h.take_stopped(), &[DataType::Apps]);
    }

    #[test]
    fn on_all_data_types_ready_for_configure_type_failed_after_load_models() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        h.add(DataType::Apps);
        h.model(DataType::Bookmarks).enable_manual_model_start();
        h.model(DataType::Apps).enable_manual_model_start();
        let manager = h.start();
        let types = set(&[DataType::Bookmarks, DataType::Apps]);

        manager.configure(types, types, &ctx(SyncMode::Full));

        // Apps finishes loading, but Bookmarks does not.
        h.model(DataType::Apps).simulate_model_start_finished();
        assert_eq!(h.state(DataType::Bookmarks), State::ModelStarting);
        assert_eq!(h.state(DataType::Apps), State::ModelLoaded);
        assert_eq!(h.take_ready(), 0);

        // Apps reports a failure. Bookmarks still blocks the configuration.
        h.model(DataType::Apps).simulate_model_error();

        assert_types(h.take_stopped(), &[DataType::Apps]);
        assert_eq!(h.take_ready(), 0);

        // Finishing Bookmarks triggers OnAllDataTypesReadyForConfigure.
        h.model(DataType::Bookmarks).simulate_model_start_finished();
        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);
        assert_eq!(h.take_ready(), 1);
    }

    #[test]
    fn stop_clear_metadata() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        let manager = h.start();
        assert_eq!(h.state(DataType::Bookmarks), State::NotRunning);
        let types = set(&[DataType::Bookmarks]);

        manager.configure(types, types, &ctx(SyncMode::Full));
        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);

        manager.stop(SyncStopMetadataFate::ClearMetadata);

        assert_eq!(h.state(DataType::Bookmarks), State::NotRunning);
        assert_eq!(h.model(DataType::Bookmarks).clear_metadata_count(), 1);
    }

    #[test]
    fn stop_data_type() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        let manager = h.start();
        let types = set(&[DataType::Bookmarks]);
        assert_eq!(h.state(DataType::Bookmarks), State::NotRunning);

        manager.configure(types, types, &ctx(SyncMode::Full));
        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);

        manager.stop_datatype(
            DataType::Bookmarks,
            SyncStopMetadataFate::ClearMetadata,
            SyncError::create_from_error_type(
                from_here!(),
                ErrorType::PreconditionErrorWithKeepData,
                "Data type is unready.",
            ),
        );

        assert_eq!(h.state(DataType::Bookmarks), State::NotRunning);
        assert_eq!(h.model(DataType::Bookmarks).clear_metadata_count(), 1);
    }

    #[test]
    fn stop_data_type_not_running() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        let manager = h.start();
        assert_eq!(h.state(DataType::Bookmarks), State::NotRunning);

        manager.stop_datatype(
            DataType::Bookmarks,
            SyncStopMetadataFate::ClearMetadata,
            SyncError::create_from_error_type(
                from_here!(),
                ErrorType::PreconditionErrorWithKeepData,
                "Data type is unready.",
            ),
        );

        // The state is still not running.
        assert_eq!(h.state(DataType::Bookmarks), State::NotRunning);
    }

    #[test]
    fn keeps_metadata_for_preferred_data_type() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        h.add(DataType::Apps);
        let manager = h.start();
        let preferred_types = set(&[DataType::Bookmarks, DataType::Apps]);
        let mut desired_types = preferred_types;

        manager.configure(desired_types, preferred_types, &ctx(SyncMode::Full));

        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);
        assert_eq!(h.state(DataType::Apps), State::ModelLoaded);
        assert_eq!(h.take_ready(), 1);

        // Stop one data type without disabling sync.
        desired_types.remove(DataType::Apps);

        manager.configure(desired_types, preferred_types, &ctx(SyncMode::Full));

        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);
        assert_eq!(h.state(DataType::Apps), State::NotRunning);
        assert_types(h.take_stopped(), &[DataType::Apps]);
        assert_eq!(h.take_ready(), 1);
        assert_eq!(h.model(DataType::Apps).clear_metadata_count(), 0);
    }

    #[test]
    fn clears_metadata_for_not_preferred_data_type() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        h.add(DataType::Apps);
        let manager = h.start();
        let mut preferred_types = set(&[DataType::Bookmarks, DataType::Apps]);
        let mut desired_types = preferred_types;

        manager.configure(desired_types, preferred_types, &ctx(SyncMode::Full));

        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);
        assert_eq!(h.state(DataType::Apps), State::ModelLoaded);
        assert_eq!(h.take_ready(), 1);

        // Disable one data type.
        preferred_types.remove(DataType::Apps);
        desired_types.remove(DataType::Apps);

        manager.configure(desired_types, preferred_types, &ctx(SyncMode::Full));

        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);
        assert_eq!(h.state(DataType::Apps), State::NotRunning);
        assert_types(h.take_stopped(), &[DataType::Apps]);
        assert_eq!(h.take_ready(), 1);
        assert_eq!(h.model(DataType::Apps).clear_metadata_count(), 1);
    }

    #[test]
    fn switch_from_full_sync_to_transport_mode_restarts_types() {
        let mut h = Harness::new();
        h.add_with_transport(DataType::Bookmarks, true);
        h.add_with_transport(DataType::Apps, true);
        let manager = h.start();
        let mut preferred_types = set(&[DataType::Bookmarks, DataType::Apps]);

        manager.configure(preferred_types, preferred_types, &ctx(SyncMode::Full));

        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);
        assert_eq!(h.state(DataType::Apps), State::ModelLoaded);
        assert_eq!(h.take_ready(), 1);

        // Switch to transport mode. For this test, Apps is not supported in
        // transport mode, but Bookmarks is.
        preferred_types.remove(DataType::Apps);

        // Data types get restarted.
        manager.configure(
            preferred_types,
            preferred_types,
            &ctx(SyncMode::TransportOnly),
        );

        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);
        assert_eq!(h.state(DataType::Apps), State::NotRunning);
        assert_types(h.take_stopped(), &[DataType::Apps, DataType::Bookmarks]);
        assert_eq!(h.take_ready(), 1);

        // The full-sync metadata is cleared for all types. Bookmarks is cleared
        // twice: once by the manager, and again by the controller when it loads
        // its models.
        assert_eq!(h.model(DataType::Apps).clear_metadata_count(), 1);
        assert_eq!(h.model(DataType::Bookmarks).clear_metadata_count(), 2);
    }

    #[test]
    fn switch_from_transport_only_to_full_sync_restarts_types() {
        let mut h = Harness::new();
        h.add_with_transport(DataType::Bookmarks, true);
        h.add_with_transport(DataType::Apps, true);
        let manager = h.start();
        let preferred_types = set(&[DataType::Bookmarks, DataType::Apps]);
        let mut desired_types = preferred_types;

        manager.configure(
            desired_types,
            preferred_types,
            &ctx(SyncMode::TransportOnly),
        );

        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);
        assert_eq!(h.state(DataType::Apps), State::ModelLoaded);
        assert_eq!(h.take_ready(), 1);

        // Switch to full-sync mode.
        desired_types.remove(DataType::Apps);
        let preferred_types = desired_types;

        // Data types get restarted.
        manager.configure(desired_types, preferred_types, &ctx(SyncMode::Full));

        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);
        assert_eq!(h.state(DataType::Apps), State::NotRunning);
        assert_types(h.take_stopped(), &[DataType::Apps, DataType::Bookmarks]);
        assert_eq!(h.take_ready(), 1);

        // The transport-mode metadata is cleared for all types. Bookmarks is
        // cleared twice, as above.
        assert_eq!(h.transport_model(DataType::Apps).clear_metadata_count(), 1);
        assert_eq!(
            h.transport_model(DataType::Bookmarks)
                .clear_metadata_count(),
            2
        );
    }

    #[test]
    fn should_clear_metadata_after_stopped() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        let manager = h.start();
        let types = set(&[DataType::Bookmarks]);

        // Bring the type to a stopped state.
        manager.configure(types, types, &ctx(SyncMode::Full));
        manager.stop(SyncStopMetadataFate::KeepMetadata);
        assert_eq!(h.state(DataType::Bookmarks), State::NotRunning);
        assert_eq!(h.model(DataType::Bookmarks).clear_metadata_count(), 0);

        // Clearing metadata works even though the type is already stopped.
        manager.stop(SyncStopMetadataFate::ClearMetadata);
        assert_eq!(h.model(DataType::Bookmarks).clear_metadata_count(), 1);
    }

    #[test]
    fn should_clear_metadata_if_not_running() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        let manager = h.start();
        assert_eq!(h.state(DataType::Bookmarks), State::NotRunning);
        assert_eq!(h.model(DataType::Bookmarks).clear_metadata_count(), 0);

        manager.stop(SyncStopMetadataFate::ClearMetadata);

        // Clearing metadata works even though the type is not running.
        assert_eq!(h.model(DataType::Bookmarks).clear_metadata_count(), 1);
    }

    #[test]
    fn should_not_clear_metadata_if_failed() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        // The model fails, but the controller is not in the FAILED state yet.
        h.model(DataType::Bookmarks).simulate_model_error();
        let manager = h.start();
        let types = set(&[DataType::Bookmarks]);
        assert_eq!(h.model(DataType::Bookmarks).clear_metadata_count(), 0);

        // Configuring exposes the error to the controller, which calls back
        // into the manager.
        manager.configure(types, types, &ctx(SyncMode::Full));
        assert_eq!(h.state(DataType::Bookmarks), State::Failed);
        assert_types(h.take_stopped(), &[DataType::Bookmarks]);

        // A failure during the model load does not clear the metadata.
        assert_eq!(h.model(DataType::Bookmarks).clear_metadata_count(), 0);

        // Clearing the metadata has no effect, since the type is not stopped.
        manager.stop(SyncStopMetadataFate::ClearMetadata);
        assert_types(h.take_stopped(), &[DataType::Bookmarks]);
        assert_eq!(h.model(DataType::Bookmarks).clear_metadata_count(), 0);
    }

    #[test]
    fn should_wait_for_stopping_desired_types_before_loading() {
        let mut h = Harness::new();
        h.add(DataType::Apps);
        h.add(DataType::Bookmarks);
        h.model(DataType::Bookmarks).enable_manual_model_start();
        let manager = h.start();
        let preferred_types = set(&[DataType::Apps, DataType::Bookmarks]);

        manager.configure(preferred_types, preferred_types, &ctx(SyncMode::Full));

        // Bring Bookmarks to the STOPPING state.
        manager.stop(SyncStopMetadataFate::KeepMetadata);
        assert_eq!(h.state(DataType::Apps), State::NotRunning);
        assert_eq!(h.state(DataType::Bookmarks), State::Stopping);

        // It waits for Bookmarks to stop and reload before the delegate is told.
        h.take_ready();
        manager.configure(preferred_types, preferred_types, &ctx(SyncMode::Full));

        // Apps starts right away.
        assert_eq!(h.state(DataType::Apps), State::ModelLoaded);
        // Bookmarks has to finish stopping first.
        assert_eq!(h.state(DataType::Bookmarks), State::Stopping);
        assert_eq!(h.take_ready(), 0);

        // The first finish moves Bookmarks to NOT_RUNNING, and the load that
        // waited for it sets it to MODEL_STARTING.
        h.model(DataType::Bookmarks).simulate_model_start_finished();
        assert_eq!(h.state(DataType::Bookmarks), State::ModelStarting);
        assert_eq!(h.take_ready(), 0);

        // The second finish notifies the delegate that all types are ready.
        h.model(DataType::Bookmarks).simulate_model_start_finished();
        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);
        assert_eq!(h.take_ready(), 1);
    }

    #[test]
    fn should_not_wait_for_stopping_undesired_types_before_loading() {
        let mut h = Harness::new();
        h.add(DataType::Apps);
        h.add(DataType::Bookmarks);
        h.model(DataType::Bookmarks).enable_manual_model_start();
        let manager = h.start();
        let preferred_types = set(&[DataType::Apps, DataType::Bookmarks]);
        let mut preferred_types_without_errors = preferred_types;

        manager.configure(
            preferred_types_without_errors,
            preferred_types,
            &ctx(SyncMode::Full),
        );

        // Bring Bookmarks to the STOPPING state.
        manager.stop(SyncStopMetadataFate::KeepMetadata);
        assert_eq!(h.state(DataType::Apps), State::NotRunning);
        assert_eq!(h.state(DataType::Bookmarks), State::Stopping);

        // Bookmarks is removed from the types without errors, as happens on a
        // failure or a timeout.
        preferred_types_without_errors.remove(DataType::Bookmarks);

        h.take_ready();
        manager.configure(
            preferred_types_without_errors,
            preferred_types,
            &ctx(SyncMode::Full),
        );

        // Apps is started, and the delegate is informed.
        assert_eq!(h.state(DataType::Apps), State::ModelLoaded);
        assert_eq!(h.take_ready(), 1);
        // Bookmarks remains in the STOPPING state.
        assert_eq!(h.state(DataType::Bookmarks), State::Stopping);
    }

    #[test]
    fn should_timeout_if_not_all_types_loaded() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        h.add(DataType::Apps);
        h.model(DataType::Bookmarks).enable_manual_model_start();
        h.model(DataType::Apps).enable_manual_model_start();
        let manager = h.start();
        let types = set(&[DataType::Bookmarks, DataType::Apps]);

        // No call to the delegate yet.
        manager.configure(types, types, &ctx(SyncMode::Full));
        assert_eq!(h.take_ready(), 0);

        // Apps loads, but Bookmarks blocks the configuration.
        h.model(DataType::Apps).simulate_model_start_finished();
        assert_eq!(h.state(DataType::Apps), State::ModelLoaded);
        assert_eq!(h.state(DataType::Bookmarks), State::ModelStarting);
        assert_eq!(h.take_ready(), 0);

        // The types that have not loaded in time are skipped.
        h.task_queue
            .fast_forward_by(SYNC_LOAD_MODELS_TIMEOUT_DURATION);
        assert_eq!(h.take_ready(), 1);
    }

    #[test]
    fn should_not_timeout_after_stop() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        h.model(DataType::Bookmarks).enable_manual_model_start();
        let manager = h.start();
        let types = set(&[DataType::Bookmarks]);

        manager.configure(types, types, &ctx(SyncMode::Full));
        assert_eq!(h.state(DataType::Bookmarks), State::ModelStarting);
        assert_eq!(h.take_ready(), 0);

        // The manager is stopped before Bookmarks finishes loading.
        manager.stop(SyncStopMetadataFate::ClearMetadata);

        // The delegate is not told after the timeout period either.
        h.task_queue
            .fast_forward_by(SYNC_LOAD_MODELS_TIMEOUT_DURATION);
        assert_eq!(h.take_ready(), 0);
    }

    #[test]
    fn should_not_start_failed_types_upon_load_models() {
        let mut h = Harness::new();
        h.add(DataType::Apps);
        h.add(DataType::Bookmarks);
        h.model(DataType::Bookmarks).enable_manual_model_start();
        let manager = h.start();
        let preferred_types = set(&[DataType::Apps, DataType::Bookmarks]);

        manager.configure(preferred_types, preferred_types, &ctx(SyncMode::Full));

        // Bring Bookmarks to the STOPPING state.
        manager.stop(SyncStopMetadataFate::KeepMetadata);
        assert_eq!(h.state(DataType::Apps), State::NotRunning);
        assert_eq!(h.state(DataType::Bookmarks), State::Stopping);

        manager.configure(preferred_types, preferred_types, &ctx(SyncMode::Full));

        // Apps is started right away.
        assert_eq!(h.state(DataType::Apps), State::ModelLoaded);
        // Bookmarks has to finish stopping first.
        assert_eq!(h.state(DataType::Bookmarks), State::Stopping);
        assert_eq!(h.take_ready(), 0);

        // The model error is reported while the type is stopping. The manager
        // carries on and does not wait for the failed type.
        h.model(DataType::Bookmarks).simulate_model_error();
        assert_eq!(h.state(DataType::Bookmarks), State::Failed);
        assert_eq!(h.take_ready(), 1);
    }

    #[test]
    fn should_handle_multiple_stop_callbacks_for_stopping_type() {
        let mut h = Harness::new();
        h.add(DataType::Bookmarks);
        h.model(DataType::Bookmarks).enable_manual_model_start();
        let manager = h.start();
        let preferred_types = set(&[DataType::Bookmarks]);

        manager.configure(preferred_types, preferred_types, &ctx(SyncMode::Full));

        // Bring Bookmarks to the STOPPING state.
        manager.stop(SyncStopMetadataFate::KeepMetadata);
        assert_eq!(h.state(DataType::Bookmarks), State::Stopping);

        // Each configure while Bookmarks is stopping adds a load callback. Only
        // the latest one is still valid.
        h.take_ready();
        manager.configure(preferred_types, preferred_types, &ctx(SyncMode::Full));
        assert_eq!(h.state(DataType::Bookmarks), State::Stopping);
        manager.configure(preferred_types, preferred_types, &ctx(SyncMode::Full));
        assert_eq!(h.state(DataType::Bookmarks), State::Stopping);

        // The first finish moves Bookmarks to NOT_RUNNING, and only the latest
        // load callback starts it again.
        h.model(DataType::Bookmarks).simulate_model_start_finished();
        assert_eq!(h.state(DataType::Bookmarks), State::ModelStarting);
        assert_eq!(h.take_ready(), 0);

        // The second finish notifies the delegate.
        h.model(DataType::Bookmarks).simulate_model_start_finished();
        assert_eq!(h.state(DataType::Bookmarks), State::ModelLoaded);
        assert_eq!(h.take_ready(), 1);
    }
}
