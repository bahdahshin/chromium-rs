// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/network_connection_tracker.h` and
//! `services/network/public/cpp/network_connection_tracker.cc`.
//!
//! The tracker subscribes to the connection changes of the
//! `NetworkChangeManager`, and tells its observers of them. It is used from
//! other threads, which need the connection type at once, so the part that is
//! shared between threads is [`NetworkConnectionTrackerState`], which is
//! `Send` and `Sync`. The mojo receiver stays on the thread of the tracker.
//!
//! The thread-crossing parts are traits, as in the C++:
//!
//! - [`SequencedTaskRunner`] is `base::SequencedTaskRunner`. It is `Send` and
//!   `Sync`, so that a callback can be posted from any thread.
//! - The callbacks of [`NetworkConnectionTracker::get_connection_type`] and the
//!   observers are `Send`. A callback that is not run on the calling thread is
//!   posted to the runner of the caller, as the C++ does.
//!
//! The C++ `GetCurrentDefault()` of the task runners is passed in by the caller.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, Receiver};
use chromium_mojom::services::network::public::mojom::network_change_manager::{
    ConnectionType as MojoConnectionType, NetworkChangeManager, NetworkChangeManagerClient,
};
use net_base_s5::network_change_notifier::ConnectionType;

/// `base::SequencedTaskRunner`, for the calls that cross threads.
pub trait SequencedTaskRunner: Send + Sync {
    /// `RunsTasksInCurrentSequence()`.
    fn runs_tasks_in_current_sequence(&self) -> bool;

    /// `PostTask`. The task runs later, on the sequence of the runner.
    fn post_task(&self, task: Box<dyn FnOnce() + Send>);
}

/// `NetworkConnectionTracker::ConnectionTypeCallback`.
pub type ConnectionTypeCallback = Box<dyn FnOnce(ConnectionType) + Send>;

/// `NetworkConnectionTrackerGetter`: returns the tracker, or `None` if there is
/// none. The C++ returns a pointer to a tracker that another owner keeps. In
/// Rust the getter returns the thread-safe part of the tracker, which has the
/// same calls for the connection type and the observers.
pub type NetworkConnectionTrackerGetter =
    Arc<dyn Fn() -> Option<Arc<NetworkConnectionTrackerState>> + Send + Sync>;

/// `NetworkConnectionTrackerAsyncGetter`: gives the tracker to the callback,
/// once it is available. As with [`NetworkConnectionTrackerGetter`], the
/// callback gets the thread-safe part of the tracker.
pub type NetworkConnectionTrackerAsyncGetter =
    Arc<dyn Fn(Box<dyn FnOnce(Option<Arc<NetworkConnectionTrackerState>>) + Send>) + Send + Sync>;

/// `NetworkConnectionTracker::BindingCallback`: binds the
/// `NetworkChangeManager` that the tracker should use.
pub type BindingCallback = Rc<dyn Fn(PendingReceiver<dyn NetworkChangeManager>)>;

/// `NetworkConnectionTracker::NetworkConnectionObserver`. The observer is called
/// on the sequence it was added on.
pub trait NetworkConnectionObserver: Send + Sync {
    /// `OnConnectionChanged`. Called when the network changes.
    fn on_connection_changed(&self, connection_type: ConnectionType);
}

/// `kConnectionTypeInvalid`: the connection type is not known yet.
const CONNECTION_TYPE_INVALID: i32 = -1;

/// Every connection type, in the order of their values.
const ALL_CONNECTION_TYPES: [ConnectionType; 9] = [
    ConnectionType::Unknown,
    ConnectionType::Ethernet,
    ConnectionType::Wifi,
    ConnectionType::Cellular2G,
    ConnectionType::Cellular3G,
    ConnectionType::Cellular4G,
    ConnectionType::None,
    ConnectionType::Bluetooth,
    ConnectionType::Cellular5G,
];

/// `NetworkConnectionTracker::IsConnectionCellular`.
fn is_cellular(connection_type: ConnectionType) -> bool {
    match connection_type {
        ConnectionType::Cellular2G
        | ConnectionType::Cellular3G
        | ConnectionType::Cellular4G
        | ConnectionType::Cellular5G => true,
        ConnectionType::Unknown
        | ConnectionType::Ethernet
        | ConnectionType::Wifi
        | ConnectionType::None
        | ConnectionType::Bluetooth => false,
    }
}

