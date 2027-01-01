// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/ble_synchronizer.{h,cc}`.
//!
//! [`BleSynchronizer`] keeps Bluetooth advertisement and discovery commands
//! apart: a new command starts at least 200 ms after the previous one ended.
//! The queue, the command types and their arguments are the ones of
//! `chromeos-ash-s41` ([`BleSynchronizerTypes`], [`Command`]).
//!
//! The C++ class derives from `BleSynchronizerBase`, and the base's methods
//! take the queue through `command_queue()`, as a reference into the object.
//! The Bluetooth callbacks and the posted completion tasks must reach the same
//! queue, so here the queue lives in a shared state that the callbacks hold a
//! `Weak` to. The four public methods of the base are therefore inherent
//! methods of [`BleSynchronizer`], with the same behaviour. The base trait is
//! not implemented for it.
//!
//! The Bluetooth adapter, advertisement and discovery session are traits of
//! this file, with the calls that this class makes. The `device-bluetooth`
//! crates do not offer the callback-based calls of the C++ adapter.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromeos_ash_s41::ble_synchronizer_base::{
    BleSynchronizerTypes, Command, RegisterArgs, StartDiscoveryArgs, StopDiscoveryArgs,
    UnregisterArgs,
};
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta};
use device_bluetooth_1::advertisement::BluetoothAdvertisement as PlatformAdvertisement;

/// The client name of the discovery session, `kScanClientName`.
const SCAN_CLIENT_NAME: &str = "Secure Channel";

/// `kTimeBetweenEachCommandMs`.
const TIME_BETWEEN_EACH_COMMAND_MS: i64 = 200;

/// `InstantTethering.BluetoothDiscoverySessionStarted`.
const DISCOVERY_SESSION_STARTED_HISTOGRAM: &str =
    "InstantTethering.BluetoothDiscoverySessionStarted";

/// `InstantTethering.BluetoothDiscoverySessionStopped`.
const DISCOVERY_SESSION_STOPPED_HISTOGRAM: &str =
    "InstantTethering.BluetoothDiscoverySessionStopped";

/// `device::BluetoothAdvertisement::ErrorCode`, with the values of the C++ enum
/// on Linux and ChromeOS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdvertisementErrorCode {
    /// `ERROR_UNSUPPORTED_PLATFORM`.
    UnsupportedPlatform = 0,
    /// `ERROR_ADVERTISEMENT_ALREADY_EXISTS`.
    AdvertisementAlreadyExists = 1,
    /// `ERROR_ADVERTISEMENT_DOES_NOT_EXIST`.
    AdvertisementDoesNotExist = 2,
    /// `ERROR_ADVERTISEMENT_INVALID_LENGTH`.
    AdvertisementInvalidLength = 3,
    /// `ERROR_STARTING_ADVERTISEMENT`.
    StartingAdvertisement = 4,
    /// `ERROR_RESET_ADVERTISING`.
    ResetAdvertising = 5,
    /// `ERROR_ADAPTER_POWERED_OFF`.
    AdapterPoweredOff = 6,
    /// `ERROR_INVALID_ADVERTISEMENT_INTERVAL`, compiled for Linux and ChromeOS.
    InvalidAdvertisementInterval = 7,
    /// `INVALID_ADVERTISEMENT_ERROR_CODE`.
    InvalidAdvertisementErrorCode = 8,
}

/// `device::BluetoothAdvertisement::AdvertisementType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdvertisementType {
    /// `ADVERTISEMENT_TYPE_BROADCAST`.
    Broadcast = 0,
    /// `ADVERTISEMENT_TYPE_PERIPHERAL`.
    Peripheral = 1,
}

/// `device::BluetoothAdvertisement::Data`, with the fields that this class
/// passes on and the fixtures of the tests set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdvertisementData {
    /// The advertisement type.
    pub advertisement_type: AdvertisementType,
    /// `service_uuids()`.
    pub service_uuids: Vec<String>,
}

