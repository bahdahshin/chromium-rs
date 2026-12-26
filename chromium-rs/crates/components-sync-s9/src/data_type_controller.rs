// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/data_type_controller.h` and `.cc`.
//!
//! The controller is shared through an `Rc<RefCell<..>>`, because the callbacks
//! that the delegates and the error handler get hold a `Weak` to it, as the C++
//! callbacks hold a `WeakPtr`. No borrow of the state is held while a delegate
//! or a callback runs, so a callback can call back into the controller.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::value::List;
use components_signin_s1::account_managed_status_finder_outcome::AccountManagedStatusFinderOutcome;
use components_sync_base_2::data_type::{
    data_type_histogram_value, data_type_to_debug_string, data_type_to_histogram_suffix, DataType,
    DataTypeSet,
};
use components_sync_s1::base::sync_mode::SyncMode;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
use components_sync_s2::model::model_error::{ModelError, ModelErrorHandler};
use components_sync_s2::service::configure_context::ConfigureContext;
use components_sync_s7::engine::data_type_activation_response::DataTypeActivationResponse;

/// `DataTypeLocalDataBatchUploader`. Its header is in no crate. The controller
/// only keeps the uploader and returns it, so the type is a marker trait here,
/// and the caller provides the implementation.
pub trait DataTypeLocalDataBatchUploader {}

/// The delegate of a controller: the trait of `DataTypeControllerDelegate`,
/// with the activation response of this crate.
pub type Delegate<P> =
    dyn DataTypeControllerDelegate<ActivationResponse = DataTypeActivationResponse<P>>;

/// A delegate that the controller holds. The C++ `raw_ptr` to a delegate in
/// `delegate_map_` is an `Rc` to the same delegate here.
pub type DelegateRef<P> = Rc<RefCell<Delegate<P>>>;

/// `DataTypeController::ModelLoadCallback`.
pub type ModelLoadCallback = Rc<dyn Fn(&Option<ModelError>)>;

/// `DataTypeController::StopCallback`.
pub type StopCallback = Box<dyn FnOnce()>;

/// `DataTypeController::AllNodesCallback`.
pub type AllNodesCallback = Box<dyn FnOnce(List)>;

/// `DataTypeController::TypeMap`.
pub type TypeMap<P> = BTreeMap<DataType, Box<DataTypeController<P>>>;

/// `DataTypeController::TypeVector`.
pub type TypeVector<P> = Vec<Box<DataTypeController<P>>>;

thread_local! {
    /// The histograms that the controllers of this thread record. The C++
    /// `UMA_HISTOGRAM_*` macros write to the process-wide histograms; here each
    /// thread has its own, as the tests need.
    static HISTOGRAMS: Histograms = Histograms::default();
}

/// The histograms that the controllers of this thread record into. Clones share
/// the same samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(Histograms::clone)
}

/// `DataTypeController::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The controller has never been started or has previously been stopped.
    NotRunning,
    /// The model is loading.
    ModelStarting,
    /// The model has finished loading and is ready to connect.
    ModelLoaded,
    /// The controller is running and the data type is active.
    Running,
    /// The controller is in the process of stopping.
    Stopping,
    /// The controller was started but encountered an error.
    Failed,
}

/// `DataTypeController::PreconditionContext`.
#[derive(Clone, Debug)]
pub struct PreconditionContext {
    pub account_managed_status: AccountManagedStatusFinderOutcome,
}

/// `DataTypeController::PreconditionState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreconditionState {
    PreconditionsMet,
    MustStopAndClearData,
    MustStopAndKeepData,
}

/// The state that the controller and its callbacks share.
struct Inner<P: ?Sized> {
    data_type: DataType,
    state: State,
    /// `delegate_map_`: one delegate for each sync mode.
    delegate_map: BTreeMap<SyncMode, DelegateRef<P>>,
    /// `delegate_`: the delegate of the current start, which is not owned.
    delegate: Option<DelegateRef<P>>,
    /// `model_load_callback_`.
    model_load_callback: Option<ModelLoadCallback>,
    /// `model_stop_callbacks_`.
    model_stop_callbacks: Vec<StopCallback>,
    /// `model_stop_metadata_fate_`.
    model_stop_metadata_fate: SyncStopMetadataFate,
    /// `activation_response_`, which is kept until `Connect()`.
    activation_response: Option<Box<DataTypeActivationResponse<P>>>,
    /// True while the delegate runs its `OnSyncStarting()`. The delegate is
    /// borrowed then, so the events of the start that it reports during the call
    /// are kept in `deferred_events`, and run when the call returns.
    delegate_busy: bool,
    /// The start events that arrived while `delegate_busy`, in order.
    deferred_events: Vec<DeferredEvent<P>>,
}

/// An event of the start of a data type, which the delegate reports while it is
/// still in its `OnSyncStarting()` call.
enum DeferredEvent<P: ?Sized> {
    /// The start completed with `activation_response`.
    Started(Box<DataTypeActivationResponse<P>>),
    /// The error handler was called.
    Error(ModelError),
}

type Shared<P> = Rc<RefCell<Inner<P>>>;

/// `base::SequenceChecker`, with the thread as the sequence. The first call
/// binds the checker to the thread that makes it, and later calls must come
/// from that thread. The controller holds `Rc`s, so it never changes thread.
#[derive(Default)]
struct SequenceChecker {
    bound: Cell<Option<std::thread::ThreadId>>,
}

impl SequenceChecker {
    /// `CalledOnValidSequence`.
    fn called_on_valid_sequence(&self) -> bool {
        let current = std::thread::current().id();
        match self.bound.get() {
            None => {
                self.bound.set(Some(current));
                true
            }
            Some(bound) => bound == current,
        }
    }
}

/// `DataTypeController`: the state machine that starts, stops and reports the
/// errors of one data type. The C++ subclasses are not in Rust; their overrides
/// are not part of this port, and the base class behaviour is the default.
pub struct DataTypeController<P: ?Sized> {
    /// `type_`.
    data_type: DataType,
    /// `batch_uploader_`.
    batch_uploader: Option<Box<dyn DataTypeLocalDataBatchUploader>>,
    /// `sequence_checker_`.
    sequence_checker: SequenceChecker,
    shared: Shared<P>,
}

/// `TakeStrictestMetadataFate`.
fn take_strictest_metadata_fate(
    fate1: SyncStopMetadataFate,
    fate2: SyncStopMetadataFate,
) -> SyncStopMetadataFate {
    match fate1 {
        SyncStopMetadataFate::ClearMetadata => SyncStopMetadataFate::ClearMetadata,
        SyncStopMetadataFate::KeepMetadata => fate2,
    }
}