/// The connection type of a mojom value. Each value has one counterpart.
fn from_mojom(connection_type: MojoConnectionType) -> ConnectionType {
    match connection_type {
        MojoConnectionType::CONNECTION_UNKNOWN => ConnectionType::Unknown,
        MojoConnectionType::CONNECTION_ETHERNET => ConnectionType::Ethernet,
        MojoConnectionType::CONNECTION_WIFI => ConnectionType::Wifi,
        MojoConnectionType::CONNECTION_2G => ConnectionType::Cellular2G,
        MojoConnectionType::CONNECTION_3G => ConnectionType::Cellular3G,
        MojoConnectionType::CONNECTION_4G => ConnectionType::Cellular4G,
        MojoConnectionType::CONNECTION_NONE => ConnectionType::None,
        MojoConnectionType::CONNECTION_BLUETOOTH => ConnectionType::Bluetooth,
        MojoConnectionType::CONNECTION_5G => ConnectionType::Cellular5G,
    }
}

/// The value that the connection type has in the shared atomic.
fn to_stored(connection_type: ConnectionType) -> i32 {
    connection_type as i32
}

/// The connection type that a stored value stands for. `None` for the
/// invalid value, or for a value that no connection type has.
fn from_stored(value: i32) -> Option<ConnectionType> {
    ALL_CONNECTION_TYPES
        .iter()
        .copied()
        .find(|connection_type| to_stored(*connection_type) == value)
}

/// One observer, and the sequence that it is called on.
struct ObserverEntry {
    observer: Arc<dyn NetworkConnectionObserver>,
    runner: Arc<dyn SequencedTaskRunner>,
}

/// `base::ObserverListThreadSafe` with `ObserverListPolicy::EXISTING_ONLY`.
/// A notification goes to the observers that are registered when it is made.
/// An observer that is removed after that is not called.
#[derive(Default)]
struct ObserverList {
    entries: Mutex<Vec<ObserverEntry>>,
}

impl ObserverList {
    fn lock(&self) -> MutexGuard<'_, Vec<ObserverEntry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add(
        &self,
        observer: Arc<dyn NetworkConnectionObserver>,
        runner: Arc<dyn SequencedTaskRunner>,
    ) {
        self.lock().push(ObserverEntry { observer, runner });
    }

    /// Returns false if the observer was not registered.
    fn remove(&self, observer: &Arc<dyn NetworkConnectionObserver>) -> bool {
        let mut entries = self.lock();
        let Some(index) = entries
            .iter()
            .position(|entry| Arc::ptr_eq(&entry.observer, observer))
        else {
            return false;
        };
        entries.remove(index);
        true
    }

    fn is_registered(&self, observer: &Arc<dyn NetworkConnectionObserver>) -> bool {
        self.lock()
            .iter()
            .any(|entry| Arc::ptr_eq(&entry.observer, observer))
    }

    fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    /// `Notify(&NetworkConnectionObserver::OnConnectionChanged, type)`. Every
    /// observer gets a task on its own runner, even one on the current
    /// sequence: `ObserverListThreadSafe` never notifies synchronously.
    fn notify(self: &Arc<Self>, connection_type: ConnectionType) {
        let snapshot: Vec<(
            Arc<dyn NetworkConnectionObserver>,
            Arc<dyn SequencedTaskRunner>,
        )> = self
            .lock()
            .iter()
            .map(|entry| (Arc::clone(&entry.observer), Arc::clone(&entry.runner)))
            .collect();
        for (observer, runner) in snapshot {
            let list = Arc::clone(self);
            runner.post_task(Box::new(move || {
                if list.is_registered(&observer) {
                    observer.on_connection_changed(connection_type);
                }
            }));
        }
    }
}

/// The part of the tracker that is shared between threads.
///
/// `GetConnectionType` and `IsOffline` may be called from any thread. The
/// other calls are made on the sequence of the tracker.
pub struct NetworkConnectionTrackerState {
    /// `task_runner_`: the sequence that the tracker lives on.
    task_runner: Arc<dyn SequencedTaskRunner>,
    /// `connection_type_`: the connection type as an `i32`, or -1 until it is
    /// known.
    connection_type: AtomicI32,
    /// `connection_type_callbacks_`: the callers that are waiting for it.
    connection_type_callbacks: Mutex<VecDeque<ConnectionTypeCallback>>,
    /// `network_change_observer_list_`.
    network_change_observer_list: Arc<ObserverList>,
    /// `leaky_network_change_observer_list_`.
    leaky_network_change_observer_list: Arc<ObserverList>,
}

impl NetworkConnectionTrackerState {
    /// The constructor, for a tracker on the sequence of `task_runner`.
    pub fn new(task_runner: Arc<dyn SequencedTaskRunner>) -> Self {
        Self {
            task_runner,
            connection_type: AtomicI32::new(CONNECTION_TYPE_INVALID),
            connection_type_callbacks: Mutex::new(VecDeque::new()),
            network_change_observer_list: Arc::new(ObserverList::default()),
            leaky_network_change_observer_list: Arc::new(ObserverList::default()),
        }
    }

