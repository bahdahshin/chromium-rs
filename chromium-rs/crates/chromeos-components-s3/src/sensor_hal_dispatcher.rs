// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/sensors/ash/sensor_hal_dispatcher.h` and `.cc`.
//!
//! The dispatcher receives the registrations of the sensor HAL server (the IIO
//! Service) and of the sensor clients, and connects each client with a channel
//! to the server. The interfaces of `chromeos/components/sensors/mojom` and the
//! Mojo Service Manager are traits here, since no crate has them. The name of
//! the IIO Sensor service is a parameter, because its constant
//! (`mojo_services::kIioSensor`) is in `cros_system_api`, which is not in the
//! source tree.
//!
//! The dispatcher is used on one thread, and its type is not `Send`.
//!
//! Difference from the C++: `LOG` calls are left out. The C++ `DCHECK`s are
//! `debug_assert!`s. The `RemoteSet` of the C++ class is a map here, so that
//! the clients can be called one by one.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::chromeos::ash::components::mojo_service_manager::mojom::mojo_service_manager::{
    ErrorOrServiceState, ServiceEvent, ServiceEvent_Type, ServiceObserver, ServiceState,
};

/// `mojom::SensorService`, served by the IIO Service. The dispatcher does not
/// call its methods, so the trait has none here.
pub trait SensorService {}

/// `mojom::SensorHalServer`: the server that creates the channels.
pub trait SensorHalServer {
    /// `CreateChannel`: serves `sensor_service_receiver` with a new service.
    fn create_channel(&self, sensor_service_receiver: PendingReceiver<dyn SensorService>);
}

/// `mojom::SensorHalClient`: a sensor client, which gets its channel.
pub trait SensorHalClient {
    /// `SetUpChannel`: the channel to the sensor service.
    fn set_up_channel(&self, sensor_service: PendingRemote<dyn SensorService>);
}

/// The calls that the dispatcher makes on the Mojo Service Manager. `Request`
/// takes the receiver of a pipe, which the generated `Handle` cannot carry, so
/// the call is a trait method here.
pub trait ServiceManagerProxy {
    /// `AddServiceObserver`.
    fn add_service_observer(&self, observer: PendingRemote<dyn ServiceObserver>);
    /// `Query`: `callback` gets the state of `service_name`.
    fn query(&self, service_name: &str, callback: Box<dyn FnOnce(ErrorOrServiceState)>);
    /// `Request`: the service `service_name` serves `receiver`, or the request
    /// times out after `timeout`.
    fn request(
        &self,
        service_name: &str,
        timeout: TimeDelta,
        receiver: PendingReceiver<dyn SensorService>,
    );
}

/// `ash::mojo_service_manager`: the connection to the Mojo Service Manager.
pub trait ServiceManagerConnection {
    /// `IsServiceManagerBound()`.
    fn is_service_manager_bound(&self) -> bool;
    /// `GetServiceManagerProxy()`: `None` when the connection is not bound.
    fn get_service_manager_proxy(&self) -> Option<Rc<dyn ServiceManagerProxy>>;
}

/// `kRequestSensorServiceTimeout`: `base::Seconds(1)`.
pub const REQUEST_SENSOR_SERVICE_TIMEOUT: TimeDelta = TimeDelta::from_secs(1);

thread_local! {
    /// `g_sensor_hal_dispatcher`: the global instance on this thread.
    static INSTANCE: RefCell<Option<Rc<SensorHalDispatcher>>> = const { RefCell::new(None) };
}

/// The clients of the dispatcher. Each has an id, which is given out in
/// increasing order, like `RemoteSetElementId`. The clients are called in the
/// order of their ids.
#[derive(Default)]
struct ClientSet {
    next_id: Cell<u64>,
    clients: RefCell<BTreeMap<u64, Rc<Remote<dyn SensorHalClient>>>>,
}

impl ClientSet {
    /// Gives the next id, which starts at 1 as in `RemoteSet`.
    fn take_next_id(&self) -> u64 {
        let id = self.next_id.get().wrapping_add(1);
        self.next_id.set(id);
        id
    }

    /// The clients, copied out so that no borrow is held while they are used.
    fn snapshot(&self) -> Vec<Rc<Remote<dyn SensorHalClient>>> {
        self.clients.borrow().values().cloned().collect()
    }
}