/// `device::BluetoothTransport`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BluetoothTransport {
    /// `BLUETOOTH_TRANSPORT_INVALID`.
    Invalid = 0x00,
    /// `BLUETOOTH_TRANSPORT_CLASSIC`.
    Classic = 0x01,
    /// `BLUETOOTH_TRANSPORT_LE`.
    Le = 0x02,
    /// `BLUETOOTH_TRANSPORT_DUAL`.
    Dual = 0x03,
}

/// `device::BluetoothDiscoveryFilter`, with the transport only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BluetoothDiscoveryFilter {
    transport: BluetoothTransport,
}

impl BluetoothDiscoveryFilter {
    /// `BluetoothDiscoveryFilter(transport)`.
    pub fn new(transport: BluetoothTransport) -> Self {
        Self { transport }
    }

    /// `GetTransport()`.
    pub fn get_transport(&self) -> BluetoothTransport {
        self.transport
    }
}

/// `device::BluetoothAdvertisement`, as a shared pointer. Its `unregister`
/// comes from `device-bluetooth-1`.
pub type Advertisement = Rc<dyn PlatformAdvertisement<ErrorCode = AdvertisementErrorCode>>;

/// `device::BluetoothDiscoverySession`, as the shared pointer that the adapter
/// hands out.
pub type DiscoverySessionHandle = Rc<dyn BluetoothDiscoverySession>;

/// The calls that this class makes on `device::BluetoothDiscoverySession`.
pub trait BluetoothDiscoverySession {
    /// `Stop(callback, error_callback)`. Runs exactly one of the two closures,
    /// later or during the call.
    fn stop(&self, callback: Box<dyn FnOnce()>, error_callback: Box<dyn FnOnce()>);
}

/// The calls that this class makes on `device::BluetoothAdapter`.
pub trait BluetoothAdapter {
    /// `RegisterAdvertisement(data, callback, error_callback)`.
    fn register_advertisement(
        &self,
        advertisement_data: AdvertisementData,
        callback: Box<dyn FnOnce(Advertisement)>,
        error_callback: Box<dyn FnOnce(AdvertisementErrorCode)>,
    );

    /// `StartDiscoverySessionWithFilter(filter, client_name, callback,
    /// error_callback)`. The callback gets the new session.
    fn start_discovery_session_with_filter(
        &self,
        discovery_filter: BluetoothDiscoveryFilter,
        client_name: &str,
        callback: Box<dyn FnOnce(DiscoverySessionHandle)>,
        error_callback: Box<dyn FnOnce()>,
    );
}

/// `BleSynchronizerTypes` of this class: the Bluetooth types of the commands.
pub struct BleTypes;

impl BleSynchronizerTypes for BleTypes {
    type AdvertisementData = AdvertisementData;
    type Advertisement = Advertisement;
    type CreateAdvertisementCallback = Box<dyn FnOnce(Advertisement)>;
    type AdvertisementErrorCallback = Box<dyn FnOnce(AdvertisementErrorCode)>;
    type AdvertisementSuccessCallback = Box<dyn FnOnce()>;
    type AdvertisementErrorHandler = Box<dyn FnOnce(AdvertisementErrorCode)>;
    type DiscoverySessionCallback = Box<dyn FnOnce(DiscoverySessionHandle)>;
    type AdapterErrorCallback = Box<dyn FnOnce()>;
    type DiscoverySession = Weak<dyn BluetoothDiscoverySession>;
    type DiscoverySessionErrorCallback = Box<dyn FnOnce()>;
}

/// The one-shot timer, `base::OneShotTimer`.
pub trait OneShotTimer {
    /// `Start(delay, callback)`. A timer that is running is replaced.
    fn start(&self, delay: TimeDelta, callback: Box<dyn FnOnce()>);

    /// `IsRunning()`: true from `start` until the callback has run or the
    /// timer was cancelled.
    fn is_running(&self) -> bool;
}

/// A [`OneShotTimer`] that runs its callback as a delayed task of a
/// [`TaskQueue`].
pub struct TaskQueueTimer {
    queue: TaskQueue,
    pending: Cell<Option<TaskId>>,
}

impl TaskQueueTimer {
    /// A timer on `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            pending: Cell::new(None),
        }
    }
}

