// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/midi/midi_manager.h` and `.cc`: the base class of the MIDI
//! managers of the platforms. It keeps the clients, the ports and the
//! initialization state, and it distributes the events to the clients.
//!
//! The C++ class is shared between threads and guards its state with `lock_`.
//! This port runs on one thread: the state sits in a `RefCell`, and the
//! clients are held with `Weak`, so that the manager does not own them. Every
//! call into a client runs on a copy of the client list, so that no borrow of
//! the state is held while client code runs.
//!
//! Platform managers override the virtual methods of the C++ class with a
//! [`MidiBackend`]. The platform managers themselves are not ported here.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeTicks;

use crate::midi_service::MidiService;
use crate::midi_service_mojom as mojom;
use crate::midi_service_mojom::{PortInfo, PortState};

/// The histogram that counts the events of a manager.
const USAGE_HISTOGRAM: &str = "Media.Midi.Usage";
/// The histogram that records how a manager was used for sending and receiving.
const SEND_RECEIVE_USAGE_HISTOGRAM: &str = "Media.Midi.SendReceiveUsage";

/// The values of `Usage` in the C++ file. New items are only appended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Usage {
    Created,
    CreatedOnUnsupportedPlatforms,
    SessionStarted,
    SessionEnded,
    Initialized,
    InputPortAdded,
    OutputPortAdded,
    ErrorObserved,
}

/// The values of `SendReceiveUsage` in the C++ file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SendReceiveUsage {
    NoUse,
    Sent,
    Received,
    SentAndReceived,
}

fn report_usage(histograms: &Histograms, usage: Usage) {
    histograms.record(USAGE_HISTOGRAM, usage as i64);
}

/// A client registers with a [`MidiManager`] to receive MIDI data. See
/// `MidiManager::start_session` and `MidiManager::end_session`.
///
/// The methods take `&self`: a client keeps its own state with interior
/// mutability.
pub trait MidiManagerClient {
    /// `AddInputPort()`. Called before `complete_start_session` to notify the
    /// existing ports, and afterwards for the ports that are added.
    fn add_input_port(&self, info: &PortInfo);
    /// `AddOutputPort()`, the same as `add_input_port` for output ports.
    fn add_output_port(&self, info: &PortInfo);
    /// `SetInputPortState()`. Called when a known input port is disconnected or
    /// connected again.
    fn set_input_port_state(&self, port_index: u32, state: PortState);
    /// `SetOutputPortState()`, the same as `set_input_port_state` for output
    /// ports.
    fn set_output_port_state(&self, port_index: u32, state: PortState);
    /// `CompleteStartSession()`. Called when the platform preparation is done.
    fn complete_start_session(&self, result: mojom::Result);
    /// `ReceiveMidiData()`. `port_index` is an index into the input ports, and
    /// `data` holds one or more MIDI messages.
    fn receive_midi_data(&self, port_index: u32, data: &[u8], timestamp: TimeTicks);
    /// `AccumulateMidiBytesSent()`. Called when `n` bytes have reached the
    /// hardware, after `dispatch_send_midi_data`.
    fn accumulate_midi_bytes_sent(&self, n: usize);
    /// `Detach()`. Called when the manager shuts down at once. The client must
    /// not use the manager after this call.
    fn detach(&self);
}

/// The methods that a platform manager overrides in the C++ class. The
/// defaults are the ones of the base `MidiManager`.
pub trait MidiBackend {
    /// `StartInitialization()`. The base class completes at once with
    /// `NOT_SUPPORTED`. A platform may call
    /// [`MidiManager::complete_initialization`] later.
    fn start_initialization(&self, manager: &MidiManager) {
        manager.complete_initialization(mojom::Result::NotSupported);
    }

    /// `DispatchSendMidiData()`. The base class does not implement it.
    ///
    /// # Panics
    ///
    /// Panics in the base class, where the C++ `NOTREACHED()` ends the process.
    fn dispatch_send_midi_data(
        &self,
        _manager: &MidiManager,
        _client: &Rc<dyn MidiManagerClient>,
        _port_index: u32,
        _data: &[u8],
        _timestamp: TimeTicks,
    ) {
        panic!("DispatchSendMidiData is not implemented by the base MidiManager");
    }