    fn lock_callbacks(&self) -> MutexGuard<'_, VecDeque<ConnectionTypeCallback>> {
        self.connection_type_callbacks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn stored_connection_type(&self) -> Option<ConnectionType> {
        from_stored(self.connection_type.load(Ordering::Relaxed))
    }

    /// `GetConnectionType`. If the connection type is known, it is written to
    /// `connection_type` and the result is true, and `callback` is not called.
    /// Otherwise the result is false, `connection_type` is not changed, and
    /// `callback` runs once the type is known, on the sequence of
    /// `caller_runner`.
    pub fn get_connection_type(
        &self,
        connection_type: &mut ConnectionType,
        callback: ConnectionTypeCallback,
        caller_runner: Arc<dyn SequencedTaskRunner>,
    ) -> bool {
        // The type is usually known, so the lock is not taken.
        if let Some(known) = self.stored_connection_type() {
            *connection_type = known;
            return true;
        }

        let mut callbacks = self.lock_callbacks();
        // Check again, since the type may have arrived while the lock was taken.
        if let Some(known) = self.stored_connection_type() {
            *connection_type = known;
            return true;
        }

        if self.task_runner.runs_tasks_in_current_sequence() {
            callbacks.push_back(callback);
        } else {
            // The callback runs on the sequence of the caller.
            callbacks.push_back(Box::new(move |known| {
                caller_runner.post_task(Box::new(move || callback(known)));
            }));
        }
        false
    }

    /// `IsOffline`: true if the network is offline or its type is not known.
    pub fn is_offline(&self) -> bool {
        match self.stored_connection_type() {
            Some(known) => known == ConnectionType::None,
            None => true,
        }
    }

    /// `IsConnectionCellular`: true for 2G, 3G, 4G and 5G. False for
    /// `Unknown`, so the answer depends on the connection type that is known.
    pub fn is_connection_cellular(connection_type: ConnectionType) -> bool {
        is_cellular(connection_type)
    }

    /// `AddNetworkConnectionObserver`. The observer is called on the sequence
    /// of `runner`, which is the one of the caller.
    pub fn add_network_connection_observer(
        &self,
        observer: Arc<dyn NetworkConnectionObserver>,
        runner: Arc<dyn SequencedTaskRunner>,
    ) {
        self.network_change_observer_list.add(observer, runner);
    }

    /// `AddLeakyNetworkConnectionObserver`. The observer is never removed.
    pub fn add_leaky_network_connection_observer(
        &self,
        observer: Arc<dyn NetworkConnectionObserver>,
        runner: Arc<dyn SequencedTaskRunner>,
    ) {
        self.leaky_network_change_observer_list
            .add(observer, runner);
    }

    /// `RemoveNetworkConnectionObserver`. Returns false if the observer was
    /// not registered.
    pub fn remove_network_connection_observer(
        &self,
        observer: &Arc<dyn NetworkConnectionObserver>,
    ) -> bool {
        self.network_change_observer_list.remove(observer)
    }

    /// `OnInitialConnectionType`: the type is known. The callers that wait for
    /// it are called, in the order they waited.
    pub fn on_initial_connection_type(&self, connection_type: ConnectionType) {
        let mut callbacks = self.lock_callbacks();
        self.connection_type
            .store(to_stored(connection_type), Ordering::Relaxed);
        while let Some(callback) = callbacks.pop_front() {
            callback(connection_type);
        }
    }

    /// `OnNetworkChanged`: the type changed, and the observers are told.
    pub fn on_network_changed(&self, connection_type: ConnectionType) {
        self.connection_type
            .store(to_stored(connection_type), Ordering::Relaxed);
        self.network_change_observer_list.notify(connection_type);
        self.leaky_network_change_observer_list
            .notify(connection_type);
    }

    /// `HandleNetworkServicePipeBroken`, in part: the type is not known again
    /// until the new manager sends it.
    fn reset_connection_type(&self) {
        self.connection_type
            .store(CONNECTION_TYPE_INVALID, Ordering::Relaxed);
    }

    /// Whether the non-leaky observers are all gone. Checked when the tracker
    /// is dropped.
    fn has_no_observers(&self) -> bool {
        self.network_change_observer_list.is_empty()
    }
}

/// `NetworkChangeManagerClient`: the receiver of the connection changes, which
/// the tracker's state gets.
struct ClientEndpoint {
    state: Arc<NetworkConnectionTrackerState>,
}

impl NetworkChangeManagerClient for ClientEndpoint {
    fn on_initial_connection_type(&self, connection_type: MojoConnectionType) {
        self.state
            .on_initial_connection_type(from_mojom(connection_type));
    }

    fn on_network_changed(&self, connection_type: MojoConnectionType) {
        self.state.on_network_changed(from_mojom(connection_type));
    }
}