impl OneShotTimer for TaskQueueTimer {
    fn start(&self, delay: TimeDelta, callback: Box<dyn FnOnce()>) {
        if let Some(id) = self.pending.take() {
            self.queue.cancel(id);
        }
        let id = self.queue.post_delayed(delay, callback);
        self.pending.set(Some(id));
    }

    fn is_running(&self) -> bool {
        self.pending
            .get()
            .is_some_and(|id| self.queue.is_pending(id))
    }
}

/// `BleSynchronizer::BluetoothAdvertisementResult`. The values are those of the
/// C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BluetoothAdvertisementResult {
    /// `SUCCESS`.
    Success = 0,
    /// `ERROR_UNSUPPORTED_PLATFORM`.
    ErrorUnsupportedPlatform = 1,
    /// `ERROR_ADVERTISEMENT_ALREADY_EXISTS`.
    ErrorAdvertisementAlreadyExists = 2,
    /// `ERROR_ADVERTISEMENT_DOES_NOT_EXIST`.
    ErrorAdvertisementDoesNotExist = 3,
    /// `ERROR_ADVERTISEMENT_INVALID_LENGTH`.
    ErrorAdvertisementInvalidLength = 4,
    /// `ERROR_INVALID_ADVERTISEMENT_INTERVAL`.
    ErrorInvalidAdvertisementInterval = 5,
    /// `ERROR_RESET_ADVERTISING`.
    ErrorResetAdvertising = 6,
    /// `INVALID_ADVERTISEMENT_ERROR_CODE`.
    InvalidAdvertisementErrorCode = 7,
    /// `BLUETOOTH_ADVERTISEMENT_RESULT_UNKNOWN`: a code that is not recognized.
    Unknown = 8,
    /// `BLUETOOTH_ADVERTISEMENT_RESULT_MAX`, the number of results.
    Max = 9,
}

/// `BleSynchronizer::BluetoothAdvertisementErrorCodeToResult`.
pub fn bluetooth_advertisement_error_code_to_result(
    error_code: AdvertisementErrorCode,
) -> BluetoothAdvertisementResult {
    match error_code {
        AdvertisementErrorCode::UnsupportedPlatform => {
            BluetoothAdvertisementResult::ErrorUnsupportedPlatform
        }
        AdvertisementErrorCode::AdvertisementAlreadyExists => {
            BluetoothAdvertisementResult::ErrorAdvertisementAlreadyExists
        }
        AdvertisementErrorCode::AdvertisementDoesNotExist => {
            BluetoothAdvertisementResult::ErrorAdvertisementDoesNotExist
        }
        AdvertisementErrorCode::AdvertisementInvalidLength => {
            BluetoothAdvertisementResult::ErrorAdvertisementInvalidLength
        }
        AdvertisementErrorCode::InvalidAdvertisementInterval => {
            BluetoothAdvertisementResult::ErrorInvalidAdvertisementInterval
        }
        AdvertisementErrorCode::ResetAdvertising => {
            BluetoothAdvertisementResult::ErrorResetAdvertising
        }
        AdvertisementErrorCode::InvalidAdvertisementErrorCode => {
            BluetoothAdvertisementResult::InvalidAdvertisementErrorCode
        }
        AdvertisementErrorCode::StartingAdvertisement
        | AdvertisementErrorCode::AdapterPoweredOff => BluetoothAdvertisementResult::Unknown,
    }
}

/// The state of a [`BleSynchronizer`]. The callbacks of the adapter and the
/// posted tasks hold a `Weak` to it.
struct State {
    /// `bluetooth_adapter_`.
    bluetooth_adapter: Rc<dyn BluetoothAdapter>,
    /// `command_queue()`.
    command_queue: VecDeque<Command<BleTypes>>,
    /// `current_command_`.
    current_command: Option<Command<BleTypes>>,
    /// `timer_`.
    timer: Rc<dyn OneShotTimer>,
    /// `clock_`.
    clock: Rc<dyn Clock>,
    /// `task_runner_`: where the completion of a command is posted.
    task_queue: TaskQueue,
    /// `last_command_end_timestamp_`. It is null until a command has ended.
    last_command_end_timestamp: Time,
    /// The UMA histograms.
    histograms: Histograms,
}