/// `SensorHalDispatcher`. Use it through [`SensorHalDispatcher::get_instance`].
pub struct SensorHalDispatcher {
    /// The dispatcher's own weak pointer. Callbacks and the receiver hold this,
    /// not a strong pointer, so that nothing keeps the dispatcher alive.
    weak_self: Weak<SensorHalDispatcher>,
    /// The sequence on which the pipes of the channels are served.
    queue: Rc<TaskQueue>,
    /// The Mojo Service Manager connection.
    connection: Rc<dyn ServiceManagerConnection>,
    /// The name of the IIO Sensor service in the Mojo Service Manager.
    iio_sensor_service_name: String,
    /// `sensor_hal_server_`.
    sensor_hal_server: RefCell<Option<Remote<dyn SensorHalServer>>>,
    /// `sensor_hal_clients_`.
    sensor_hal_clients: ClientSet,
    /// `receiver_`: the service observer, which is bound by
    /// `try_to_establish_mojo_channel_by_service_manager`.
    service_observer: RefCell<Option<Receiver<dyn ServiceObserver>>>,
    /// `iio_sensor_available_`.
    iio_sensor_available: Cell<bool>,
}

/// Serves the `ServiceObserver` calls for the dispatcher. It holds a weak
/// pointer, so that the dispatcher's receiver does not keep the dispatcher alive.
struct ServiceObserverTarget {
    dispatcher: Weak<SensorHalDispatcher>,
}

impl ServiceObserver for ServiceObserverTarget {
    fn on_service_event(&self, event: ServiceEvent) {
        if let Some(dispatcher) = self.dispatcher.upgrade() {
            dispatcher.on_service_event(event);
        }
    }
}

impl SensorHalDispatcher {
    /// `Initialize()`: creates the global instance. It does nothing if there
    /// already is one.
    pub fn initialize(
        queue: Rc<TaskQueue>,
        connection: Rc<dyn ServiceManagerConnection>,
        iio_sensor_service_name: String,
    ) {
        if INSTANCE.with(|instance| instance.borrow().is_some()) {
            // The C++ logs a warning here.
            return;
        }
        let dispatcher = Self::new(queue, connection, iio_sensor_service_name);
        INSTANCE.with(|instance| *instance.borrow_mut() = Some(dispatcher));
    }

    /// `Shutdown()`: destroys the global instance if there is one.
    pub fn shutdown() {
        let dispatcher = INSTANCE.with(|instance| instance.borrow_mut().take());
        drop(dispatcher);
    }

    /// `GetInstance()`: the global instance, or `None` before `initialize` or
    /// after `shutdown`.
    pub fn get_instance() -> Option<Rc<SensorHalDispatcher>> {
        INSTANCE.with(|instance| instance.borrow().clone())
    }