    /// `GetBackendName()`: the name of the platform for its histogram, or
    /// `None` in the base class.
    fn backend_name(&self) -> Option<&'static str> {
        None
    }
}

/// The base class itself: every default of [`MidiBackend`].
struct BaseBackend;

impl MidiBackend for BaseBackend {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InitializationState {
    NotStarted,
    Started,
    Completed,
}

/// The state that `lock_` protects in the C++ class.
struct State {
    initialization_state: InitializationState,
    /// The result of the initialization. `NotInitialized` until it completes.
    result: mojom::Result,
    /// The clients that wait for `complete_start_session`, in the order in
    /// which they started.
    pending_clients: Vec<Weak<dyn MidiManagerClient>>,
    /// The clients that receive MIDI data, in the order in which they started.
    clients: Vec<Weak<dyn MidiManagerClient>>,
    input_ports: Vec<PortInfo>,
    output_ports: Vec<PortInfo>,
    data_sent: bool,
    data_received: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            initialization_state: InitializationState::NotStarted,
            result: mojom::Result::NotInitialized,
            pending_clients: Vec::new(),
            clients: Vec::new(),
            input_ports: Vec::new(),
            output_ports: Vec::new(),
            data_sent: false,
            data_received: false,
        }
    }
}

fn same_client(entry: &Weak<dyn MidiManagerClient>, client: &Rc<dyn MidiManagerClient>) -> bool {
    Weak::ptr_eq(entry, &Rc::downgrade(client))
}

fn contains_client(
    list: &[Weak<dyn MidiManagerClient>],
    client: &Rc<dyn MidiManagerClient>,
) -> bool {
    list.iter().any(|entry| same_client(entry, client))
}

/// The clients of `list` that still exist.
fn live_clients(list: &[Weak<dyn MidiManagerClient>]) -> Vec<Rc<dyn MidiManagerClient>> {
    list.iter().filter_map(Weak::upgrade).collect()
}

/// Manages access to the MIDI hardware of one platform. The C++ class runs on
/// the I/O thread; see the module documentation for this port.
pub struct MidiManager {
    backend: Box<dyn MidiBackend>,
    service: Weak<MidiService>,
    histograms: Histograms,
    state: RefCell<State>,
}

impl MidiManager {
    /// `kMaxPendingClientCount`: the most clients that may wait for the
    /// initialization.
    pub const MAX_PENDING_CLIENT_COUNT: usize = 128;

    /// `MidiManager(MidiService*)`: the base class, with the defaults of
    /// [`MidiBackend`].
    pub fn new(service: &Rc<MidiService>) -> Self {
        Self::with_backend(service, Box::new(BaseBackend))
    }

    /// A manager of a platform, which overrides the methods of [`MidiBackend`].
    pub fn with_backend(service: &Rc<MidiService>, backend: Box<dyn MidiBackend>) -> Self {
        let manager = Self {
            backend,
            service: Rc::downgrade(service),
            histograms: service.histograms(),
            state: RefCell::new(State::default()),
        };
        report_usage(&manager.histograms, Usage::Created);
        manager
    }

    /// The body of `MidiManager::Create()` for the platforms that have no MIDI
    /// backend of their own. The C++ `Create()` of the Linux build is in
    /// `midi_manager_alsa.cc`, and is not ported here; see `lib.rs`.
    pub fn create_on_unsupported_platform(service: &Rc<MidiService>) -> Self {
        report_usage(&service.histograms(), Usage::CreatedOnUnsupportedPlatforms);
        Self::new(service)
    }