/// `secure_channel::BleSynchronizer`: sends the Bluetooth advertisement and
/// discovery commands with a pause of 200 ms between two of them.
pub struct BleSynchronizer {
    state: Rc<RefCell<State>>,
}

impl BleSynchronizer {
    /// `BleSynchronizer(bluetooth_adapter)`. The C++ constructor takes the
    /// default clock and task runner of the thread; here the caller gives them.
    pub fn new(
        bluetooth_adapter: Rc<dyn BluetoothAdapter>,
        task_queue: TaskQueue,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> Self {
        let timer: Rc<dyn OneShotTimer> = Rc::new(TaskQueueTimer::new(task_queue.clone()));
        Self {
            state: Rc::new(RefCell::new(State {
                bluetooth_adapter,
                command_queue: VecDeque::new(),
                current_command: None,
                timer,
                clock,
                task_queue,
                last_command_end_timestamp: Time::default(),
                histograms,
            })),
        }
    }

    /// `SetTestDoubles`: replaces the timer, the clock and the task runner.
    pub fn set_test_doubles(
        &self,
        test_timer: Rc<dyn OneShotTimer>,
        test_clock: Rc<dyn Clock>,
        test_task_queue: TaskQueue,
    ) {
        let mut state = self.state.borrow_mut();
        state.timer = test_timer;
        state.clock = test_clock;
        state.task_queue = test_task_queue;
    }

    /// `RegisterAdvertisement`: queues the command and processes the queue.
    pub fn register_advertisement(
        &self,
        advertisement_data: AdvertisementData,
        callback: Box<dyn FnOnce(Advertisement)>,
        error_callback: Box<dyn FnOnce(AdvertisementErrorCode)>,
    ) {
        self.state
            .borrow_mut()
            .command_queue
            .push_back(Command::RegisterAdvertisement(Box::new(RegisterArgs {
                advertisement_data,
                callback,
                error_callback,
            })));
        process_queue(&self.state);
    }

    /// `UnregisterAdvertisement`: queues the command and processes the queue.
    pub fn unregister_advertisement(
        &self,
        advertisement: Advertisement,
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce(AdvertisementErrorCode)>,
    ) {
        self.state
            .borrow_mut()
            .command_queue
            .push_back(Command::UnregisterAdvertisement(Box::new(UnregisterArgs {
                advertisement,
                callback,
                error_callback,
            })));
        process_queue(&self.state);
    }

    /// `StartDiscoverySession`: queues the command and processes the queue.
    pub fn start_discovery_session(
        &self,
        callback: Box<dyn FnOnce(DiscoverySessionHandle)>,
        error_callback: Box<dyn FnOnce()>,
    ) {
        self.state
            .borrow_mut()
            .command_queue
            .push_back(Command::StartDiscovery(Box::new(StartDiscoveryArgs {
                callback,
                error_callback,
            })));
        process_queue(&self.state);
    }

    /// `StopDiscoverySession`: queues the command and processes the queue.
    pub fn stop_discovery_session(
        &self,
        discovery_session: Weak<dyn BluetoothDiscoverySession>,
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce()>,
    ) {
        self.state
            .borrow_mut()
            .command_queue
            .push_back(Command::StopDiscovery(Box::new(StopDiscoveryArgs {
                discovery_session,
                callback,
                error_callback,
            })));
        process_queue(&self.state);
    }
}

/// `BleSynchronizer::Factory`: creates the synchronizer, or the one of a test
/// factory.
pub trait BleSynchronizerFactory {
    /// `CreateInstance`.
    fn create_instance(
        &self,
        bluetooth_adapter: Rc<dyn BluetoothAdapter>,
        task_queue: TaskQueue,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> BleSynchronizer;
}

thread_local! {
    /// `Factory::test_factory_`. It holds an `Rc`, so it is per thread.
    static TEST_FACTORY: RefCell<Option<Rc<dyn BleSynchronizerFactory>>> =
        const { RefCell::new(None) };
}

/// `BleSynchronizer::Factory`.
pub struct Factory;

impl Factory {
    /// `Factory::Create`: uses the test factory of this thread, if one is set.
    pub fn create(
        bluetooth_adapter: Rc<dyn BluetoothAdapter>,
        task_queue: TaskQueue,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> BleSynchronizer {
        let test_factory = TEST_FACTORY.with(|factory| factory.borrow().clone());
        match test_factory {
            Some(factory) => {
                factory.create_instance(bluetooth_adapter, task_queue, clock, histograms)
            }
            None => BleSynchronizer::new(bluetooth_adapter, task_queue, clock, histograms),
        }
    }

    /// `Factory::SetFactoryForTesting`. Passing `None` restores the default.
    pub fn set_factory_for_testing(test_factory: Option<Rc<dyn BleSynchronizerFactory>>) {
        let previous = TEST_FACTORY.with(|factory| factory.replace(test_factory));
        drop(previous);
    }
}

/// `BleSynchronizer::ProcessQueue`: starts the next command, unless one is
/// running, the queue is empty, or the timer has to wait.
fn process_queue(this: &Rc<RefCell<State>>) {
    let (timer, clock) = {
        let state = this.borrow();
        if state.current_command.is_some() || state.command_queue.is_empty() {
            return;
        }
        (state.timer.clone(), state.clock.clone())
    };

    // If the timer is already running, there is nothing to do until it fires.
    if timer.is_running() {
        return;
    }

    let current_timestamp = clock.now();
    let last_command_end_timestamp = this.borrow().last_command_end_timestamp;
    let time_since_last_command_ended = current_timestamp - last_command_end_timestamp;

    // If a Bluetooth command ended less than kTimeBetweenEachCommandMs ago,
    // wait. Sending commands too frequently can cause race conditions.
    let time_between_each_command = TimeDelta::from_millis(TIME_BETWEEN_EACH_COMMAND_MS);
    if !last_command_end_timestamp.is_null()
        && time_since_last_command_ended < time_between_each_command
    {
        let weak = Rc::downgrade(this);
        timer.start(
            time_between_each_command,
            Box::new(move || {
                if let Some(this) = weak.upgrade() {
                    process_queue(&this);
                }
            }),
        );
        return;
    }

    let mut state = this.borrow_mut();
    let Some(command) = state.command_queue.pop_front() else {
        return;
    };
    match command {
        Command::RegisterAdvertisement(register_args) => {
            let advertisement_data = register_args.advertisement_data.clone();
            state.current_command = Some(Command::RegisterAdvertisement(register_args));
            let adapter = state.bluetooth_adapter.clone();
            drop(state);

            let on_registered = Rc::downgrade(this);
            let on_error = Rc::downgrade(this);
            adapter.register_advertisement(
                advertisement_data,
                Box::new(move |advertisement| {
                    if let Some(this) = on_registered.upgrade() {
                        on_advertisement_registered(&this, advertisement);
                    }
                }),
                Box::new(move |error_code| {
                    if let Some(this) = on_error.upgrade() {
                        on_error_registering_advertisement(&this, error_code);
                    }
                }),
            );
        }
        Command::UnregisterAdvertisement(unregister_args) => {
            let advertisement = unregister_args.advertisement.clone();
            state.current_command = Some(Command::UnregisterAdvertisement(unregister_args));
            drop(state);

            let on_success = Rc::downgrade(this);
            let on_error = Rc::downgrade(this);
            advertisement.unregister(
                Box::new(move || {
                    if let Some(this) = on_success.upgrade() {
                        on_advertisement_unregistered(&this);
                    }
                }),
                Box::new(move |error_code| {
                    if let Some(this) = on_error.upgrade() {
                        on_error_unregistering_advertisement(&this, error_code);
                    }
                }),
            );
        }
        Command::StartDiscovery(start_discovery_args) => {
            state.current_command = Some(Command::StartDiscovery(start_discovery_args));
            let adapter = state.bluetooth_adapter.clone();
            drop(state);

            let on_session = Rc::downgrade(this);
            let on_error = Rc::downgrade(this);
            adapter.start_discovery_session_with_filter(
                BluetoothDiscoveryFilter::new(BluetoothTransport::Le),
                SCAN_CLIENT_NAME,
                Box::new(move |discovery_session| {
                    if let Some(this) = on_session.upgrade() {
                        on_discovery_session_started(&this, discovery_session);
                    }
                }),
                Box::new(move || {
                    if let Some(this) = on_error.upgrade() {
                        on_error_starting_discovery_session(&this);
                    }
                }),
            );
        }
        Command::StopDiscovery(stop_discovery_args) => {
            // If the discovery session has been deleted, there is nothing to stop.
            let Some(discovery_session) = stop_discovery_args.discovery_session.upgrade() else {
                drop(state);
                // current_command_.reset(), then the next command.
                drop(stop_discovery_args);
                process_queue(this);
                return;
            };
            state.current_command = Some(Command::StopDiscovery(stop_discovery_args));
            drop(state);

            let on_stopped = Rc::downgrade(this);
            let on_error = Rc::downgrade(this);
            discovery_session.stop(
                Box::new(move || {
                    if let Some(this) = on_stopped.upgrade() {
                        on_discovery_session_stopped(&this);
                    }
                }),
                Box::new(move || {
                    if let Some(this) = on_error.upgrade() {
                        on_discovery_session_stopped_error(&this);
                    }
                }),
            );
        }
    }
}

/// `OnAdvertisementRegistered`.
fn on_advertisement_registered(this: &Rc<RefCell<State>>, advertisement: Advertisement) {
    schedule_command_completion(this);
    let callback = {
        let mut state = this.borrow_mut();
        match state.current_command.as_mut() {
            Some(Command::RegisterAdvertisement(register_args)) => {
                std::mem::replace(&mut register_args.callback, Box::new(|_: Advertisement| {}))
            }
            _ => {
                debug_assert!(false, "register_args of the current command");
                return;
            }
        }
    };
    // The callback runs after the borrow has ended.
    callback(advertisement);
}

/// `OnErrorRegisteringAdvertisement`.
fn on_error_registering_advertisement(
    this: &Rc<RefCell<State>>,
    error_code: AdvertisementErrorCode,
) {
    schedule_command_completion(this);
    let callback = {
        let mut state = this.borrow_mut();
        match state.current_command.as_mut() {
            Some(Command::RegisterAdvertisement(register_args)) => std::mem::replace(
                &mut register_args.error_callback,
                Box::new(|_: AdvertisementErrorCode| {}),
            ),
            _ => {
                debug_assert!(false, "register_args of the current command");
                return;
            }
        }
    };
    callback(error_code);
}

/// `OnAdvertisementUnregistered`.
fn on_advertisement_unregistered(this: &Rc<RefCell<State>>) {
    schedule_command_completion(this);
    let callback = {
        let mut state = this.borrow_mut();
        match state.current_command.as_mut() {
            Some(Command::UnregisterAdvertisement(unregister_args)) => {
                std::mem::replace(&mut unregister_args.callback, Box::new(|| {}))
            }
            _ => {
                debug_assert!(false, "unregister_args of the current command");
                return;
            }
        }
    };
    callback();
}

/// `OnErrorUnregisteringAdvertisement`.
fn on_error_unregistering_advertisement(
    this: &Rc<RefCell<State>>,
    error_code: AdvertisementErrorCode,
) {
    schedule_command_completion(this);
    if error_code == AdvertisementErrorCode::AdvertisementDoesNotExist {
        // The advertisement no longer exists, which should never happen since
        // unregistration has not succeeded. Invoke the success callback, as
        // the C++ does (crbug.com/738222).
        let callback = {
            let mut state = this.borrow_mut();
            match state.current_command.as_mut() {
                Some(Command::UnregisterAdvertisement(unregister_args)) => {
                    std::mem::replace(&mut unregister_args.callback, Box::new(|| {}))
                }
                _ => {
                    debug_assert!(false, "unregister_args of the current command");
                    return;
                }
            }
        };
        callback();
    } else {
        let callback = {
            let mut state = this.borrow_mut();
            match state.current_command.as_mut() {
                Some(Command::UnregisterAdvertisement(unregister_args)) => std::mem::replace(
                    &mut unregister_args.error_callback,
                    Box::new(|_: AdvertisementErrorCode| {}),
                ),
                _ => {
                    debug_assert!(false, "unregister_args of the current command");
                    return;
                }
            }
        };
        callback(error_code);
    }
}

/// `OnDiscoverySessionStarted`.
fn on_discovery_session_started(
    this: &Rc<RefCell<State>>,
    discovery_session: DiscoverySessionHandle,
) {
    record_discovery_session_started(&this.borrow().histograms, true);
    schedule_command_completion(this);
    let callback = {
        let mut state = this.borrow_mut();
        match state.current_command.as_mut() {
            Some(Command::StartDiscovery(start_discovery_args)) => std::mem::replace(
                &mut start_discovery_args.callback,
                Box::new(|_: DiscoverySessionHandle| {}),
            ),
            _ => {
                debug_assert!(false, "start_discovery_args of the current command");
                return;
            }
        }
    };
    callback(discovery_session);
}

/// `OnErrorStartingDiscoverySession`.
fn on_error_starting_discovery_session(this: &Rc<RefCell<State>>) {
    record_discovery_session_started(&this.borrow().histograms, false);
    schedule_command_completion(this);
    let callback = {
        let mut state = this.borrow_mut();
        match state.current_command.as_mut() {
            Some(Command::StartDiscovery(start_discovery_args)) => {
                std::mem::replace(&mut start_discovery_args.error_callback, Box::new(|| {}))
            }
            _ => {
                debug_assert!(false, "start_discovery_args of the current command");
                return;
            }
        }
    };
    callback();
}

/// `OnDiscoverySessionStopped`.
fn on_discovery_session_stopped(this: &Rc<RefCell<State>>) {
    record_discovery_session_stopped(&this.borrow().histograms, true);
    schedule_command_completion(this);
    let callback = {
        let mut state = this.borrow_mut();
        match state.current_command.as_mut() {
            Some(Command::StopDiscovery(stop_discovery_args)) => {
                std::mem::replace(&mut stop_discovery_args.callback, Box::new(|| {}))
            }
            _ => {
                debug_assert!(false, "stop_discovery_args of the current command");
                return;
            }
        }
    };
    callback();
}

/// `OnDiscoverySessionStoppedError`.
fn on_discovery_session_stopped_error(this: &Rc<RefCell<State>>) {
    record_discovery_session_stopped(&this.borrow().histograms, false);
    schedule_command_completion(this);
    let callback = {
        let mut state = this.borrow_mut();
        match state.current_command.as_mut() {
            Some(Command::StopDiscovery(stop_discovery_args)) => {
                std::mem::replace(&mut stop_discovery_args.error_callback, Box::new(|| {}))
            }
            _ => {
                debug_assert!(false, "stop_discovery_args of the current command");
                return;
            }
        }
    };
    callback();
}

/// `ScheduleCommandCompletion`: the completion runs as the next task, after the
/// task that called back. Completing it there keeps this object valid when the
/// callback has shut down the component that owns it (crbug.com/770863).
fn schedule_command_completion(this: &Rc<RefCell<State>>) {
    let task_queue = this.borrow().task_queue.clone();
    let weak = Rc::downgrade(this);
    let _ = task_queue.post(move || {
        if let Some(this) = weak.upgrade() {
            complete_current_command(&this);
        }
    });
}

/// `CompleteCurrentCommand`.
fn complete_current_command(this: &Rc<RefCell<State>>) {
    let clock = this.borrow().clock.clone();
    let now = clock.now();
    let finished = {
        let mut state = this.borrow_mut();
        let finished = state.current_command.take();
        state.last_command_end_timestamp = now;
        finished
    };
    // Dropping the command can drop callbacks of the caller.
    drop(finished);
    process_queue(this);
}

/// `RecordDiscoverySessionStarted`.
fn record_discovery_session_started(histograms: &Histograms, success: bool) {
    histograms.record(DISCOVERY_SESSION_STARTED_HISTOGRAM, i64::from(success));
}

/// `RecordDiscoverySessionStopped`.
fn record_discovery_session_stopped(histograms: &Histograms, success: bool) {
    histograms.record(DISCOVERY_SESSION_STOPPED_HISTOGRAM, i64::from(success));
}