    fn new(
        queue: Rc<TaskQueue>,
        connection: Rc<dyn ServiceManagerConnection>,
        iio_sensor_service_name: String,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            queue,
            connection,
            iio_sensor_service_name,
            sensor_hal_server: RefCell::new(None),
            sensor_hal_clients: ClientSet::default(),
            service_observer: RefCell::new(None),
            iio_sensor_available: Cell::new(false),
        })
    }

    /// `RegisterServer`: binds the IIO Service's remote, and sets up the
    /// channels of the clients that registered before it.
    pub fn register_server(&self, remote: PendingRemote<dyn SensorHalServer>) {
        if self.iio_sensor_available.get() {
            // The C++ logs an error here: the server must not be used with the
            // Mojo Service Manager.
            return;
        }

        let remote = remote.bind();
        let weak = self.weak_self.clone();
        remote.set_disconnect_handler(move || {
            if let Some(dispatcher) = weak.upgrade() {
                dispatcher.on_sensor_hal_server_disconnect();
            }
        });
        let previous = self.sensor_hal_server.replace(Some(remote));
        drop(previous);

        // Set up the Mojo channels for the clients that registered before the
        // server did.
        for client in self.sensor_hal_clients.snapshot() {
            self.establish_mojo_channel(&client);
        }
    }

    /// `RegisterClient`: adds a client, and sets up its channel when a server
    /// or the IIO Service is available.
    pub fn register_client(&self, remote: PendingRemote<dyn SensorHalClient>) {
        let client = Rc::new(remote.bind());
        let id = self.sensor_hal_clients.take_next_id();
        let weak = self.weak_self.clone();
        client.set_disconnect_handler(move || {
            if let Some(dispatcher) = weak.upgrade() {
                dispatcher.on_sensor_hal_client_disconnect(id);
            }
        });

        if self.iio_sensor_available.get() || self.sensor_hal_server.borrow().is_some() {
            self.establish_mojo_channel(&client);
        }

        self.sensor_hal_clients
            .clients
            .borrow_mut()
            .insert(id, client);
    }

    /// `TryToEstablishMojoChannelByServiceManager`: observes the Mojo Service
    /// Manager, and queries the state of the IIO Sensor service. Call it once,
    /// after the connection is bound.
    pub fn try_to_establish_mojo_channel_by_service_manager(&self) {
        debug_assert!(self.connection.is_service_manager_bound());
        debug_assert!(self.service_observer.borrow().is_none());

        let Some(proxy) = self.connection.get_service_manager_proxy() else {
            debug_assert!(false, "the Mojo Service Manager connection is not bound");
            return;
        };

        let (observer_remote, observer_receiver) = pipe::<dyn ServiceObserver>(&self.queue);
        let target: Rc<dyn ServiceObserver> = Rc::new(ServiceObserverTarget {
            dispatcher: self.weak_self.clone(),
        });
        let receiver = observer_receiver.bind(target);
        let previous = self.service_observer.replace(Some(receiver));
        drop(previous);
        proxy.add_service_observer(observer_remote);

        let weak = self.weak_self.clone();
        proxy.query(
            &self.iio_sensor_service_name,
            Box::new(move |result| {
                if let Some(dispatcher) = weak.upgrade() {
                    dispatcher.query_callback(result);
                }
            }),
        );
    }

    /// `OnServiceEvent`: reacts to the registration of the IIO Sensor service.
    pub fn on_service_event(&self, event: ServiceEvent) {
        if event.service_name != self.iio_sensor_service_name {
            return;
        }

        match event.r#type {
            ServiceEvent_Type::kRegistered => self.on_iio_sensor_service_registered(),
            ServiceEvent_Type::kUnRegistered => self.iio_sensor_available.set(false),
            // `kDefaultValue` in the C++: the value is not supported, and the
            // C++ logs a warning.
            ServiceEvent_Type::kUnknown => {}
        }
    }

    /// `QueryCallback`: the state of the IIO Sensor service, from the query.
    fn query_callback(&self, result: ErrorOrServiceState) {
        match result {
            ErrorOrServiceState::State(state) => match state {
                // The IIO Service is already registered.
                ServiceState::RegisteredState(_) => self.on_iio_sensor_service_registered(),
                // The IIO Service has not registered yet. The dispatcher waits
                // for its registration, so that the clients are told when it is
                // truly available.
                ServiceState::UnregisteredState(_) => self.iio_sensor_available.set(false),
                // `kDefaultType`: the C++ logs an error.
                ServiceState::DefaultType(_) => {}
            },
            // The C++ logs the error code and the message.
            ErrorOrServiceState::Error(_) => {}
            // `kDefaultType`: the C++ logs an error.
            ErrorOrServiceState::DefaultType(_) => {}
        }
    }

    /// `OnIioSensorServiceRegistered`: sets up the channels of all clients.
    fn on_iio_sensor_service_registered(&self) {
        if self.iio_sensor_available.get() {
            return;
        }

        debug_assert!(self.sensor_hal_server.borrow().is_none());
        self.iio_sensor_available.set(true);
        for client in self.sensor_hal_clients.snapshot() {
            self.establish_mojo_channel(&client);
        }
    }

    /// `EstablishMojoChannel`: gives `client` a channel to the sensor service,
    /// which is the IIO Service when it is available and the server otherwise.
    fn establish_mojo_channel(&self, client: &Remote<dyn SensorHalClient>) {
        debug_assert!(self.iio_sensor_available.get() || self.sensor_hal_server.borrow().is_some());

        let (service_remote, service_receiver) = pipe::<dyn SensorService>(&self.queue);
        if self.iio_sensor_available.get() {
            debug_assert!(self.connection.is_service_manager_bound());
            if let Some(proxy) = self.connection.get_service_manager_proxy() {
                proxy.request(
                    &self.iio_sensor_service_name,
                    REQUEST_SENSOR_SERVICE_TIMEOUT,
                    service_receiver,
                );
            } else {
                debug_assert!(false, "the Mojo Service Manager connection is not bound");
            }
        } else if let Some(server) = self.sensor_hal_server.borrow().as_ref() {
            server.call(move |server| server.create_channel(service_receiver));
        }
        client.call(move |client| client.set_up_channel(service_remote));
    }

    /// The disconnect handler of the server: the server is released.
    fn on_sensor_hal_server_disconnect(&self) {
        // The C++ logs an error: the server connection was lost.
        let server = self.sensor_hal_server.replace(None);
        drop(server);
    }

    /// The disconnect handler of a client: the client is removed from the set,
    /// as `RemoteSet` does before it calls its handler.
    fn on_sensor_hal_client_disconnect(&self, id: u64) {
        // The C++ logs the id of the lost client.
        let client = self.sensor_hal_clients.clients.borrow_mut().remove(&id);
        drop(client);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::ReceiverSet;

    /// `FakeSensorService`: the receivers of a sensor service.
    #[derive(Default)]
    struct FakeSensorService {
        receivers: ReceiverSet<dyn SensorService>,
    }

    /// The target that serves the receivers of a [`FakeSensorService`]. It has
    /// no state, so the receiver set does not hold a cycle.
    struct SensorServiceTarget;

    impl SensorService for SensorServiceTarget {}

    impl FakeSensorService {
        fn add_receiver(&self, receiver: PendingReceiver<dyn SensorService>) {
            self.receivers.add(Rc::new(SensorServiceTarget), receiver);
        }

        fn clear_receivers(&self) {
            self.receivers.clear();
        }

        fn has_receivers(&self) -> bool {
            !self.receivers.is_empty()
        }
    }

    /// Serves the `SensorHalServer` calls of a [`FakeSensorHalServer`].
    struct ServerTarget {
        sensor_service: Rc<FakeSensorService>,
    }

    impl SensorHalServer for ServerTarget {
        fn create_channel(&self, sensor_service_receiver: PendingReceiver<dyn SensorService>) {
            self.sensor_service.add_receiver(sensor_service_receiver);
        }
    }

    /// `FakeSensorHalServer`. Its receiver is kept in a shared cell, which the
    /// disconnect handler reaches through a weak pointer.
    struct FakeSensorHalServer {
        sensor_service: Rc<FakeSensorService>,
        receiver: Rc<RefCell<Option<Receiver<dyn SensorHalServer>>>>,
    }

    impl FakeSensorHalServer {
        fn new() -> Self {
            Self {
                sensor_service: Rc::new(FakeSensorService::default()),
                receiver: Rc::default(),
            }
        }

        /// `PassRemote()`: binds the receiver, and returns the remote end.
        fn pass_remote(&self, queue: &TaskQueue) -> PendingRemote<dyn SensorHalServer> {
            let (remote, pending_receiver) = pipe::<dyn SensorHalServer>(queue);
            let target: Rc<dyn SensorHalServer> = Rc::new(ServerTarget {
                sensor_service: self.sensor_service.clone(),
            });
            let receiver = pending_receiver.bind(target);
            let weak = Rc::downgrade(&self.receiver);
            receiver.set_disconnect_handler(move || {
                if let Some(cell) = weak.upgrade() {
                    let previous = cell.replace(None);
                    drop(previous);
                }
            });
            let previous = self.receiver.replace(Some(receiver));
            drop(previous);
            remote
        }

        fn sensor_service(&self) -> Rc<FakeSensorService> {
            self.sensor_service.clone()
        }
    }

    /// The state that a [`FakeSensorHalClient`] keeps.
    #[derive(Default)]
    struct ClientState {
        sensor_service: RefCell<Option<PendingRemote<dyn SensorService>>>,
    }

    /// Serves the `SensorHalClient` calls of a [`FakeSensorHalClient`].
    struct ClientTarget {
        state: Rc<ClientState>,
    }

    impl SensorHalClient for ClientTarget {
        fn set_up_channel(&self, sensor_service: PendingRemote<dyn SensorService>) {
            debug_assert!(self.state.sensor_service.borrow().is_none());
            let previous = self.state.sensor_service.replace(Some(sensor_service));
            drop(previous);
        }
    }

    /// `FakeSensorHalClient`.
    struct FakeSensorHalClient {
        state: Rc<ClientState>,
        receiver: RefCell<Option<Receiver<dyn SensorHalClient>>>,
    }

    impl FakeSensorHalClient {
        fn new() -> Self {
            Self {
                state: Rc::default(),
                receiver: RefCell::default(),
            }
        }

        /// `PassRemote()`: binds the receiver, and returns the remote end.
        fn pass_remote(&self, queue: &TaskQueue) -> PendingRemote<dyn SensorHalClient> {
            let (remote, pending_receiver) = pipe::<dyn SensorHalClient>(queue);
            let target: Rc<dyn SensorHalClient> = Rc::new(ClientTarget {
                state: self.state.clone(),
            });
            let previous = self.receiver.replace(Some(pending_receiver.bind(target)));
            drop(previous);
            remote
        }

        /// `SensorServiceIsValid()`.
        fn sensor_service_is_valid(&self) -> bool {
            self.state.sensor_service.borrow().is_some()
        }

        /// `ResetSensorService()`.
        fn reset_sensor_service(&self) {
            let previous = self.state.sensor_service.replace(None);
            drop(previous);
        }
    }

    /// A connection that is never bound: the tests use the server only.
    struct UnboundConnection;

    impl ServiceManagerConnection for UnboundConnection {
        fn is_service_manager_bound(&self) -> bool {
            false
        }

        fn get_service_manager_proxy(&self) -> Option<Rc<dyn ServiceManagerProxy>> {
            None
        }
    }

    /// `SetUp()`: initializes the dispatcher, and returns the task queue.
    fn set_up() -> Rc<TaskQueue> {
        let queue = Rc::new(TaskQueue::default());
        SensorHalDispatcher::initialize(
            queue.clone(),
            Rc::new(UnboundConnection),
            "IioSensor".to_string(),
        );
        assert!(SensorHalDispatcher::get_instance().is_some());
        queue
    }

    /// `TearDown()`: shuts the dispatcher down.
    fn tear_down() {
        SensorHalDispatcher::shutdown();
        assert!(SensorHalDispatcher::get_instance().is_none());
    }

    fn dispatcher() -> Rc<SensorHalDispatcher> {
        SensorHalDispatcher::get_instance().expect("the dispatcher is initialized")
    }

    // Test that the SensorHalDispatcher correctly re-establishes a Mojo channel
    // for the client when the server crashes.
    #[test]
    fn server_connection_error() {
        let queue = set_up();

        // First verify that the SensorHalDispatcher establishes a Mojo channel
        // between the server and the client.
        let mut fake_server = FakeSensorHalServer::new();
        let fake_client = FakeSensorHalClient::new();

        dispatcher().register_server(fake_server.pass_remote(&queue));
        dispatcher().register_client(fake_client.pass_remote(&queue));

        // Wait until the server and client get the established Mojo channel.
        queue.run_until_idle();

        assert!(fake_server.sensor_service().has_receivers());
        assert!(fake_client.sensor_service_is_valid());

        // Re-create a new server to simulate a server crash.
        fake_server = FakeSensorHalServer::new();
        fake_client.reset_sensor_service();

        // Wait until the dispatcher resets the server and client remotes.
        queue.run_until_idle();

        dispatcher().register_server(fake_server.pass_remote(&queue));

        // Make sure we re-create the Mojo channel from the new server to the same
        // client.
        queue.run_until_idle();

        assert!(fake_server.sensor_service().has_receivers());
        assert!(fake_client.sensor_service_is_valid());

        tear_down();
    }

    // Test that the SensorHalDispatcher correctly re-establishes a Mojo channel
    // for the client when the client reconnects after crash.
    #[test]
    fn client_connection_error() {
        let queue = set_up();

        // First verify that the SensorHalDispatcher establishes a Mojo channel
        // between the server and the client.
        let fake_server = FakeSensorHalServer::new();
        let mut fake_client = FakeSensorHalClient::new();

        dispatcher().register_server(fake_server.pass_remote(&queue));
        dispatcher().register_client(fake_client.pass_remote(&queue));

        // Wait until the server and client get the established Mojo channel.
        queue.run_until_idle();

        assert!(fake_server.sensor_service().has_receivers());
        assert!(fake_client.sensor_service_is_valid());

        // Re-create a new client to simulate a client crash.
        fake_client = FakeSensorHalClient::new();
        fake_server.sensor_service().clear_receivers();

        dispatcher().register_client(fake_client.pass_remote(&queue));

        // Make sure we re-create the Mojo channel from the same server to the new
        // client.
        queue.run_until_idle();

        assert!(fake_server.sensor_service().has_receivers());
        assert!(fake_client.sensor_service_is_valid());

        tear_down();
    }

    #[test]
    fn initialize_twice_keeps_the_first_instance() {
        let queue = set_up();
        let first = dispatcher();
        SensorHalDispatcher::initialize(
            queue.clone(),
            Rc::new(UnboundConnection),
            "IioSensor".to_string(),
        );
        assert!(Rc::ptr_eq(&first, &dispatcher()));
        drop(first);
        tear_down();
    }
}