/// The part of the tracker that lives on its sequence.
struct Local {
    state: Arc<NetworkConnectionTrackerState>,
    /// `bind_receiver_callback_`.
    bind_receiver_callback: Option<BindingCallback>,
    queue: TaskQueue,
    /// `receiver_`. Unbound if there is no network service.
    receiver: RefCell<Option<Receiver<dyn NetworkChangeManagerClient>>>,
}

/// `network::NetworkConnectionTracker`: the connection type of the network, and
/// its observers.
pub struct NetworkConnectionTracker {
    local: Rc<Local>,
}

impl NetworkConnectionTracker {
    /// The constructor. `bind_receiver_callback` binds the receiver of the
    /// `NetworkChangeManager` that the tracker uses. `queue` is the task queue
    /// of the calling thread, and `task_runner` its sequence.
    pub fn new(
        bind_receiver_callback: BindingCallback,
        queue: TaskQueue,
        task_runner: Arc<dyn SequencedTaskRunner>,
    ) -> Self {
        let local = Rc::new(Local {
            state: Arc::new(NetworkConnectionTrackerState::new(task_runner)),
            bind_receiver_callback: Some(bind_receiver_callback),
            queue,
            receiver: RefCell::new(None),
        });
        initialize(&local);
        debug_assert!(local.receiver.borrow().is_some());
        Self { local }
    }

    /// The protected constructor of the C++ that tests use: no network service
    /// is set up, and the connection type is given by the caller.
    pub fn new_unbound(queue: TaskQueue, task_runner: Arc<dyn SequencedTaskRunner>) -> Self {
        Self {
            local: Rc::new(Local {
                state: Arc::new(NetworkConnectionTrackerState::new(task_runner)),
                bind_receiver_callback: None,
                queue,
                receiver: RefCell::new(None),
            }),
        }
    }

    /// The part of the tracker that other threads may use.
    pub fn state(&self) -> Arc<NetworkConnectionTrackerState> {
        Arc::clone(&self.local.state)
    }

    /// `OnInitialConnectionType`, called by the mojo client, or directly by a test.
    pub fn on_initial_connection_type(&self, connection_type: ConnectionType) {
        self.local.state.on_initial_connection_type(connection_type);
    }

    /// `OnNetworkChanged`, called by the mojo client, or directly by a test.
    pub fn on_network_changed(&self, connection_type: ConnectionType) {
        self.local.state.on_network_changed(connection_type);
    }

    /// Whether the receiver of the `NetworkChangeManager` is bound.
    pub fn is_receiver_bound(&self) -> bool {
        self.local.receiver.borrow().is_some()
    }
}

impl Drop for NetworkConnectionTracker {
    /// `~NetworkConnectionTracker`. The non-leaky observers must have been
    /// removed.
    fn drop(&mut self) {
        debug_assert!(self.local.state.has_no_observers());
    }
}

/// `Initialize`: asks the network service for its `NetworkChangeManager`, and
/// asks it for the notifications.
fn initialize(local: &Rc<Local>) {
    let (manager_pending, manager_receiver) = pipe::<dyn NetworkChangeManager>(&local.queue);
    let manager_remote = manager_pending.bind();
    if let Some(bind_receiver_callback) = &local.bind_receiver_callback {
        bind_receiver_callback(manager_receiver);
    }

    let (client_pending, client_receiver) = pipe::<dyn NetworkChangeManagerClient>(&local.queue);
    let target: Rc<dyn NetworkChangeManagerClient> = Rc::new(ClientEndpoint {
        state: Arc::clone(&local.state),
    });
    let receiver = client_receiver.bind(target);
    let weak_local = Rc::downgrade(local);
    receiver.set_disconnect_handler(move || {
        if let Some(local) = weak_local.upgrade() {
            handle_network_service_pipe_broken(&local);
        }
    });
    *local.receiver.borrow_mut() = Some(receiver);

    manager_remote.call(move |manager| manager.request_notifications(client_pending));
}