/// The data types that may run without a transport-only delegate. The C++ list
/// has the ChromeOS types too, which are left out on Linux.
fn legacy_types() -> DataTypeSet {
    DataTypeSet::from_types(&[
        DataType::Apps,
        DataType::AppSettings,
        DataType::Autofill,
        DataType::AutofillProfile,
        DataType::AutofillWalletMetadata,
        DataType::Bookmarks,
        DataType::Dictionary,
        DataType::History,
        DataType::HistoryDeleteDirectives,
        DataType::Nigori,
        DataType::Passwords,
        DataType::Preferences,
        DataType::PriorityPreferences,
        DataType::ReadingList,
        DataType::SearchEngines,
        DataType::Sessions,
        DataType::Themes,
        DataType::UserEvents,
    ])
}

/// `ClearMetadataIfStopped` of the controller, on shared state.
fn clear_metadata_if_stopped<P: ?Sized>(shared: &Shared<P>) {
    let delegates: Vec<DelegateRef<P>> = shared.borrow().delegate_map.values().cloned().collect();
    for delegate in delegates {
        delegate.borrow_mut().clear_metadata_if_stopped();
    }
}

/// `TriggerCompletionCallbacks`.
fn trigger_completion_callbacks<P: ?Sized>(shared: &Shared<P>, error: Option<ModelError>) {
    let load_callback = shared.borrow().model_load_callback.clone();
    if let Some(load_callback) = load_callback {
        {
            let inner = shared.borrow();
            debug_assert!(inner.model_stop_callbacks.is_empty());
            assert!(inner.state == State::ModelLoaded || inner.state == State::Failed);
        }
        load_callback(&error);
        return;
    }
    let callbacks = {
        let mut inner = shared.borrow_mut();
        if inner.model_stop_callbacks.is_empty() {
            return;
        }
        assert!(inner.state == State::NotRunning || inner.state == State::Failed);
        std::mem::take(&mut inner.model_stop_callbacks)
    };
    for callback in callbacks {
        callback();
    }
}

/// `LogModelErrorToHistogram`.
fn log_model_error_to_histogram(data_type: DataType, model_error: &ModelError) {
    let value = model_error.type_() as i64;
    let histograms = histograms();
    // Logs the specific error type for all sync data types.
    histograms.record("Sync.ModelError", value);
    // Logs the specific error type for the current sync data type.
    histograms.record(
        &format!(
            "Sync.ModelError.{}",
            data_type_to_histogram_suffix(data_type)
        ),
        value,
    );
}

/// `ReportModelError`, on shared state. During the delegate's start call the
/// error is deferred, see [`run_deferred_events`].
fn report_model_error<P: ?Sized>(shared: &Shared<P>, error: &ModelError) {
    {
        let mut inner = shared.borrow_mut();
        if inner.delegate_busy {
            inner
                .deferred_events
                .push(DeferredEvent::Error(error.clone()));
            return;
        }
    }
    let data_type = shared.borrow().data_type;
    log_model_error_to_histogram(data_type, error);
    let state = shared.borrow().state;
    match state {
        // Before the state becomes RUNNING, an error is a start failure. This is
        // somewhat arbitrary. STOPPING is treated the same way, as stopping was
        // requested while starting the data type.
        State::ModelLoaded | State::Stopping | State::ModelStarting => {
            histograms().record(
                "Sync.DataTypeStartFailures2",
                data_type_histogram_value(data_type) as i64,
            );
        }
        State::Running => {
            histograms().record(
                "Sync.DataTypeRunFailures2",
                data_type_histogram_value(data_type) as i64,
            );
        }
        State::NotRunning => {
            // The error can arrive after the data type was stopped. This is
            // allowed, so there are no constraints on when the handler is used.
            shared.borrow_mut().state = State::Failed;
            return;
        }
        State::Failed => return,
    }
    shared.borrow_mut().state = State::Failed;
    trigger_completion_callbacks(shared, Some(error.clone()));
}

/// The part of `OnDelegateStarted` that stops the delegate of a start that
/// ended after a failure or a stop request.
fn stop_delegate_after_failure<P: ?Sized>(shared: &Shared<P>) {
    let (delegate, fate) = {
        let mut inner = shared.borrow_mut();
        (inner.delegate.take(), inner.model_stop_metadata_fate)
    };
    if let Some(delegate) = delegate {
        delegate.borrow_mut().on_sync_stopping(fate);
    }
}

/// `OnDelegateStarted`, on shared state.
fn on_delegate_started<P: ?Sized>(
    shared: &Shared<P>,
    activation_response: Box<DataTypeActivationResponse<P>>,
) {
    let state = shared.borrow().state;
    match state {
        State::Stopping => {
            {
                let mut inner = shared.borrow_mut();
                debug_assert!(!inner.model_stop_callbacks.is_empty());
                debug_assert!(inner.model_load_callback.is_none());
                inner.state = State::NotRunning;
            }
            stop_delegate_after_failure(shared);
        }
        State::Failed => {
            // Successful sync start completion received late, after an error.
            stop_delegate_after_failure(shared);
        }
        State::ModelStarting => {
            let mut inner = shared.borrow_mut();
            debug_assert!(inner.model_stop_callbacks.is_empty());
            // Hold on to the activation context until Connect is called.
            inner.activation_response = Some(activation_response);
            inner.state = State::ModelLoaded;
        }
        State::ModelLoaded | State::Running | State::NotRunning => {
            panic!("OnDelegateStarted in state {state:?}");
        }
    }
    trigger_completion_callbacks(shared, None);
}

/// Ends the delegate's start call, and runs the events that it reported during
/// the call, in order. A callback of these events can call back into the
/// controller, for example to stop it, which needs the delegate that is free
/// only now. The C++ runs the events inside the call, which is the same order
/// as far as the controller is concerned.
fn run_deferred_events<P: ?Sized>(shared: &Shared<P>) {
    shared.borrow_mut().delegate_busy = false;
    loop {
        let event = {
            let mut inner = shared.borrow_mut();
            if inner.deferred_events.is_empty() {
                break;
            }
            inner.deferred_events.remove(0)
        };
        match event {
            DeferredEvent::Started(activation_response) => {
                on_delegate_started(shared, activation_response);
            }
            DeferredEvent::Error(error) => report_model_error(shared, &error),
        }
    }
}