    /// `StartSession()`. If the manager is ready, the client gets
    /// `complete_start_session` before this call returns. Otherwise the
    /// initialization starts, if it has not started yet, and the client waits
    /// for it.
    ///
    /// # Panics
    ///
    /// Panics if `client` has a session already, as the C++ `CHECK` does.
    pub fn start_session(&self, client: &Rc<dyn MidiManagerClient>) {
        report_usage(&self.histograms, Usage::SessionStarted);

        let mut needs_initialization = false;
        {
            let mut state = self.state.borrow_mut();
            assert!(
                !contains_client(&state.clients, client),
                "the client has a session already"
            );
            assert!(
                !contains_client(&state.pending_clients, client),
                "the client waits for a session already"
            );

            if state.initialization_state == InitializationState::Completed {
                // The platform initialization was done for the clients before.
                let result = state.result;
                let (inputs, outputs) = if result == mojom::Result::Ok {
                    (state.input_ports.clone(), state.output_ports.clone())
                } else {
                    (Vec::new(), Vec::new())
                };
                drop(state);

                for info in &inputs {
                    client.add_input_port(info);
                }
                for info in &outputs {
                    client.add_output_port(info);
                }
                // Complete synchronously with the result of the initialization.
                self.state.borrow_mut().clients.push(Rc::downgrade(client));
                client.complete_start_session(result);
                return;
            }

            // Do not accept a new request when too many clients are pending.
            if state.pending_clients.len() >= Self::MAX_PENDING_CLIENT_COUNT {
                drop(state);
                client.complete_start_session(mojom::Result::InitializationError);
                return;
            }

            if state.initialization_state == InitializationState::NotStarted {
                needs_initialization = true;
                state.initialization_state = InitializationState::Started;
            }
            state.pending_clients.push(Rc::downgrade(client));
        }

        if needs_initialization {
            // `CompleteInitialization()` is called once the platform is ready.
            self.backend.start_initialization(self);
        }
    }

    /// `EndSession()`. Returns false if `client` had no session.
    pub fn end_session(&self, client: &Rc<dyn MidiManagerClient>) -> bool {
        report_usage(&self.histograms, Usage::SessionEnded);

        let mut state = self.state.borrow_mut();
        if !contains_client(&state.clients, client)
            && !contains_client(&state.pending_clients, client)
        {
            return false;
        }
        state.clients.retain(|entry| !same_client(entry, client));
        state
            .pending_clients
            .retain(|entry| !same_client(entry, client));
        true
    }

    /// `HasOpenSession()`: true while a client has or waits for a session.
    pub fn has_open_session(&self) -> bool {
        let state = self.state.borrow();
        !state.clients.is_empty() || !state.pending_clients.is_empty()
    }

    /// `DispatchSendMidiData()`: sends the data to an output port. It returns
    /// at once.
    ///
    /// # Panics
    ///
    /// Panics in the base class, see [`MidiBackend::dispatch_send_midi_data`].
    pub fn dispatch_send_midi_data(
        &self,
        client: &Rc<dyn MidiManagerClient>,
        port_index: u32,
        data: &[u8],
        timestamp: TimeTicks,
    ) {
        self.backend
            .dispatch_send_midi_data(self, client, port_index, data, timestamp);
    }

    /// `EndAllSessions()`: detaches and removes all clients.
    pub fn end_all_sessions(&self) {
        let (pending, clients) = {
            let state = self.state.borrow();
            (
                live_clients(&state.pending_clients),
                live_clients(&state.clients),
            )
        };
        for client in pending.iter().chain(clients.iter()) {
            client.detach();
        }
        let mut state = self.state.borrow_mut();
        state.pending_clients.clear();
        state.clients.clear();
    }