/// `HandleNetworkServicePipeBroken`: the network service restarted. The old
/// receiver is dropped, the type is not known until the new one sends it, and
/// the manager is asked again.
fn handle_network_service_pipe_broken(local: &Rc<Local>) {
    let old_receiver = local.receiver.borrow_mut().take();
    drop(old_receiver);
    local.state.reset_connection_type();
    initialize(local);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::PendingRemote;
    use chromium_mojom::services::network::public::mojom::network_change_manager::{
        ConnectionCost, ConnectionSubtype, IPAddressChangeType,
    };
    use chromium_mojom::services::network::public::mojom::network_interface_change_listener::NetworkInterfaceChangeListener;
    use std::cell::Cell;
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc;
    use std::thread::{self, ThreadId};
    use std::time::Duration;

    /// A task runner for the test thread. Its tasks run when the test pumps.
    struct TestRunner {
        thread: ThreadId,
        tasks: Mutex<Vec<Box<dyn FnOnce() + Send>>>,
    }

    impl TestRunner {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                thread: thread::current().id(),
                tasks: Mutex::new(Vec::new()),
            })
        }

        fn run_posted(&self) -> usize {
            let tasks = std::mem::take(&mut *self.tasks.lock().unwrap());
            let count = tasks.len();
            for task in tasks {
                task();
            }
            count
        }
    }

    impl SequencedTaskRunner for TestRunner {
        fn runs_tasks_in_current_sequence(&self) -> bool {
            thread::current().id() == self.thread
        }

        fn post_task(&self, task: Box<dyn FnOnce() + Send>) {
            self.tasks.lock().unwrap().push(task);
        }
    }

    /// Runs the mojo calls and the posted tasks until neither is left.
    fn pump(queue: &TaskQueue, runner: &TestRunner) {
        loop {
            queue.run_until_idle();
            if runner.run_posted() == 0 && queue.pending_count() == 0 {
                return;
            }
        }
    }

    fn to_mojom(connection_type: ConnectionType) -> MojoConnectionType {
        match connection_type {
            ConnectionType::Unknown => MojoConnectionType::CONNECTION_UNKNOWN,
            ConnectionType::Ethernet => MojoConnectionType::CONNECTION_ETHERNET,
            ConnectionType::Wifi => MojoConnectionType::CONNECTION_WIFI,
            ConnectionType::Cellular2G => MojoConnectionType::CONNECTION_2G,
            ConnectionType::Cellular3G => MojoConnectionType::CONNECTION_3G,
            ConnectionType::Cellular4G => MojoConnectionType::CONNECTION_4G,
            ConnectionType::None => MojoConnectionType::CONNECTION_NONE,
            ConnectionType::Bluetooth => MojoConnectionType::CONNECTION_BLUETOOTH,
            ConnectionType::Cellular5G => MojoConnectionType::CONNECTION_5G,
        }
    }

    /// The `NetworkChangeManager` of the test. It stands for the manager of the
    /// network service: on request it sends the connection type of the mock
    /// notifier, and it sends each change to its clients.
    struct FakeManager {
        /// The connection type of the mock network change notifier.
        mock_type: Rc<Cell<ConnectionType>>,
        clients: RefCell<Vec<chromium_mojom::bindings::Remote<dyn NetworkChangeManagerClient>>>,
    }

    impl FakeManager {
        /// Sends `connection_type` to every client.
        fn broadcast(&self, connection_type: MojoConnectionType) {
            for client in self.clients.borrow().iter() {
                client.call(move |client| client.on_network_changed(connection_type));
            }
        }
    }

    impl NetworkChangeManager for FakeManager {
        fn request_notifications(
            &self,
            client_remote: PendingRemote<dyn NetworkChangeManagerClient>,
        ) {
            let remote = client_remote.bind();
            let initial = to_mojom(self.mock_type.get());
            remote.call(move |client| client.on_initial_connection_type(initial));
            self.clients.borrow_mut().push(remote);
        }

        fn on_network_changed(
            &self,
            _dns_changed: bool,
            _ip_address_change_type: IPAddressChangeType,
            _connection_type_changed: bool,
            new_connection_type: MojoConnectionType,
            _connection_subtype_changed: bool,
            _new_connection_subtype: ConnectionSubtype,
            _new_connection_cost: Option<ConnectionCost>,
        ) {
            self.broadcast(new_connection_type);
        }

        fn bind_network_interface_change_listener(
            &self,
            notifier: PendingReceiver<dyn NetworkInterfaceChangeListener>,
        ) {
            // The tracker does not use the listener, so it is dropped.
            drop(notifier);
        }
    }

    /// The test fixture: the mock notifier, the manager, and the tracker.
    struct Env {
        queue: TaskQueue,
        runner: Arc<TestRunner>,
        manager: Rc<FakeManager>,
        /// The receivers that the manager was bound with. They are kept, as the
        /// network service keeps them.
        kept_receivers: Rc<RefCell<Vec<Receiver<dyn NetworkChangeManager>>>>,
        tracker: Option<NetworkConnectionTracker>,
    }

    impl Env {
        fn new(mock_type: ConnectionType) -> Self {
            Self {
                queue: TaskQueue::default(),
                runner: TestRunner::new(),
                manager: Rc::new(FakeManager {
                    mock_type: Rc::new(Cell::new(mock_type)),
                    clients: RefCell::new(Vec::new()),
                }),
                kept_receivers: Rc::new(RefCell::new(Vec::new())),
                tracker: None,
            }
        }

        /// `Initialize()`: starts the tracker, which asks for the notifications.
        fn initialize(&mut self) {
            let manager = Rc::clone(&self.manager);
            let kept = Rc::clone(&self.kept_receivers);
            let bind: BindingCallback =
                Rc::new(move |receiver: PendingReceiver<dyn NetworkChangeManager>| {
                    let target: Rc<dyn NetworkChangeManager> =
                        Rc::clone(&manager) as Rc<dyn NetworkChangeManager>;
                    kept.borrow_mut().push(receiver.bind(target));
                });
            self.tracker = Some(NetworkConnectionTracker::new(
                bind,
                self.queue.clone(),
                Arc::clone(&self.runner) as Arc<dyn SequencedTaskRunner>,
            ));
        }

        fn tracker(&self) -> &NetworkConnectionTracker {
            match self.tracker.as_ref() {
                Some(tracker) => tracker,
                None => panic!("the tracker is initialized"),
            }
        }

        /// `SimulateConnectionTypeChange`. The manager's client is registered
        /// when its request is handled, so the pending calls run first.
        fn simulate_change(&self, connection_type: ConnectionType) {
            pump(&self.queue, &self.runner);
            self.manager.broadcast(to_mojom(connection_type));
        }

        fn runner_as_trait(&self) -> Arc<dyn SequencedTaskRunner> {
            Arc::clone(&self.runner) as Arc<dyn SequencedTaskRunner>
        }
    }

    /// The observer of the test, with the state that it records.
    struct ObserverState {
        count: AtomicUsize,
        connection_type: Mutex<ConnectionType>,
    }

    impl ObserverState {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                count: AtomicUsize::new(0),
                connection_type: Mutex::new(ConnectionType::Unknown),
            })
        }
    }

    /// `TestNetworkConnectionObserver`. It checks that the synchronous read of
    /// the connection type agrees with the notification.
    struct TestObserver {
        state: Arc<ObserverState>,
        tracker_state: Arc<NetworkConnectionTrackerState>,
        runner: Arc<dyn SequencedTaskRunner>,
    }

    impl NetworkConnectionObserver for TestObserver {
        fn on_connection_changed(&self, connection_type: ConnectionType) {
            // `EXPECT_EQ(type, GetConnectionTypeSync())`.
            let mut synchronous = ConnectionType::Unknown;
            let known = self.tracker_state.get_connection_type(
                &mut synchronous,
                Box::new(|_| {}),
                Arc::clone(&self.runner),
            );
            assert!(known, "the type is known during a notification");
            assert_eq!(synchronous, connection_type);
            self.state.count.fetch_add(1, Ordering::SeqCst);
            *self.state.connection_type.lock().unwrap() = connection_type;
        }
    }

    /// An observer that is added to the tracker, and removed when it is dropped.
    struct ObserverHandle {
        tracker_state: Arc<NetworkConnectionTrackerState>,
        observer: Arc<dyn NetworkConnectionObserver>,
        state: Arc<ObserverState>,
    }

    impl ObserverHandle {
        fn new(env: &Env) -> Self {
            let state = ObserverState::new();
            let tracker_state = env.tracker().state();
            let observer: Arc<dyn NetworkConnectionObserver> = Arc::new(TestObserver {
                state: Arc::clone(&state),
                tracker_state: Arc::clone(&tracker_state),
                runner: env.runner_as_trait(),
            });
            tracker_state
                .add_network_connection_observer(Arc::clone(&observer), env.runner_as_trait());
            Self {
                tracker_state,
                observer,
                state,
            }
        }

        fn connection_type(&self) -> ConnectionType {
            *self.state.connection_type.lock().unwrap()
        }

        fn count(&self) -> usize {
            self.state.count.load(Ordering::SeqCst)
        }
    }

    impl Drop for ObserverHandle {
        /// `~TestNetworkConnectionObserver`: removes the observer.
        fn drop(&mut self) {
            assert!(self
                .tracker_state
                .remove_network_connection_observer(&self.observer));
        }
    }

    /// A helper that calls `GetConnectionType`, as the C++ `ConnectionTypeGetter`.
    struct Getter {
        state: Arc<NetworkConnectionTrackerState>,
        runner: Arc<dyn SequencedTaskRunner>,
        connection_type: ConnectionType,
        result: Arc<Mutex<Option<ConnectionType>>>,
    }

    impl Getter {
        fn new(env: &Env) -> Self {
            Self {
                state: env.tracker().state(),
                runner: env.runner_as_trait(),
                connection_type: ConnectionType::Unknown,
                result: Arc::new(Mutex::new(None)),
            }
        }

        /// `GetConnectionType()`. Returns the result of the synchronous call.
        fn get_connection_type(&mut self) -> bool {
            let result = Arc::clone(&self.result);
            self.state.get_connection_type(
                &mut self.connection_type,
                Box::new(move |connection_type| {
                    *result.lock().unwrap() = Some(connection_type);
                }),
                Arc::clone(&self.runner),
            )
        }

        /// `WaitForConnectionType`: after the pump, the callback has written the type.
        fn wait_for_connection_type(&mut self, expected: ConnectionType) {
            let known = *self.result.lock().unwrap();
            assert_eq!(known, Some(expected));
            if let Some(known) = known {
                self.connection_type = known;
            }
        }
    }

    /// A task runner for a thread of its own, whose tasks run on that thread.
    type Task = Box<dyn FnOnce() + Send>;

    struct ThreadRunner {
        thread: ThreadId,
        sender: mpsc::Sender<Task>,
    }

    impl SequencedTaskRunner for ThreadRunner {
        fn runs_tasks_in_current_sequence(&self) -> bool {
            thread::current().id() == self.thread
        }

        fn post_task(&self, task: Task) {
            // The thread runs until the sender is dropped.
            drop(self.sender.send(task));
        }
    }

    /// Starts a thread that runs the tasks posted to it, and returns its runner
    /// and the join handle.
    fn start_thread_runner() -> (Arc<ThreadRunner>, thread::JoinHandle<()>) {
        let (sender, receiver) = mpsc::channel::<Task>();
        let (id_sender, id_receiver) = mpsc::channel();
        let handle = thread::spawn(move || {
            let _ = id_sender.send(thread::current().id());
            for task in receiver {
                task();
            }
        });
        let thread = id_receiver.recv().expect("the thread reports its ID");
        (Arc::new(ThreadRunner { thread, sender }), handle)
    }

    #[test]
    fn observer_notified() {
        let mut env = Env::new(ConnectionType::Unknown);
        env.initialize();
        let observer = ObserverHandle::new(&env);
        assert_eq!(observer.connection_type(), ConnectionType::Unknown);

        env.simulate_change(ConnectionType::Cellular3G);
        pump(&env.queue, &env.runner);
        assert_eq!(observer.connection_type(), ConnectionType::Cellular3G);
        assert_eq!(observer.count(), 1);
    }

    #[test]
    fn observer_is_not_notified_synchronously() {
        // ObserverListThreadSafe posts every notification, also to the current
        // sequence, so the observer has not run until the task is pumped.
        let mut env = Env::new(ConnectionType::Unknown);
        env.initialize();
        let observer = ObserverHandle::new(&env);

        env.simulate_change(ConnectionType::Cellular3G);
        assert_eq!(observer.count(), 0);
        assert_eq!(observer.connection_type(), ConnectionType::Unknown);

        pump(&env.queue, &env.runner);
        assert_eq!(observer.count(), 1);
        assert_eq!(observer.connection_type(), ConnectionType::Cellular3G);
    }

    #[test]
    fn unregistered_observer_not_notified() {
        let mut env = Env::new(ConnectionType::Unknown);
        env.initialize();
        let observer1 = ObserverHandle::new(&env);
        let observer2 = ObserverHandle::new(&env);

        env.simulate_change(ConnectionType::Wifi);
        pump(&env.queue, &env.runner);
        assert_eq!(observer2.connection_type(), ConnectionType::Wifi);
        assert_eq!(observer1.connection_type(), ConnectionType::Wifi);

        drop(observer2);

        env.simulate_change(ConnectionType::Cellular2G);
        pump(&env.queue, &env.runner);
        assert_eq!(observer1.connection_type(), ConnectionType::Cellular2G);
        assert_eq!(observer1.count(), 2);
    }

    #[test]
    fn leaky_observers_can_leak() {
        let mut env = Env::new(ConnectionType::Unknown);
        env.initialize();
        let state = ObserverState::new();
        let observer: Arc<dyn NetworkConnectionObserver> = Arc::new(TestObserver {
            state: Arc::clone(&state),
            tracker_state: env.tracker().state(),
            runner: env.runner_as_trait(),
        });
        env.tracker()
            .state()
            .add_leaky_network_connection_observer(observer, env.runner_as_trait());

        env.simulate_change(ConnectionType::Cellular3G);
        pump(&env.queue, &env.runner);
        assert_eq!(
            *state.connection_type.lock().unwrap(),
            ConnectionType::Cellular3G
        );
        // The leaky observer is never unregistered, and the tracker is dropped
        // with it still registered.
    }

    #[test]
    fn get_connection_type() {
        let mut env = Env::new(ConnectionType::Cellular3G);
        env.initialize();
        let mut getter1 = Getter::new(&env);
        let mut getter2 = Getter::new(&env);
        // Both finish asynchronously, since the network service is not set up
        // yet: nothing has been pumped.
        assert!(!getter1.get_connection_type());
        assert!(!getter2.get_connection_type());
        pump(&env.queue, &env.runner);
        getter1.wait_for_connection_type(ConnectionType::Cellular3G);
        getter2.wait_for_connection_type(ConnectionType::Cellular3G);

        let mut getter3 = Getter::new(&env);
        // This one finishes synchronously.
        assert!(getter3.get_connection_type());
        assert_eq!(getter3.connection_type, ConnectionType::Cellular3G);
    }

    #[test]
    fn get_connection_type_waits_until_the_type_arrives() {
        // A call made before the type is known waits for it, and its callback
        // runs when the tracker is told the type.
        let queue = TaskQueue::default();
        let runner = TestRunner::new();
        let tracker = NetworkConnectionTracker::new_unbound(
            queue.clone(),
            Arc::clone(&runner) as Arc<dyn SequencedTaskRunner>,
        );
        let state = tracker.state();
        let mut first = ConnectionType::Cellular2G;
        let result = Arc::new(Mutex::new(None));
        let result_for_callback = Arc::clone(&result);
        assert!(!state.get_connection_type(
            &mut first,
            Box::new(move |t| *result_for_callback.lock().unwrap() = Some(t)),
            Arc::clone(&runner) as Arc<dyn SequencedTaskRunner>,
        ));
        assert_eq!(first, ConnectionType::Cellular2G);
        tracker.on_initial_connection_type(ConnectionType::Cellular3G);
        assert_eq!(*result.lock().unwrap(), Some(ConnectionType::Cellular3G));
    }

    #[test]
    fn get_connection_type_unavailable() {
        // The manager is never bound: its receiver is kept, and the calls wait.
        let queue = TaskQueue::default();
        let runner = TestRunner::new();
        let kept: Rc<RefCell<Vec<PendingReceiver<dyn NetworkChangeManager>>>> =
            Rc::new(RefCell::new(Vec::new()));
        let kept_for_binding = Rc::clone(&kept);
        let bind: BindingCallback = Rc::new(move |receiver| {
            kept_for_binding.borrow_mut().push(receiver);
        });
        let tracker = NetworkConnectionTracker::new(
            bind,
            queue.clone(),
            Arc::clone(&runner) as Arc<dyn SequencedTaskRunner>,
        );
        pump(&queue, &runner);
        let mut connection_type = ConnectionType::Cellular3G;
        let known = tracker.state().get_connection_type(
            &mut connection_type,
            Box::new(|_| {}),
            Arc::clone(&runner) as Arc<dyn SequencedTaskRunner>,
        );
        assert!(!known);
        assert_eq!(connection_type, ConnectionType::Cellular3G);
        assert!(tracker.is_receiver_bound());
        assert_eq!(kept.borrow().len(), 1);
    }

    #[test]
    fn get_connection_type_on_different_thread() {
        let mut env = Env::new(ConnectionType::Unknown);
        env.initialize();
        // Flushes the initial notification, and forces the tracker to use the
        // asynchronous path of `GetConnectionType`.
        pump(&env.queue, &env.runner);
        env.tracker()
            .state()
            .connection_type
            .store(-1, Ordering::Relaxed);

        let (getter_runner, join) = start_thread_runner();
        let state = env.tracker().state();
        let (sync_sender, sync_receiver) = mpsc::channel();
        let (result_sender, result_receiver) = mpsc::channel::<(ThreadId, ConnectionType)>();
        let state_for_thread = Arc::clone(&state);
        let caller: Arc<dyn SequencedTaskRunner> =
            Arc::clone(&getter_runner) as Arc<dyn SequencedTaskRunner>;
        getter_runner.post_task(Box::new(move || {
            let mut connection_type = ConnectionType::Unknown;
            let callback_sender = result_sender.clone();
            let known = state_for_thread.get_connection_type(
                &mut connection_type,
                Box::new(move |connection_type| {
                    let _ = callback_sender.send((thread::current().id(), connection_type));
                }),
                caller,
            );
            let _ = sync_sender.send(known);
        }));
        assert!(!sync_receiver
            .recv_timeout(Duration::from_secs(10))
            .expect("the getter thread answers"));

        // The type arrives on the test thread. The callback is posted to the
        // getter thread, which runs it.
        env.tracker()
            .on_initial_connection_type(ConnectionType::Cellular3G);
        let (callback_thread, connection_type) = result_receiver
            .recv_timeout(Duration::from_secs(10))
            .expect("the callback runs on the getter thread");
        assert_eq!(connection_type, ConnectionType::Cellular3G);
        assert_eq!(callback_thread, getter_runner.thread);

        drop(getter_runner);
        join.join().expect("the getter thread does not panic");
    }
}