impl<P: ?Sized + 'static> DataTypeController<P> {
    /// `DataTypeController::DataTypeController` with the delegates of both
    /// sync modes.
    ///
    /// # Panics
    ///
    /// Panics if there is no transport-only delegate and the type is not a
    /// legacy type that may run without one.
    pub fn new(
        data_type: DataType,
        delegate_for_full_sync_mode: DelegateRef<P>,
        delegate_for_transport_mode: Option<DelegateRef<P>>,
        batch_uploader: Option<Box<dyn DataTypeLocalDataBatchUploader>>,
    ) -> Self {
        let controller = Self::new_without_delegates(data_type, batch_uploader);
        controller
            .init_data_type_controller(delegate_for_full_sync_mode, delegate_for_transport_mode);
        controller
    }

    /// `DataTypeController::DataTypeController` without delegates. A subclass
    /// gives them with [`Self::init_data_type_controller`].
    pub fn new_without_delegates(
        data_type: DataType,
        batch_uploader: Option<Box<dyn DataTypeLocalDataBatchUploader>>,
    ) -> Self {
        Self {
            data_type,
            batch_uploader,
            sequence_checker: SequenceChecker::default(),
            shared: Rc::new(RefCell::new(Inner {
                data_type,
                state: State::NotRunning,
                delegate_map: BTreeMap::new(),
                delegate: None,
                model_load_callback: None,
                model_stop_callbacks: Vec::new(),
                model_stop_metadata_fate: SyncStopMetadataFate::KeepMetadata,
                activation_response: None,
                delegate_busy: false,
                deferred_events: Vec::new(),
            })),
        }
    }

    /// `InitDataTypeController`.
    ///
    /// # Panics
    ///
    /// Panics if there is no transport-only delegate and the type is not a
    /// legacy type that may run without one.
    pub fn init_data_type_controller(
        &self,
        delegate_for_full_sync_mode: DelegateRef<P>,
        delegate_for_transport_mode: Option<DelegateRef<P>>,
    ) {
        let mut inner = self.shared.borrow_mut();
        debug_assert!(inner.delegate_map.is_empty());
        inner
            .delegate_map
            .insert(SyncMode::Full, delegate_for_full_sync_mode);
        if let Some(delegate) = delegate_for_transport_mode {
            inner.delegate_map.insert(SyncMode::TransportOnly, delegate);
        } else {
            // New sync data types must support kTransportOnly mode. Only some
            // legacy types may still run without it.
            assert!(
                legacy_types().has(self.data_type),
                "{} must support running in transport mode!",
                data_type_to_debug_string(self.data_type)
            );
        }
    }

    /// `type()`.
    pub fn data_type(&self) -> DataType {
        self.data_type
    }

    /// `CalledOnValidSequence`. The C++ `DCHECK`s of the public methods are
    /// debug assertions that use this.
    pub fn called_on_valid_sequence(&self) -> bool {
        self.sequence_checker.called_on_valid_sequence()
    }

    /// `name()`.
    pub fn name(&self) -> &'static str {
        data_type_to_debug_string(self.data_type)
    }

    /// `ShouldRunInTransportOnlyMode`. True when a transport-only delegate
    /// exists.
    pub fn should_run_in_transport_only_mode(&self) -> bool {
        self.shared
            .borrow()
            .delegate_map
            .contains_key(&SyncMode::TransportOnly)
    }

    /// `LoadModels`.
    ///
    /// # Panics
    ///
    /// Panics if the controller is not `NotRunning`, or if it has no delegate
    /// for the sync mode of `configure_context`.
    pub fn load_models(
        &self,
        configure_context: &ConfigureContext,
        model_load_callback: ModelLoadCallback,
    ) {
        debug_assert!(self.called_on_valid_sequence());
        let delegate = {
            let mut inner = self.shared.borrow_mut();
            assert_eq!(inner.state, State::NotRunning);
            let Some(delegate) = inner
                .delegate_map
                .get(&configure_context.sync_mode)
                .cloned()
            else {
                panic!(
                    "no delegate for {}",
                    data_type_to_debug_string(self.data_type)
                );
            };
            inner.delegate = Some(delegate.clone());
            inner.state = State::ModelStarting;
            inner.model_load_callback = Some(model_load_callback);
            delegate
        };

        let weak_for_errors: Weak<RefCell<Inner<P>>> = Rc::downgrade(&self.shared);
        let error_handler: ModelErrorHandler = Some(Rc::new(move |error: &ModelError| {
            if let Some(shared) = weak_for_errors.upgrade() {
                report_model_error(&shared, error);
            }
        }));
        let request = DataTypeActivationRequest {
            error_handler,
            authenticated_gaia_id: configure_context.authenticated_gaia_id.clone(),
            cache_guid: configure_context.cache_guid.clone(),
            sync_mode: configure_context.sync_mode,
            configuration_start_time: configure_context.configuration_start_time,
            attachment_uploader: None,
        };
        // Note that the authenticated account ID may be empty for local sync.
        debug_assert!(!request.cache_guid.is_empty());

        let weak_for_start: Weak<RefCell<Inner<P>>> = Rc::downgrade(&self.shared);
        self.shared.borrow_mut().delegate_busy = true;
        // Asks the delegate to start the data type. The delegate may call the
        // callback before it returns, so the events of the start are deferred
        // while the delegate is borrowed.
        delegate.borrow_mut().on_sync_starting(
            &request,
            Box::new(move |activation_response| {
                let Some(shared) = weak_for_start.upgrade() else {
                    return;
                };
                if shared.borrow().delegate_busy {
                    shared
                        .borrow_mut()
                        .deferred_events
                        .push(DeferredEvent::Started(activation_response));
                } else {
                    on_delegate_started(&shared, activation_response);
                }
            }),
        );
        run_deferred_events(&self.shared);

        // Clears the metadata of any other delegate. For the delegate that was
        // just started this does nothing.
        clear_metadata_if_stopped(&self.shared);
    }

    /// `Connect`. Returns the activation response that the start produced.
    ///
    /// # Panics
    ///
    /// Panics if the controller is not `ModelLoaded`.
    pub fn connect(&self) -> Option<Box<DataTypeActivationResponse<P>>> {
        debug_assert!(self.called_on_valid_sequence());
        let mut inner = self.shared.borrow_mut();
        debug_assert!(inner.activation_response.is_some());
        assert_eq!(inner.state, State::ModelLoaded);
        inner.state = State::Running;
        inner.activation_response.take()
    }

    /// `Stop`. Calls `callback` when the stop is complete, which can be after
    /// the start that is in progress has finished.
    ///
    /// # Panics
    ///
    /// Panics if the controller is stopping without a delegate, as in C++.
    pub fn stop(&self, fate: SyncStopMetadataFate, callback: StopCallback) {
        debug_assert!(self.called_on_valid_sequence());
        let state = self.shared.borrow().state;
        assert!(
            self.shared.borrow().delegate.is_some()
                || state == State::NotRunning
                || state == State::Failed
        );
        match state {
            State::NotRunning | State::Failed => {
                // Clears the metadata if needed.
                if fate == SyncStopMetadataFate::ClearMetadata {
                    clear_metadata_if_stopped(&self.shared);
                }
                // Nothing to stop.
                callback();
            }
            State::Stopping => {
                let mut inner = self.shared.borrow_mut();
                debug_assert!(!inner.model_stop_callbacks.is_empty());
                inner.model_stop_metadata_fate =
                    take_strictest_metadata_fate(inner.model_stop_metadata_fate, fate);
                // Stopping was requested while starting the data type. The
                // metadata is cleared in on_delegate_started.
                inner.model_stop_callbacks.push(callback);
            }
            State::ModelStarting => {
                let mut inner = self.shared.borrow_mut();
                debug_assert!(inner.model_load_callback.is_some());
                debug_assert!(inner.model_stop_callbacks.is_empty());
                // The actual stop runs when the start has finished.
                inner.model_load_callback = None;
                inner.model_stop_metadata_fate = fate;
                inner.model_stop_callbacks.push(callback);
                inner.state = State::Stopping;
            }
            State::ModelLoaded | State::Running => {
                let delegate = {
                    let mut inner = self.shared.borrow_mut();
                    inner.model_load_callback = None;
                    inner.state = State::NotRunning;
                    inner.delegate.take()
                };
                if let Some(delegate) = delegate {
                    delegate.borrow_mut().on_sync_stopping(fate);
                }
                callback();
            }
        }
    }

    /// `state()`.
    pub fn state(&self) -> State {
        self.shared.borrow().state
    }

    /// `StateToString`.
    pub fn state_to_string(state: State) -> &'static str {
        match state {
            State::NotRunning => "Not Running",
            State::ModelStarting => "Model Starting",
            State::ModelLoaded => "Model Loaded",
            State::Running => "Running",
            State::Stopping => "Stopping",
            State::Failed => "Failed",
        }
    }

    /// `GetPreconditionState`. The base class has no preconditions.
    pub fn get_precondition_state(&self, _context: &PreconditionContext) -> PreconditionState {
        PreconditionState::PreconditionsMet
    }

    /// `GetUnsyncedDataCount`. Only the transport-only delegate counts.
    pub fn get_unsynced_data_count(&self, callback: Box<dyn FnOnce(usize)>) {
        let transport_delegate = self
            .shared
            .borrow()
            .delegate_map
            .get(&SyncMode::TransportOnly)
            .cloned();
        let Some(delegate) = transport_delegate else {
            callback(0);
            return;
        };
        // This should only be called for transport-only mode.
        assert!(match &self.shared.borrow().delegate {
            None => true,
            Some(current) => Rc::ptr_eq(current, &delegate),
        });
        delegate.borrow_mut().get_unsynced_data_count(callback);
    }

    /// `GetAllNodesForDebugging`.
    pub fn get_all_nodes_for_debugging(&self, callback: AllNodesCallback) {
        let (state, delegate) = {
            let inner = self.shared.borrow();
            (inner.state, inner.delegate.clone())
        };
        // Precautionary safeguard.
        if state != State::Running {
            callback(List::new());
            return;
        }
        let Some(delegate) = delegate else {
            panic!("no delegate for a running data type");
        };
        delegate.borrow_mut().get_all_nodes_for_debugging(callback);
    }

    /// `GetTypeEntitiesCount`.
    pub fn get_type_entities_count(&self, callback: Box<dyn FnOnce(&TypeEntitiesCount)>) {
        let delegate = self.shared.borrow().delegate.clone();
        match delegate {
            Some(delegate) => delegate
                .borrow()
                .get_type_entities_count_for_debugging(callback),
            None => callback(&TypeEntitiesCount::new(self.data_type)),
        }
    }

    /// `RecordMemoryUsageAndCountsHistograms`.
    pub fn record_memory_usage_and_counts_histograms(&self) {
        let delegate = self.shared.borrow().delegate.clone();
        if let Some(delegate) = delegate {
            delegate
                .borrow_mut()
                .record_memory_usage_and_counts_histograms();
        }
    }

    /// `GetLocalDataBatchUploader`.
    pub fn get_local_data_batch_uploader(&self) -> Option<&dyn DataTypeLocalDataBatchUploader> {
        self.batch_uploader.as_deref()
    }

    /// `ReportBridgeErrorForTest`.
    ///
    /// # Panics
    ///
    /// Panics if there is no current delegate, as the tests must have started
    /// the data type.
    pub fn report_bridge_error_for_test(&self) {
        let delegate = self.shared.borrow().delegate.clone();
        let Some(delegate) = delegate else {
            panic!("ReportBridgeErrorForTest needs a delegate");
        };
        delegate.borrow_mut().report_bridge_error_for_test();
    }

    /// `GetDelegateForTesting`.
    pub fn get_delegate_for_testing(&self, sync_mode: SyncMode) -> Option<DelegateRef<P>> {
        self.shared.borrow().delegate_map.get(&sync_mode).cloned()
    }

    /// `ReportModelError`. This is also what the error handler of the
    /// activation request calls.
    pub fn report_model_error(&self, error: &ModelError) {
        debug_assert!(self.called_on_valid_sequence());
        report_model_error(&self.shared, error);
    }

    /// `ClearDelegateMap`.
    pub fn clear_delegate_map(&self) {
        let mut inner = self.shared.borrow_mut();
        inner.delegate = None;
        inner.delegate_map.clear();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::metrics::Histograms;
    use chromium_base::value::List;
    use chromium_proto::components::sync::protocol::data_type_state::DataTypeState_InitialSyncState;
    use components_sync_base_2::data_type::{data_type_histogram_value, DataType};
    use components_sync_s1::base::deletion_origin::Location;
    use components_sync_s1::base::sync_mode::SyncMode;
    use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
    use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
    use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
    use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
    use components_sync_s2::model::model_error::{ModelError, ModelErrorType};
    use components_sync_s2::service::configure_context::ConfigureContext;
    use components_sync_s4::model::forwarding_data_type_controller_delegate::ForwardingDataTypeControllerDelegate;
    use components_sync_s7::engine::data_type_activation_response::DataTypeActivationResponse;
    use google_apis_gaia_s1::gaia_id::GaiaId;

    use super::{DataTypeController, DelegateRef, ModelLoadCallback, State};

    /// The processor of the activation responses of the tests.
    type Response = DataTypeActivationResponse<()>;

    /// A start that the fake delegate got: the request and the callback.
    type StartCall = (DataTypeActivationRequest, Box<dyn FnOnce(Box<Response>)>);

    const TEST_DATA_TYPE: DataType = DataType::Autofill;
    const CACHE_GUID: &str = "SomeCacheGuid";
    const START_FAILURES: &str = "Sync.DataTypeStartFailures2";
    const RUN_FAILURES: &str = "Sync.DataTypeRunFailures2";

    /// The calls that the fake delegate received.
    #[derive(Default)]
    struct Recorded {
        /// The requests and the callbacks of `OnSyncStarting`.
        starts: Vec<StartCall>,
        /// The fates of `OnSyncStopping`.
        stops: Vec<SyncStopMetadataFate>,
        clear_metadata: usize,
        record_memory: usize,
        bridge_errors: usize,
    }

    /// The fake delegate. It records the calls, and the callbacks it gets, so
    /// that the tests complete the starts by hand, as the C++ mocks did.
    struct FakeDelegate {
        recorded: Rc<RefCell<Recorded>>,
        /// Completes each start before `on_sync_starting` returns.
        synchronous: bool,
    }

    impl DataTypeControllerDelegate for FakeDelegate {
        type ActivationResponse = Response;

        fn on_sync_starting(
            &mut self,
            request: &DataTypeActivationRequest,
            callback: Box<dyn FnOnce(Box<Response>)>,
        ) {
            if self.synchronous {
                callback(Box::<Response>::default());
                return;
            }
            self.recorded
                .borrow_mut()
                .starts
                .push((request.clone(), callback));
        }

        fn on_sync_stopping(&mut self, metadata_fate: SyncStopMetadataFate) {
            self.recorded.borrow_mut().stops.push(metadata_fate);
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
            callback(&TypeEntitiesCount::new(TEST_DATA_TYPE));
        }

        fn record_memory_usage_and_counts_histograms(&mut self) {
            self.recorded.borrow_mut().record_memory += 1;
        }

        fn clear_metadata_if_stopped(&mut self) {
            self.recorded.borrow_mut().clear_metadata += 1;
        }

        fn report_bridge_error_for_test(&mut self) {
            self.recorded.borrow_mut().bridge_errors += 1;
        }
    }

    /// A fake delegate, and the delegate that the controller holds: a
    /// forwarding delegate to it, as in the C++ fixture.
    struct Fixture {
        _fake: Rc<RefCell<FakeDelegate>>,
        recorded: Rc<RefCell<Recorded>>,
        controller: DataTypeController<()>,
    }

    fn new_fake(recorded: &Rc<RefCell<Recorded>>) -> Rc<RefCell<FakeDelegate>> {
        Rc::new(RefCell::new(FakeDelegate {
            recorded: recorded.clone(),
            synchronous: false,
        }))
    }

    fn forwarding(fake: &Rc<RefCell<FakeDelegate>>) -> DelegateRef<()> {
        Rc::new(RefCell::new(ForwardingDataTypeControllerDelegate::new(
            Some(Rc::downgrade(fake)),
        )))
    }

    fn make_configure_context() -> ConfigureContext {
        ConfigureContext {
            authenticated_gaia_id: GaiaId::new("SomeGaiaId".to_owned()),
            cache_guid: CACHE_GUID.to_owned(),
            ..ConfigureContext::default()
        }
    }

    /// `base::MockCallback<ModelLoadCallback>`: records the errors it gets.
    fn load_callback() -> (ModelLoadCallback, Rc<RefCell<Vec<Option<ModelError>>>>) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let calls_for_callback = calls.clone();
        let callback: ModelLoadCallback = Rc::new(move |error: &Option<ModelError>| {
            calls_for_callback.borrow_mut().push(error.clone());
        });
        (callback, calls)
    }

    /// `base::MockCallback<base::OnceClosure>`: counts the runs.
    fn stop_callback() -> (Box<dyn FnOnce()>, Rc<Cell<usize>>) {
        let runs = Rc::new(Cell::new(0));
        let runs_for_callback = runs.clone();
        (
            Box::new(move || runs_for_callback.set(runs_for_callback.get() + 1)),
            runs,
        )
    }

    fn generic_error() -> ModelError {
        ModelError::new(
            Location {
                file_name: file!(),
                line_number: line!() as i32,
            },
            ModelErrorType::GenericTestError,
        )
    }

    fn histogram_count(name: &str, data_type: DataType) -> usize {
        histograms().count(name, data_type_histogram_value(data_type) as i64)
    }

    fn histograms() -> Histograms {
        super::histograms()
    }

    impl Fixture {
        fn new() -> Self {
            let recorded = Rc::new(RefCell::new(Recorded::default()));
            let fake = new_fake(&recorded);
            let controller = DataTypeController::new(TEST_DATA_TYPE, forwarding(&fake), None, None);
            Self {
                _fake: fake,
                recorded,
                controller,
            }
        }

        /// Starts the data type, and completes the start with `initial_sync_done`.
        /// Returns false if the start did not reach the delegate.
        fn load_models(&self, initial_sync_done: bool) -> bool {
            let (callback, calls) = load_callback();
            self.controller
                .load_models(&make_configure_context(), callback);
            let Some((_, start_callback)) = self.recorded.borrow_mut().starts.pop() else {
                return false;
            };
            let mut response = Box::<Response>::default();
            response.data_type_state.initial_sync_state = Some(if initial_sync_done {
                DataTypeState_InitialSyncState::INITIAL_SYNC_DONE
            } else {
                DataTypeState_InitialSyncState::default()
            });
            response.type_processor = Some(Box::new(()));
            start_callback(response);
            assert_eq!(calls.borrow().len(), 1);
            true
        }

        /// Takes the request and the start callback of the pending start.
        fn take_start(&self) -> StartCall {
            let Some(start) = self.recorded.borrow_mut().starts.pop() else {
                panic!("no start was requested");
            };
            start
        }
    }

    fn response_with_processor() -> Box<Response> {
        Box::new(Response {
            type_processor: Some(Box::new(())),
            ..Response::default()
        })
    }

    #[test]
    fn initial_state() {
        let fixture = Fixture::new();
        assert_eq!(TEST_DATA_TYPE, fixture.controller.data_type());
        assert_eq!(State::NotRunning, fixture.controller.state());
    }

    #[test]
    fn load_models_on_backend_thread() {
        let fixture = Fixture::new();
        let (callback, calls) = load_callback();
        fixture
            .controller
            .load_models(&make_configure_context(), callback);
        assert_eq!(State::ModelStarting, fixture.controller.state());
        let (_, start_callback) = fixture.take_start();
        // Mimics the completion of OnSyncStarting().
        start_callback(Box::<Response>::default());
        assert_eq!(vec![None], *calls.borrow());
        assert_eq!(State::ModelLoaded, fixture.controller.state());
    }

    #[test]
    fn connect() {
        let fixture = Fixture::new();
        let before = histogram_count(START_FAILURES, TEST_DATA_TYPE);
        assert!(fixture.load_models(false));
        assert_eq!(State::ModelLoaded, fixture.controller.state());
        let response = fixture.controller.connect();
        assert_eq!(State::Running, fixture.controller.state());
        let Some(response) = response else {
            panic!("no activation response");
        };
        assert!(response.type_processor.is_some());
        assert_eq!(
            response.data_type_state.initial_sync_state,
            Some(DataTypeState_InitialSyncState::default())
        );
        assert_eq!(histogram_count(START_FAILURES, TEST_DATA_TYPE), before);
    }

    #[test]
    fn connect_with_initial_sync_done() {
        let fixture = Fixture::new();
        assert!(fixture.load_models(true));
        assert_eq!(State::ModelLoaded, fixture.controller.state());
        let Some(response) = fixture.controller.connect() else {
            panic!("no activation response");
        };
        assert_eq!(State::Running, fixture.controller.state());
        assert!(response.type_processor.is_some());
        assert_eq!(
            response.data_type_state.initial_sync_state,
            Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE)
        );
    }

    #[test]
    fn connect_with_error() {
        let fixture = Fixture::new();
        let (callback, calls) = load_callback();
        fixture
            .controller
            .load_models(&make_configure_context(), callback);
        assert_eq!(State::ModelStarting, fixture.controller.state());
        let (request, _start_callback) = fixture.take_start();
        let Some(error_handler) = request.error_handler.clone() else {
            panic!("no error handler");
        };
        let before_start = histogram_count(START_FAILURES, TEST_DATA_TYPE);
        let before_run = histogram_count(RUN_FAILURES, TEST_DATA_TYPE);
        // Mimics the completion of OnSyncStarting(), with an error.
        error_handler(&generic_error());
        assert!(fixture.recorded.borrow().stops.is_empty());
        assert_eq!(1, calls.borrow().iter().filter(|e| e.is_some()).count());
        assert_eq!(State::Failed, fixture.controller.state());
        assert_eq!(
            histogram_count(START_FAILURES, TEST_DATA_TYPE),
            before_start + 1
        );
        assert_eq!(histogram_count(RUN_FAILURES, TEST_DATA_TYPE), before_run);
    }

    #[test]
    fn stop() {
        let fixture = Fixture::new();
        assert!(fixture.load_models(false));
        assert!(fixture.controller.connect().is_some());
        assert_eq!(State::Running, fixture.controller.state());
        let (callback, runs) = stop_callback();
        fixture
            .controller
            .stop(SyncStopMetadataFate::KeepMetadata, callback);
        assert_eq!(1, runs.get());
        assert_eq!(State::NotRunning, fixture.controller.state());
    }

    #[test]
    fn stop_when_datatype_enabled() {
        let fixture = Fixture::new();
        assert!(fixture.load_models(false));
        // The metadata is not cleared.
        let (callback, runs) = stop_callback();
        fixture
            .controller
            .stop(SyncStopMetadataFate::KeepMetadata, callback);
        assert_eq!(
            vec![SyncStopMetadataFate::KeepMetadata],
            fixture.recorded.borrow().stops
        );
        assert_eq!(1, runs.get());
        assert_eq!(State::NotRunning, fixture.controller.state());
    }

    #[test]
    fn stop_when_datatype_disabled() {
        let fixture = Fixture::new();
        assert!(fixture.load_models(false));
        // The metadata is cleared.
        let (callback, runs) = stop_callback();
        fixture
            .controller
            .stop(SyncStopMetadataFate::ClearMetadata, callback);
        assert_eq!(
            vec![SyncStopMetadataFate::ClearMetadata],
            fixture.recorded.borrow().stops
        );
        assert_eq!(1, runs.get());
        assert_eq!(State::NotRunning, fixture.controller.state());
    }

    #[test]
    fn stop_while_stopping() {
        let fixture = Fixture::new();
        let (callback, _calls) = load_callback();
        fixture
            .controller
            .load_models(&make_configure_context(), callback);
        assert_eq!(State::ModelStarting, fixture.controller.state());
        let (_, start_callback) = fixture.take_start();
        // Stop() is deferred until the start has finished.
        let (stop, runs) = stop_callback();
        fixture
            .controller
            .stop(SyncStopMetadataFate::KeepMetadata, stop);
        assert_eq!(State::Stopping, fixture.controller.state());
        let (stop, runs2) = stop_callback();
        fixture
            .controller
            .stop(SyncStopMetadataFate::ClearMetadata, stop);
        assert_eq!(State::Stopping, fixture.controller.state());
        assert_eq!(0, runs.get());
        start_callback(Box::<Response>::default());
        // The data is cleared, and both stop callbacks run.
        assert_eq!(
            vec![SyncStopMetadataFate::ClearMetadata],
            fixture.recorded.borrow().stops
        );
        assert_eq!(1, runs.get());
        assert_eq!(1, runs2.get());
        assert_eq!(State::NotRunning, fixture.controller.state());
    }

    #[test]
    fn stop_before_load_models() {
        let fixture = Fixture::new();
        assert_eq!(State::NotRunning, fixture.controller.state());
        let (callback, runs) = stop_callback();
        fixture
            .controller
            .stop(SyncStopMetadataFate::ClearMetadata, callback);
        // OnSyncStopping() is not called, since the delegate never started.
        // ClearMetadataIfStopped() is called instead.
        assert!(fixture.recorded.borrow().stops.is_empty());
        assert_eq!(1, fixture.recorded.borrow().clear_metadata);
        assert_eq!(1, runs.get());
        assert_eq!(State::NotRunning, fixture.controller.state());
    }

    #[test]
    fn stop_during_failed_state() {
        let fixture = Fixture::new();
        let (callback, _calls) = load_callback();
        fixture
            .controller
            .load_models(&make_configure_context(), callback);
        assert_eq!(State::ModelStarting, fixture.controller.state());
        let (request, _start_callback) = fixture.take_start();
        let Some(error_handler) = request.error_handler.clone() else {
            panic!("no error handler");
        };
        error_handler(&generic_error());
        assert_eq!(State::Failed, fixture.controller.state());
        // ClearMetadataIfStopped() is called on Stop() when the fate is
        // CLEAR_METADATA.
        let clear_before = fixture.recorded.borrow().clear_metadata;
        let (stop, runs) = stop_callback();
        fixture
            .controller
            .stop(SyncStopMetadataFate::ClearMetadata, stop);
        assert_eq!(clear_before + 1, fixture.recorded.borrow().clear_metadata);
        assert_eq!(1, runs.get());
        // The state remains FAILED.
        assert_eq!(State::Failed, fixture.controller.state());
    }

    #[test]
    fn stop_during_failed_state_with_keep_metadata() {
        let fixture = Fixture::new();
        let (callback, _calls) = load_callback();
        fixture
            .controller
            .load_models(&make_configure_context(), callback);
        let (request, _start_callback) = fixture.take_start();
        let Some(error_handler) = request.error_handler.clone() else {
            panic!("no error handler");
        };
        error_handler(&generic_error());
        assert_eq!(State::Failed, fixture.controller.state());
        // Stop() with KEEP_METADATA does not call ClearMetadataIfStopped().
        let clear_before = fixture.recorded.borrow().clear_metadata;
        let (stop, runs) = stop_callback();
        fixture
            .controller
            .stop(SyncStopMetadataFate::KeepMetadata, stop);
        assert_eq!(clear_before, fixture.recorded.borrow().clear_metadata);
        assert_eq!(1, runs.get());
        assert_eq!(State::Failed, fixture.controller.state());
    }

    #[test]
    fn stop_while_starting() {
        let fixture = Fixture::new();
        let (callback, calls) = load_callback();
        fixture
            .controller
            .load_models(&make_configure_context(), callback);
        let (_, start_callback) = fixture.take_start();
        // A cancelled start never completes the load.
        let (stop, runs) = stop_callback();
        fixture
            .controller
            .stop(SyncStopMetadataFate::ClearMetadata, stop);
        assert_eq!(State::Stopping, fixture.controller.state());
        assert_eq!(0, runs.get());
        // Mimics the completion of OnSyncStarting().
        start_callback(Box::<Response>::default());
        assert_eq!(
            vec![SyncStopMetadataFate::ClearMetadata],
            fixture.recorded.borrow().stops
        );
        assert_eq!(1, runs.get());
        assert_eq!(State::NotRunning, fixture.controller.state());
        // A cancelled start never completes the load.
        assert!(calls.borrow().is_empty());
    }

    #[test]
    fn stop_while_starting_with_error() {
        let fixture = Fixture::new();
        fixture.controller.load_models(
            &make_configure_context(),
            Rc::new(|_: &Option<ModelError>| {}),
        );
        let (request, _start_callback) = fixture.take_start();
        let Some(error_handler) = request.error_handler.clone() else {
            panic!("no error handler");
        };
        // Stop() is deferred until the start has finished.
        let (stop, runs) = stop_callback();
        fixture
            .controller
            .stop(SyncStopMetadataFate::ClearMetadata, stop);
        assert_eq!(State::Stopping, fixture.controller.state());
        let before_start = histogram_count(START_FAILURES, TEST_DATA_TYPE);
        let before_run = histogram_count(RUN_FAILURES, TEST_DATA_TYPE);
        // Mimics the completion of OnSyncStarting(), with an error.
        error_handler(&generic_error());
        assert!(fixture.recorded.borrow().stops.is_empty());
        assert_eq!(1, runs.get());
        assert_eq!(State::Failed, fixture.controller.state());
        assert_eq!(
            histogram_count(START_FAILURES, TEST_DATA_TYPE),
            before_start + 1
        );
        assert_eq!(histogram_count(RUN_FAILURES, TEST_DATA_TYPE), before_run);
    }

    #[test]
    fn stop_while_error_in_flight() {
        let fixture = Fixture::new();
        fixture.controller.load_models(
            &make_configure_context(),
            Rc::new(|_: &Option<ModelError>| {}),
        );
        let (request, start_callback) = fixture.take_start();
        let Some(error_handler) = request.error_handler.clone() else {
            panic!("no error handler");
        };
        // Mimics the completion of OnSyncStarting().
        start_callback(Box::<Response>::default());
        assert_eq!(State::ModelLoaded, fixture.controller.state());
        // The UI stops the data type, and the error arrives later.
        let (stop, runs) = stop_callback();
        fixture
            .controller
            .stop(SyncStopMetadataFate::ClearMetadata, stop);
        assert_eq!(State::NotRunning, fixture.controller.state());
        assert_eq!(1, runs.get());
        let before_start = histogram_count(START_FAILURES, TEST_DATA_TYPE);
        let before_run = histogram_count(RUN_FAILURES, TEST_DATA_TYPE);
        // The late error sets FAILED without a histogram sample.
        error_handler(&generic_error());
        assert_eq!(State::Failed, fixture.controller.state());
        assert_eq!(
            histogram_count(START_FAILURES, TEST_DATA_TYPE),
            before_start
        );
        assert_eq!(histogram_count(RUN_FAILURES, TEST_DATA_TYPE), before_run);
    }

    #[test]
    fn report_error_while_starting() {
        let fixture = Fixture::new();
        fixture.controller.load_models(
            &make_configure_context(),
            Rc::new(|_: &Option<ModelError>| {}),
        );
        assert_eq!(State::ModelStarting, fixture.controller.state());
        // The delegate gets no OnSyncStopping() while starting, even though
        // ReportModelError() is called.
        fixture.controller.report_model_error(&generic_error());
        assert_eq!(State::Failed, fixture.controller.state());
        assert!(fixture.recorded.borrow().stops.is_empty());
        // Mimics the completion of OnSyncStarting().
        let (_, start_callback) = fixture.take_start();
        start_callback(Box::<Response>::default());
        assert_eq!(
            vec![SyncStopMetadataFate::KeepMetadata],
            fixture.recorded.borrow().stops
        );
        assert_eq!(State::Failed, fixture.controller.state());
    }

    #[test]
    fn stop_and_report_error_while_starting() {
        let fixture = Fixture::new();
        fixture.controller.load_models(
            &make_configure_context(),
            Rc::new(|_: &Option<ModelError>| {}),
        );
        assert_eq!(State::ModelStarting, fixture.controller.state());
        // Stop() is deferred until the start finishes or the error arrives.
        let (stop, runs) = stop_callback();
        fixture
            .controller
            .stop(SyncStopMetadataFate::ClearMetadata, stop);
        assert_eq!(State::Stopping, fixture.controller.state());
        // The error is treated as the completion of the stop, but the delegate
        // is only stopped when the load completes.
        fixture.controller.report_model_error(&generic_error());
        assert_eq!(1, runs.get());
        assert!(fixture.recorded.borrow().stops.is_empty());
        assert_eq!(State::Failed, fixture.controller.state());
        let (_, start_callback) = fixture.take_start();
        start_callback(Box::<Response>::default());
        assert_eq!(
            vec![SyncStopMetadataFate::ClearMetadata],
            fixture.recorded.borrow().stops
        );
        assert_eq!(State::Failed, fixture.controller.state());
    }

    #[test]
    fn toggle_sync_mode() {
        let recorded_full = Rc::new(RefCell::new(Recorded::default()));
        let recorded_transport = Rc::new(RefCell::new(Recorded::default()));
        let full = new_fake(&recorded_full);
        let transport = new_fake(&recorded_transport);
        let controller = DataTypeController::new(
            TEST_DATA_TYPE,
            forwarding(&full),
            Some(forwarding(&transport)),
            None,
        );
        let mut context = make_configure_context();

        // Starts sync with SyncMode::kTransportOnly.
        context.sync_mode = SyncMode::TransportOnly;
        controller.load_models(&context, Rc::new(|_: &Option<ModelError>| {}));
        assert_eq!(State::ModelStarting, controller.state());
        assert!(recorded_full.borrow().starts.is_empty());
        let (_, start_callback) = pop_start(&recorded_transport);
        start_callback(Box::<Response>::default());
        assert_eq!(State::ModelLoaded, controller.state());

        // Stops sync.
        controller.stop(SyncStopMetadataFate::ClearMetadata, Box::new(|| {}));
        assert_eq!(State::NotRunning, controller.state());
        assert!(recorded_full.borrow().stops.is_empty());
        assert_eq!(
            vec![SyncStopMetadataFate::ClearMetadata],
            recorded_transport.borrow().stops
        );

        // Starts sync with SyncMode::kFull.
        context.sync_mode = SyncMode::Full;
        controller.load_models(&context, Rc::new(|_: &Option<ModelError>| {}));
        assert_eq!(State::ModelStarting, controller.state());
        let (_, start_callback) = pop_start(&recorded_full);
        start_callback(Box::<Response>::default());
        assert_eq!(State::ModelLoaded, controller.state());

        // Stops sync.
        controller.stop(SyncStopMetadataFate::ClearMetadata, Box::new(|| {}));
        assert_eq!(State::NotRunning, controller.state());
        assert_eq!(
            vec![SyncStopMetadataFate::ClearMetadata],
            recorded_full.borrow().stops
        );
        assert_eq!(1, recorded_transport.borrow().stops.len());
    }

    /// The load callback stops the controller, as a UI does when the user cancels
    /// the sync. The delegate completes its start synchronously, so the callback
    /// runs inside `on_sync_starting`, and the stop must not borrow the delegate
    /// that is still in that call.
    #[test]
    fn stop_from_load_callback_after_synchronous_start() {
        let recorded = Rc::new(RefCell::new(Recorded::default()));
        let fake = Rc::new(RefCell::new(FakeDelegate {
            recorded: recorded.clone(),
            synchronous: true,
        }));
        let controller = Rc::new(DataTypeController::new(
            TEST_DATA_TYPE,
            forwarding(&fake),
            None,
            None,
        ));
        let stop_runs = Rc::new(Cell::new(0));
        let controller_for_callback = controller.clone();
        let stop_runs_for_callback = stop_runs.clone();
        let load_callback: ModelLoadCallback = Rc::new(move |error: &Option<ModelError>| {
            assert!(error.is_none());
            let runs = stop_runs_for_callback.clone();
            controller_for_callback.stop(
                SyncStopMetadataFate::KeepMetadata,
                Box::new(move || runs.set(runs.get() + 1)),
            );
        });
        controller.load_models(&make_configure_context(), load_callback);
        assert_eq!(1, stop_runs.get());
        assert_eq!(
            vec![SyncStopMetadataFate::KeepMetadata],
            recorded.borrow().stops
        );
        assert_eq!(State::NotRunning, controller.state());
    }

    /// Takes the pending start of `recorded`, which the test must find.
    fn pop_start(recorded: &Rc<RefCell<Recorded>>) -> StartCall {
        let Some(start) = recorded.borrow_mut().starts.pop() else {
            panic!("no start was requested");
        };
        start
    }

    #[test]
    fn report_error_after_loaded() {
        let fixture = Fixture::new();
        let (callback, _calls) = load_callback();
        fixture
            .controller
            .load_models(&make_configure_context(), callback);
        let (request, start_callback) = fixture.take_start();
        let Some(error_handler) = request.error_handler.clone() else {
            panic!("no error handler");
        };
        start_callback(Box::<Response>::default());
        assert_eq!(State::ModelLoaded, fixture.controller.state());
        // Now the run-time error.
        let before_start = histogram_count(START_FAILURES, TEST_DATA_TYPE);
        let before_run = histogram_count(RUN_FAILURES, TEST_DATA_TYPE);
        error_handler(&generic_error());
        assert_eq!(State::Failed, fixture.controller.state());
        assert_eq!(histogram_count(RUN_FAILURES, TEST_DATA_TYPE), before_run);
        assert_eq!(
            histogram_count(START_FAILURES, TEST_DATA_TYPE),
            before_start + 1
        );
    }

    #[test]
    fn report_error_after_registered_with_backend() {
        let fixture = Fixture::new();
        let (callback, _calls) = load_callback();
        fixture
            .controller
            .load_models(&make_configure_context(), callback);
        let (request, start_callback) = fixture.take_start();
        let Some(error_handler) = request.error_handler.clone() else {
            panic!("no error handler");
        };
        // A non-null processor is required for registering with the backend.
        start_callback(response_with_processor());
        assert_eq!(State::ModelLoaded, fixture.controller.state());
        assert!(fixture.controller.connect().is_some());
        assert_eq!(State::Running, fixture.controller.state());
        // Now the run-time error.
        let before_start = histogram_count(START_FAILURES, TEST_DATA_TYPE);
        let before_run = histogram_count(RUN_FAILURES, TEST_DATA_TYPE);
        error_handler(&generic_error());
        assert_eq!(State::Failed, fixture.controller.state());
        assert_eq!(
            histogram_count(START_FAILURES, TEST_DATA_TYPE),
            before_start
        );
        assert_eq!(
            histogram_count(RUN_FAILURES, TEST_DATA_TYPE),
            before_run + 1
        );
    }

    #[test]
    fn clear_metadata_when_datatype_not_running() {
        // Starts sync, then stops it without clearing the metadata, so that it
        // is NOT_RUNNING.
        let fixture = Fixture::new();
        assert!(fixture.load_models(false));
        assert!(fixture.controller.connect().is_some());
        let clear_before = fixture.recorded.borrow().clear_metadata;
        fixture
            .controller
            .stop(SyncStopMetadataFate::KeepMetadata, Box::new(|| {}));
        assert_eq!(
            vec![SyncStopMetadataFate::KeepMetadata],
            fixture.recorded.borrow().stops
        );
        assert_eq!(State::NotRunning, fixture.controller.state());
        // ClearMetadataIfStopped() is called on Stop() even when NOT_RUNNING.
        fixture
            .controller
            .stop(SyncStopMetadataFate::ClearMetadata, Box::new(|| {}));
        assert_eq!(State::NotRunning, fixture.controller.state());
        assert_eq!(clear_before + 1, fixture.recorded.borrow().clear_metadata);
    }
}