    /// `GetBackendName()`: the name of the platform, or `None`.
    pub fn get_backend_name(&self) -> Option<&'static str> {
        self.backend.backend_name()
    }

    /// `CompleteInitialization()`: called by the platform, once its
    /// initialization is done, with its result. The pending clients get
    /// `complete_start_session` with the result.
    ///
    /// # Panics
    ///
    /// Panics if the initialization was not started, as the C++ `DCHECK`
    /// does in debug builds.
    pub fn complete_initialization(&self, result: mojom::Result) {
        debug_assert_eq!(
            self.state.borrow().initialization_state,
            InitializationState::Started
        );
        report_usage(&self.histograms, Usage::Initialized);

        let (pending, inputs, outputs) = {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.clients.is_empty());
            state.initialization_state = InitializationState::Completed;
            state.result = result;
            (
                state.pending_clients.clone(),
                state.input_ports.clone(),
                state.output_ports.clone(),
            )
        };

        for entry in pending {
            let client = entry.upgrade();
            if let Some(client) = &client {
                if result == mojom::Result::Ok {
                    for info in &inputs {
                        client.add_input_port(info);
                    }
                    for info in &outputs {
                        client.add_output_port(info);
                    }
                }
            }
            self.state.borrow_mut().clients.push(entry);
            if let Some(client) = client {
                client.complete_start_session(result);
            }
        }
        self.state.borrow_mut().pending_clients.clear();
    }

    /// `AddInputPort()`: adds a port and tells the clients about it.
    pub fn add_input_port(&self, info: &PortInfo) {
        report_usage(&self.histograms, Usage::InputPortAdded);
        let clients = {
            let mut state = self.state.borrow_mut();
            state.input_ports.push(info.clone());
            live_clients(&state.clients)
        };
        for client in clients {
            client.add_input_port(info);
        }
    }

    /// `AddOutputPort()`: adds a port and tells the clients about it.
    pub fn add_output_port(&self, info: &PortInfo) {
        report_usage(&self.histograms, Usage::OutputPortAdded);
        let clients = {
            let mut state = self.state.borrow_mut();
            state.output_ports.push(info.clone());
            live_clients(&state.clients)
        };
        for client in clients {
            client.add_output_port(info);
        }
    }

    /// `SetInputPortState()`. `port_index` must be an index of a known port.
    /// The clients are told in any case.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `port_index` is not a known port, as the C++
    /// `DCHECK_LT` does.
    pub fn set_input_port_state(&self, port_index: u32, state: PortState) {
        let clients = {
            let mut s = self.state.borrow_mut();
            let index = port_index as usize;
            debug_assert!(index < s.input_ports.len());
            if let Some(port) = s.input_ports.get_mut(index) {
                port.state = state;
            }
            live_clients(&s.clients)
        };
        for client in clients {
            client.set_input_port_state(port_index, state);
        }
    }

    /// `SetOutputPortState()`, the same as [`Self::set_input_port_state`] for
    /// the output ports.
    pub fn set_output_port_state(&self, port_index: u32, state: PortState) {
        let clients = {
            let mut s = self.state.borrow_mut();
            let index = port_index as usize;
            debug_assert!(index < s.output_ports.len());
            if let Some(port) = s.output_ports.get_mut(index) {
                port.state = state;
            }
            live_clients(&s.clients)
        };
        for client in clients {
            client.set_output_port_state(port_index, state);
        }
    }

    /// `GetOutputPortState()`: the state of an output port, or `None` if
    /// `port_index` is not a known port. The C++ `DCHECK_LT` requires a known
    /// port, and the debug builds panic.
    pub fn get_output_port_state(&self, port_index: u32) -> Option<PortState> {
        let state = self.state.borrow();
        let index = port_index as usize;
        debug_assert!(index < state.output_ports.len());
        state.output_ports.get(index).map(|port| port.state)
    }

    /// `AccumulateMidiBytesSent()`: tells `client` that `n` bytes were sent,
    /// if the client still has a session. Marks that data was sent in any
    /// case.
    pub fn accumulate_midi_bytes_sent(&self, client: &Rc<dyn MidiManagerClient>, n: usize) {
        let has_session = {
            let mut state = self.state.borrow_mut();
            state.data_sent = true;
            contains_client(&state.clients, client)
        };
        if has_session {
            client.accumulate_midi_bytes_sent(n);
        }
    }

    /// `ReceiveMidiData()`: dispatches the data to all clients.
    pub fn receive_midi_data(&self, port_index: u32, data: &[u8], timestamp: TimeTicks) {
        let clients = {
            let mut state = self.state.borrow_mut();
            state.data_received = true;
            live_clients(&state.clients)
        };
        for client in clients {
            client.receive_midi_data(port_index, data, timestamp);
        }
    }

    /// `GetClientCountForTesting()`.
    pub fn get_client_count_for_testing(&self) -> usize {
        self.state.borrow().clients.len()
    }

    /// `GetPendingClientCountForTesting()`.
    pub fn get_pending_client_count_for_testing(&self) -> usize {
        self.state.borrow().pending_clients.len()
    }

    /// `service()`: the service of this manager, if it still exists.
    pub fn service(&self) -> Option<Rc<MidiService>> {
        self.service.upgrade()
    }
}

impl Drop for MidiManager {
    /// `~MidiManager()`: records the usage. The C++ destructor calls the base
    /// `GetBackendName()`, so no histogram is recorded under a platform name.
    fn drop(&mut self) {
        let state = self.state.get_mut();
        debug_assert!(state.pending_clients.is_empty() && state.clients.is_empty());

        if state.result == mojom::Result::InitializationError {
            report_usage(&self.histograms, Usage::ErrorObserved);
        }

        let usage = match (state.data_sent, state.data_received) {
            (true, true) => SendReceiveUsage::SentAndReceived,
            (true, false) => SendReceiveUsage::Sent,
            (false, true) => SendReceiveUsage::Received,
            (false, false) => SendReceiveUsage::NoUse,
        };
        self.histograms
            .record(SEND_RECEIVE_USAGE_HISTOGRAM, usage as i64);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::{Rc, Weak};

    use super::*;
    use crate::midi_service::{ManagerFactory, MidiService};

    /// A backend that records that the initialization started, and waits for
    /// `complete_initialization`. It accepts any number of sent messages.
    struct FakeBackend {
        initialized: Rc<Cell<bool>>,
    }

    impl MidiBackend for FakeBackend {
        fn start_initialization(&self, _manager: &MidiManager) {
            assert!(!self.initialized.get());
            self.initialized.set(true);
        }

        fn dispatch_send_midi_data(
            &self,
            _manager: &MidiManager,
            _client: &Rc<dyn MidiManagerClient>,
            _port_index: u32,
            _data: &[u8],
            _timestamp: TimeTicks,
        ) {
        }
    }

    #[derive(Default)]
    struct FakeFactoryState {
        manager: Option<Weak<MidiManager>>,
        initialized: Option<Rc<Cell<bool>>>,
    }

    /// Creates a [`FakeBackend`] manager, and keeps a weak pointer to it, as
    /// the C++ test factory does.
    struct FakeMidiManagerFactory {
        state: Rc<RefCell<FakeFactoryState>>,
    }

    impl ManagerFactory for FakeMidiManagerFactory {
        fn create(&self, service: &Rc<MidiService>) -> Rc<MidiManager> {
            let initialized = Rc::new(Cell::new(false));
            let manager = Rc::new(MidiManager::with_backend(
                service,
                Box::new(FakeBackend {
                    initialized: Rc::clone(&initialized),
                }),
            ));
            let mut state = self.state.borrow_mut();
            state.manager = Some(Rc::downgrade(&manager));
            state.initialized = Some(initialized);
            manager
        }
    }

    /// A client that records its start result and whether it was completed.
    /// `completed` plays the part of the `TestFuture` of the C++ test.
    struct FakeMidiManagerClient {
        result: Cell<mojom::Result>,
        completed: Rc<Cell<bool>>,
    }

    impl FakeMidiManagerClient {
        fn new(completed: Rc<Cell<bool>>) -> Rc<Self> {
            Rc::new(Self {
                result: Cell::new(mojom::Result::NotSupported),
                completed,
            })
        }

        fn result(&self) -> mojom::Result {
            self.result.get()
        }
    }

    impl MidiManagerClient for FakeMidiManagerClient {
        fn add_input_port(&self, _info: &PortInfo) {}
        fn add_output_port(&self, _info: &PortInfo) {}
        fn set_input_port_state(&self, _port_index: u32, _state: PortState) {}
        fn set_output_port_state(&self, _port_index: u32, _state: PortState) {}

        fn complete_start_session(&self, result: mojom::Result) {
            // The C++ callback can run only once.
            assert!(!self.completed.get());
            self.result.set(result);
            self.completed.set(true);
        }

        fn receive_midi_data(&self, _port_index: u32, _data: &[u8], _timestamp: TimeTicks) {}
        fn accumulate_midi_bytes_sent(&self, _size: usize) {}
        fn detach(&self) {}
    }

    fn as_dyn(client: &Rc<FakeMidiManagerClient>) -> Rc<dyn MidiManagerClient> {
        Rc::clone(client) as Rc<dyn MidiManagerClient>
    }

    struct Fixture {
        factory: Rc<RefCell<FakeFactoryState>>,
        service: Rc<MidiService>,
    }

    impl Fixture {
        fn new() -> Self {
            let state = Rc::new(RefCell::new(FakeFactoryState::default()));
            let factory = FakeMidiManagerFactory {
                state: Rc::clone(&state),
            };
            Self {
                factory: state,
                service: MidiService::new(Box::new(factory)),
            }
        }

        fn manager(&self) -> Option<Rc<MidiManager>> {
            self.factory
                .borrow()
                .manager
                .as_ref()
                .and_then(Weak::upgrade)
        }

        fn is_initialized(&self) -> bool {
            self.factory
                .borrow()
                .initialized
                .as_ref()
                .is_some_and(|initialized| initialized.get())
        }

        fn start_the_first_session(&self, client: &Rc<FakeMidiManagerClient>) {
            assert!(self.manager().is_none());
            self.service.start_session(&as_dyn(client));
            let manager = self.manager().expect("the manager exists");
            assert!(self.is_initialized());
            assert_eq!(0, manager.get_client_count_for_testing());
            assert_eq!(1, manager.get_pending_client_count_for_testing());
        }

        fn start_the_nth_session(&self, client: &Rc<FakeMidiManagerClient>, nth: usize) {
            assert_ne!(1, nth);
            let manager = self.manager().expect("the manager exists");
            assert!(self.is_initialized());
            assert_eq!(0, manager.get_client_count_for_testing());
            assert_eq!(nth - 1, manager.get_pending_client_count_for_testing());
            self.service.start_session(&as_dyn(client));
            assert_eq!(nth, manager.get_pending_client_count_for_testing());
        }

        fn start_session(&self, client: &Rc<FakeMidiManagerClient>) {
            self.service.start_session(&as_dyn(client));
        }

        fn end_session(&self, client: &Rc<FakeMidiManagerClient>, before: usize, after: usize) {
            {
                let manager = self.manager().expect("the manager exists");
                assert_eq!(before, manager.get_client_count_for_testing());
            }
            assert!(self.service.end_session(&as_dyn(client)));
            if after > 0 {
                let manager = self.manager().expect("the manager exists");
                assert_eq!(after, manager.get_client_count_for_testing());
            } else {
                assert!(self.manager().is_none());
            }
        }

        fn complete_initialization(&self, result: mojom::Result) -> bool {
            match self.manager() {
                None => false,
                Some(manager) => {
                    manager.complete_initialization(result);
                    true
                }
            }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.service.shutdown();
        }
    }

    #[test]
    fn start_and_end_session() {
        let fixture = Fixture::new();
        let completed = Rc::new(Cell::new(false));
        let client = FakeMidiManagerClient::new(Rc::clone(&completed));

        fixture.start_the_first_session(&client);
        assert!(fixture.complete_initialization(mojom::Result::Ok));
        assert!(completed.get());
        assert_eq!(mojom::Result::Ok, client.result());
        fixture.end_session(&client, 1, 0);
    }

    #[test]
    fn start_and_end_session_with_error() {
        let fixture = Fixture::new();
        let completed = Rc::new(Cell::new(false));
        let client = FakeMidiManagerClient::new(Rc::clone(&completed));

        fixture.start_the_first_session(&client);
        assert!(fixture.complete_initialization(mojom::Result::InitializationError));
        assert!(completed.get());
        assert_eq!(mojom::Result::InitializationError, client.result());
        fixture.end_session(&client, 1, 0);
    }

    #[test]
    fn start_multiple_sessions() {
        let fixture = Fixture::new();
        let completed1 = Rc::new(Cell::new(false));
        let client1 = FakeMidiManagerClient::new(Rc::clone(&completed1));
        let completed2 = Rc::new(Cell::new(false));
        let client2 = FakeMidiManagerClient::new(Rc::clone(&completed2));
        let completed3 = Rc::new(Cell::new(false));
        let client3 = FakeMidiManagerClient::new(Rc::clone(&completed3));

        fixture.start_the_first_session(&client1);
        fixture.start_the_nth_session(&client2, 2);
        fixture.start_the_nth_session(&client3, 3);
        assert!(fixture.complete_initialization(mojom::Result::Ok));
        assert!(completed1.get());
        assert_eq!(mojom::Result::Ok, client1.result());
        assert!(completed2.get());
        assert_eq!(mojom::Result::Ok, client2.result());
        assert!(completed3.get());
        assert_eq!(mojom::Result::Ok, client3.result());
        fixture.end_session(&client1, 3, 2);
        fixture.end_session(&client2, 2, 1);
        fixture.end_session(&client3, 1, 0);
    }

    #[test]
    fn too_many_pending_sessions() {
        let fixture = Fixture::new();
        let max = MidiManager::MAX_PENDING_CLIENT_COUNT;
        let completed: Vec<Rc<Cell<bool>>> = (0..max).map(|_| Rc::new(Cell::new(false))).collect();
        let clients: Vec<Rc<FakeMidiManagerClient>> = completed
            .iter()
            .map(|flag| FakeMidiManagerClient::new(Rc::clone(flag)))
            .collect();

        // Push as many client requests for starting a session as possible.
        fixture.start_the_first_session(&clients[0]);
        for (i, client) in clients.iter().enumerate().skip(1) {
            fixture.start_the_nth_session(client, i + 1);
        }
        assert!(fixture.manager().is_some());
        assert!(fixture.is_initialized());

        // The last client is rejected, because too many requests are pending.
        let additional = FakeMidiManagerClient::new(Rc::new(Cell::new(false)));
        fixture.start_session(&additional);
        assert_eq!(mojom::Result::InitializationError, additional.result());

        // The other clients did not get a result yet.
        for client in &clients {
            assert_eq!(mojom::Result::NotSupported, client.result());
        }

        // The result reaches every other client.
        assert!(fixture.complete_initialization(mojom::Result::Ok));
        for (client, flag) in clients.iter().zip(&completed) {
            assert!(flag.get());
            assert_eq!(mojom::Result::Ok, client.result());
        }

        // Close all successful sessions in FIFO order.
        let mut sessions = max;
        for client in &clients {
            fixture.end_session(client, sessions, sessions - 1);
            sessions -= 1;
        }
    }

    #[test]
    fn abort_session() {
        // A client that started a session can be destroyed while the
        // initialization is still running.
        let fixture = Fixture::new();
        let completed = Rc::new(Cell::new(false));
        let client = FakeMidiManagerClient::new(Rc::clone(&completed));

        fixture.start_the_first_session(&client);
        fixture.end_session(&client, 0, 0);
        drop(client);

        // The initialization must not call the destroyed client.
        assert!(!fixture.complete_initialization(mojom::Result::Ok));
        assert!(!completed.get());
    }

    #[test]
    fn reproduce_lifecycle_race() {
        let fixture = Fixture::new();
        let completed = Rc::new(Cell::new(false));
        let client = FakeMidiManagerClient::new(Rc::clone(&completed));

        // Start a session. This puts the client in the pending clients.
        fixture.start_session(&client);
        {
            let manager = fixture.manager().expect("the manager exists");
            assert_eq!(1, manager.get_pending_client_count_for_testing());
            assert_eq!(0, manager.get_client_count_for_testing());

            // The session is open while the initialization runs.
            assert!(manager.has_open_session());
        }

        // Ending the session removes the pending client, so the manager goes.
        assert!(fixture.service.end_session(&as_dyn(&client)));
        assert!(fixture.manager().is_none());
    }
}
