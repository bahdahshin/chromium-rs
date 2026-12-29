// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_service_manager/utility_process_bridge.{h,cc}`.
//!
//! The C++ bridge is a process-wide singleton that finds the service manager
//! through `GetServiceManagerProxy()`. Here the caller creates the bridge with
//! the proxy remote, and passes the bridge to [`establish_utility_process_bridge`].
//!
//! The service names of `chromeos::mojo_services` come from
//! `third_party/cros_system_api/mojo/service_constants.h`, which is not in the
//! source tree. They are passed in as [`ServiceNames`]. Only
//! `video_capture.mojom.VideoCaptureService` is a literal of the C++ file.
//!
//! `mojo::ReportBadMessage` is not in the Mojo stand-in. The bridge reports the
//! message to the handler it was given, and closes the receiver, which is what
//! the C++ does to the pipe.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{self, Handle, PendingReceiver, PendingRemote, Remote, ReceiverSet};
use chromium_mojom::chromeos::ash::components::mojo_service_manager::mojom::mojo_service_manager::{
    ErrorOrServiceState, ServiceEvent, ServiceManager, ServiceObserver, ServiceProvider,
};

/// `kVideoCaptureService`: the name of the utility service of video capture.
pub const VIDEO_CAPTURE_SERVICE: &str = "video_capture.mojom.VideoCaptureService";

/// The `chromeos::mojo_services` names that the lists use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceNames {
    /// `kVideoCaptureDeviceInfoMonitor`: may be registered.
    pub video_capture_device_info_monitor: String,
    /// `kCrosCameraService`: may be requested and queried.
    pub cros_camera_service: String,
    /// `kCrosDocumentScanner`: may be requested and queried.
    pub cros_document_scanner: String,
    /// `kCrosSystemEventMonitor`: may be requested and queried.
    pub cros_system_event_monitor: String,
}

/// The `(utility service name, mojo service name)` pairs.
type UtilityAndServiceName = (String, String);

/// Forwards service events to an observer of a utility process, but drops the
/// events of services that the utility process may not request.
struct ServiceObserverFilter {
    utility_service_name: String,
    observer: Remote<dyn ServiceObserver>,
    allowed_request_services: Rc<BTreeSet<UtilityAndServiceName>>,
}

impl ServiceObserverFilter {
    /// `ServiceObserverFilter(utility_service_name, observer)`.
    fn new(
        utility_service_name: String,
        observer: PendingRemote<dyn ServiceObserver>,
        allowed_request_services: Rc<BTreeSet<UtilityAndServiceName>>,
    ) -> Self {
        Self {
            utility_service_name,
            observer: observer.bind(),
            allowed_request_services,
        }
    }

    /// `set_disconnect_handler`: runs `handler` when the utility process closes
    /// its observer.
    fn set_disconnect_handler(&self, handler: impl FnOnce() + 'static) {
        self.observer.set_disconnect_handler(handler);
    }
}

impl ServiceObserver for ServiceObserverFilter {
    /// `OnServiceEvent`.
    fn on_service_event(&self, event: ServiceEvent) {
        let allowed = self.allowed_request_services.contains(&(
            self.utility_service_name.clone(),
            event.service_name.clone(),
        ));
        if allowed {
            self.observer
                .call(move |observer| observer.on_service_event(event));
        }
    }
}

/// The bridge's end of one utility process connection. Its context is the
/// service name of the utility process, as `receivers_.current_context()`.
struct UtilityEndpoint {
    bridge: Weak<UtilityProcessBridge>,
    utility_service_name: String,
    receiver_id: Cell<u64>,
}

impl UtilityEndpoint {
    /// `ReportBadMessage`: reports the message, and closes this connection.
    fn report_bad_message(&self, bridge: &UtilityProcessBridge, message: String) {
        (bridge.bad_message_handler)(message);
        bridge.receivers.remove(self.receiver_id.get());
    }
}

impl ServiceManager for UtilityEndpoint {
    /// `Register`: only the services of the allow list.
    fn register(&self, service_name: String, service_provider: PendingRemote<dyn ServiceProvider>) {
        let Some(bridge) = self.bridge.upgrade() else {
            return;
        };
        if !bridge
            .allowed_register_services
            .contains(&(self.utility_service_name.clone(), service_name.clone()))
        {
            let message = format!(
                "{} is not allowed to register {}",
                self.utility_service_name, service_name
            );
            self.report_bad_message(&bridge, message);
            return;
        }
        bridge
            .proxy
            .call(move |proxy| proxy.register(service_name, service_provider));
    }

    /// `Request`: only the services of the request allow list.
    fn request(&self, service_name: String, timeout: Option<TimeDelta>, receiver: Handle) {
        let Some(bridge) = self.bridge.upgrade() else {
            return;
        };
        if !bridge
            .allowed_request_services
            .contains(&(self.utility_service_name.clone(), service_name.clone()))
        {
            let message = format!(
                "{} is not allowed to request {}",
                self.utility_service_name, service_name
            );
            self.report_bad_message(&bridge, message);
            return;
        }
        bridge
            .proxy
            .call(move |proxy| proxy.request(service_name, timeout, receiver));
    }

    /// `Query`: only the services of the request allow list.
    fn query(&self, service_name: String, callback: Box<dyn FnOnce(ErrorOrServiceState)>) {
        let Some(bridge) = self.bridge.upgrade() else {
            return;
        };
        if !bridge
            .allowed_request_services
            .contains(&(self.utility_service_name.clone(), service_name.clone()))
        {
            let message = format!(
                "{} is not allowed to query {}",
                self.utility_service_name, service_name
            );
            self.report_bad_message(&bridge, message);
            return;
        }
        bridge
            .proxy
            .call(move |proxy| proxy.query(service_name, callback));
    }

    /// `AddServiceObserver`. The service manager gets a filter instead of the
    /// observer, so it does not send the events of all services to it.
    fn add_service_observer(&self, observer: PendingRemote<dyn ServiceObserver>) {
        let Some(bridge) = self.bridge.upgrade() else {
            return;
        };
        let filter = Rc::new(ServiceObserverFilter::new(
            self.utility_service_name.clone(),
            observer,
            Rc::clone(&bridge.allowed_request_services),
        ));
        let (filter_remote, filter_receiver) = bindings::pipe::<dyn ServiceObserver>(&bridge.queue);
        let filter_id = bridge.observer_filters.add(
            Rc::clone(&filter) as Rc<dyn ServiceObserver>,
            filter_receiver,
        );
        // Remove the filter when the utility process closes its observer. The
        // bridge is held weakly, so the handler does not form a cycle.
        let weak_bridge = Rc::downgrade(&bridge);
        filter.set_disconnect_handler(move || {
            if let Some(bridge) = weak_bridge.upgrade() {
                bridge.remove_observer_filter(filter_id);
            }
        });
        bridge
            .proxy
            .call(move |proxy| proxy.add_service_observer(filter_remote));
    }
}

/// `UtilityProcessBridge`: forwards the calls of utility processes to the
/// service manager, and only for the services of the allow lists.
pub struct UtilityProcessBridge {
    queue: TaskQueue,
    /// `GetServiceManagerProxy()`.
    proxy: Remote<dyn ServiceManager>,
    /// The bad-message handler: it gets the message of `ReportBadMessage`.
    bad_message_handler: Box<dyn Fn(String)>,
    allowed_register_services: BTreeSet<UtilityAndServiceName>,
    allowed_request_services: Rc<BTreeSet<UtilityAndServiceName>>,
    /// The services that a utility process may use, `allowed_services_`.
    allowed_services: BTreeSet<String>,
    receivers: ReceiverSet<dyn ServiceManager>,
    /// Filters between the service manager and the observers of utility
    /// processes. A filter is removed when either side closes.
    observer_filters: Rc<ReceiverSet<dyn ServiceObserver>>,
}

impl UtilityProcessBridge {
    /// Creates the bridge. `proxy` is the connection to the service manager and
    /// `queue` runs the calls. `bad_message_handler` gets the reason of each bad
    /// message.
    pub fn new(
        queue: TaskQueue,
        proxy: Remote<dyn ServiceManager>,
        names: &ServiceNames,
        bad_message_handler: Box<dyn Fn(String)>,
    ) -> Rc<Self> {
        let video_capture = VIDEO_CAPTURE_SERVICE.to_string();
        let allowed_register_services = BTreeSet::from([(
            video_capture.clone(),
            names.video_capture_device_info_monitor.clone(),
        )]);
        let allowed_request_services = Rc::new(BTreeSet::from([
            (video_capture.clone(), names.cros_camera_service.clone()),
            (video_capture.clone(), names.cros_document_scanner.clone()),
            (
                video_capture.clone(),
                names.cros_system_event_monitor.clone(),
            ),
        ]));
        Rc::new(Self {
            queue,
            proxy,
            bad_message_handler,
            allowed_register_services,
            allowed_request_services,
            allowed_services: BTreeSet::from([video_capture]),
            receivers: ReceiverSet::default(),
            observer_filters: Rc::new(ReceiverSet::default()),
        })
    }

    /// `RemoveObserverFilter(filter_id)`.
    fn remove_observer_filter(&self, filter_id: u64) {
        self.observer_filters.remove(filter_id);
    }

    /// `BindReceiver(utility_service_name, pending_receiver)`.
    ///
    /// # Panics
    ///
    /// C++ `CHECK`s that the utility service is in the list of services.
    pub fn bind_receiver(
        self: &Rc<Self>,
        utility_service_name: &str,
        pending_receiver: PendingReceiver<dyn ServiceManager>,
    ) {
        assert!(
            self.allowed_services.contains(utility_service_name),
            "utility service {utility_service_name} is not allowed"
        );
        let endpoint = Rc::new(UtilityEndpoint {
            bridge: Rc::downgrade(self),
            utility_service_name: utility_service_name.to_string(),
            receiver_id: Cell::new(0),
        });
        let id = self.receivers.add(
            Rc::clone(&endpoint) as Rc<dyn ServiceManager>,
            pending_receiver,
        );
        endpoint.receiver_id.set(id);
    }
}

thread_local! {
    /// The bridge of `UtilityProcessBridge::GetInstance()`. The C++ instance is
    /// process-wide. Here it is one per thread, because the bridge holds `Rc`s.
    static INSTANCE: RefCell<Option<Rc<UtilityProcessBridge>>> = const { RefCell::new(None) };
}

impl UtilityProcessBridge {
    /// `GetInstance()`: the bridge of this thread. The first call makes it with
    /// `make`, which takes the place of the C++ `GetServiceManagerProxy()`
    /// lookup. Later calls return that bridge and do not call `make`.
    pub fn get_instance(make: impl FnOnce() -> Rc<Self>) -> Rc<Self> {
        let existing = INSTANCE.with(|cell| cell.borrow().clone());
        if let Some(bridge) = existing {
            return bridge;
        }
        let created = make();
        INSTANCE.with(|cell| *cell.borrow_mut() = Some(Rc::clone(&created)));
        created
    }
}

/// `EstablishUtilityProcessBridge(utility_service_name, pending_receiver)`:
/// binds `pending_receiver` to `bridge`.
pub fn establish_utility_process_bridge(
    bridge: &Rc<UtilityProcessBridge>,
    utility_service_name: &str,
    pending_receiver: PendingReceiver<dyn ServiceManager>,
) {
    bridge.bind_receiver(utility_service_name, pending_receiver);
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{self, Handle, Receiver, Remote};
    use chromium_mojom::chromeos::ash::components::mojo_service_manager::mojom::mojo_service_manager::{
        Error, ErrorCode, ErrorOrServiceState, ProcessIdentity, RegisteredServiceState,
        ServiceEvent, ServiceEvent_Type, ServiceManager, ServiceObserver, ServiceProvider,
        ServiceState,
    };

    use super::{
        establish_utility_process_bridge, ServiceNames, UtilityProcessBridge, VIDEO_CAPTURE_SERVICE,
    };

    const MONITOR: &str = "test.VideoCaptureDeviceInfoMonitor";
    const CAMERA: &str = "test.CrosCameraService";
    const SCANNER: &str = "test.CrosDocumentScanner";
    const EVENT_MONITOR: &str = "test.CrosSystemEventMonitor";
    const HEALTHD: &str = "test.CrosHealthdProbe";
    const ARC_BRIDGE: &str = "test.ChromiumArcBridgeHost";
    const HAL_DISPATCHER: &str = "test.CrosCameraHalDispatcher";
    const JPEG: &str = "test.CrosJpegAccelerator";

    fn names() -> ServiceNames {
        ServiceNames {
            video_capture_device_info_monitor: MONITOR.to_string(),
            cros_camera_service: CAMERA.to_string(),
            cros_document_scanner: SCANNER.to_string(),
            cros_system_event_monitor: EVENT_MONITOR.to_string(),
        }
    }

    /// `FakeServiceProvider`: records the pipes that are requested from it.
    #[derive(Default)]
    struct FakeServiceProvider {
        requests: RefCell<Vec<Handle>>,
    }

    impl ServiceProvider for FakeServiceProvider {
        fn request(&self, _client_identity: ProcessIdentity, receiver: Handle) {
            self.requests.borrow_mut().push(receiver);
        }
    }

    /// `FakeServiceObserver`: records the events it gets.
    #[derive(Default)]
    struct FakeServiceObserver {
        events: RefCell<Vec<ServiceEvent>>,
    }

    impl ServiceObserver for FakeServiceObserver {
        fn on_service_event(&self, event: ServiceEvent) {
            self.events.borrow_mut().push(event);
        }
    }

    /// The state of the fake service manager: its services and its observers.
    #[derive(Default)]
    struct FakeState {
        providers: RefCell<BTreeMap<String, Remote<dyn ServiceProvider>>>,
        observers: RefCell<Vec<Remote<dyn ServiceObserver>>>,
    }

    impl FakeState {
        fn emit(&self, service_name: &str, event_type: ServiceEvent_Type) {
            let observers: Vec<Remote<dyn ServiceObserver>> =
                std::mem::take(&mut *self.observers.borrow_mut());
            for observer in &observers {
                let event = ServiceEvent {
                    r#type: event_type,
                    service_name: service_name.to_string(),
                    dispatcher: ProcessIdentity::default(),
                };
                observer.call(move |observer| observer.on_service_event(event));
            }
            self.observers.borrow_mut().extend(observers);
        }
    }

    /// `FakeMojoServiceManager`: it keeps the services and the observers.
    struct FakeServiceManager {
        state: Rc<FakeState>,
    }

    impl ServiceManager for FakeServiceManager {
        fn register(
            &self,
            service_name: String,
            service_provider: bindings::PendingRemote<dyn ServiceProvider>,
        ) {
            let provider = service_provider.bind();
            let weak = Rc::downgrade(&self.state);
            let name = service_name.clone();
            // When the provider goes away, the service is unregistered.
            provider.set_disconnect_handler(move || {
                if let Some(state) = weak.upgrade() {
                    state.providers.borrow_mut().remove(&name);
                    state.emit(&name, ServiceEvent_Type::kUnRegistered);
                }
            });
            self.state
                .providers
                .borrow_mut()
                .insert(service_name.clone(), provider);
            self.state
                .emit(&service_name, ServiceEvent_Type::kRegistered);
        }

        fn request(
            &self,
            service_name: String,
            _timeout: Option<chromium_base::time::TimeDelta>,
            receiver: Handle,
        ) {
            let providers = self.state.providers.borrow();
            if let Some(provider) = providers.get(&service_name) {
                provider
                    .call(move |provider| provider.request(ProcessIdentity::default(), receiver));
            }
        }

        fn query(&self, service_name: String, callback: Box<dyn FnOnce(ErrorOrServiceState)>) {
            if self.state.providers.borrow().contains_key(&service_name) {
                callback(ErrorOrServiceState::State(ServiceState::RegisteredState(
                    RegisteredServiceState::default(),
                )));
            } else {
                callback(ErrorOrServiceState::Error(Error {
                    code: ErrorCode::kServiceNotFound,
                    message: format!("{service_name} is not registered"),
                }));
            }
        }

        fn add_service_observer(&self, observer: bindings::PendingRemote<dyn ServiceObserver>) {
            self.state.observers.borrow_mut().push(observer.bind());
        }
    }

    /// The test fixture. `direct` is a connection to the fake service manager
    /// without the bridge, as `GetServiceManagerProxy()` is in the C++ test.
    struct Fixture {
        queue: TaskQueue,
        state: Rc<FakeState>,
        direct: Remote<dyn ServiceManager>,
        bridge: Rc<UtilityProcessBridge>,
        bad_messages: Rc<RefCell<Vec<String>>>,
        // The receivers of the fake service manager, kept open for the test.
        _service_receivers: Vec<Receiver<dyn ServiceManager>>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let state = Rc::new(FakeState::default());
            let (bridge_proxy_pending, bridge_proxy_receiver) =
                bindings::pipe::<dyn ServiceManager>(&queue);
            let (direct_pending, direct_receiver) = bindings::pipe::<dyn ServiceManager>(&queue);
            let fake: Rc<dyn ServiceManager> = Rc::new(FakeServiceManager {
                state: Rc::clone(&state),
            });
            let proxy_receiver = bridge_proxy_receiver.bind(Rc::clone(&fake));
            let direct_service_receiver = direct_receiver.bind(fake);
            let bad_messages = Rc::new(RefCell::new(Vec::new()));
            let bad_messages_for_handler = Rc::clone(&bad_messages);
            let bridge = UtilityProcessBridge::new(
                queue.clone(),
                bridge_proxy_pending.bind(),
                &names(),
                Box::new(move |message| bad_messages_for_handler.borrow_mut().push(message)),
            );
            Self {
                queue,
                state,
                direct: direct_pending.bind(),
                bridge,
                bad_messages,
                _service_receivers: vec![proxy_receiver, direct_service_receiver],
            }
        }

        fn flush(&self) {
            self.queue.run_until_idle();
        }

        /// `ConnectToBridge()`: a connection to the bridge, as the video
        /// capture utility process has.
        fn connect_to_bridge(&self) -> Remote<dyn ServiceManager> {
            let (pending, receiver) = bindings::pipe::<dyn ServiceManager>(&self.queue);
            establish_utility_process_bridge(&self.bridge, VIDEO_CAPTURE_SERVICE, receiver);
            pending.bind()
        }

        /// `QueryDirectly(name)`, through the fake service manager.
        fn query_directly(&self, name: &str) -> Option<ErrorOrServiceState> {
            query(&self.queue, &self.direct, name)
        }

        /// Whether `name` ever reached the service manager.
        fn reached_service_manager(&self, name: &str) -> bool {
            matches!(
                self.query_directly(name),
                Some(ErrorOrServiceState::State(_))
            )
        }
    }

    /// Queries `name` through `remote` and waits for the reply.
    fn query(
        queue: &TaskQueue,
        remote: &Remote<dyn ServiceManager>,
        name: &str,
    ) -> Option<ErrorOrServiceState> {
        let reply: Rc<RefCell<Option<ErrorOrServiceState>>> = Rc::new(RefCell::new(None));
        let reply_for_callback = Rc::clone(&reply);
        remote.call({
            let name = name.to_string();
            move |service_manager| {
                service_manager.query(
                    name,
                    Box::new(move |result| *reply_for_callback.borrow_mut() = Some(result)),
                )
            }
        });
        queue.run_until_idle();
        let result = reply.borrow_mut().take();
        result
    }

    fn is_registered_state(result: &Option<ErrorOrServiceState>) -> bool {
        matches!(
            result,
            Some(ErrorOrServiceState::State(ServiceState::RegisteredState(_)))
        )
    }

    #[test]
    fn get_instance_makes_the_bridge_once() {
        let fixture = Fixture::new();
        let made = Cell::new(0);
        let first = UtilityProcessBridge::get_instance(|| {
            made.set(made.get() + 1);
            Rc::clone(&fixture.bridge)
        });
        let second = UtilityProcessBridge::get_instance(|| {
            made.set(made.get() + 1);
            Rc::clone(&fixture.bridge)
        });
        assert_eq!(made.get(), 1);
        assert!(Rc::ptr_eq(&first, &second));
        assert!(Rc::ptr_eq(&first, &fixture.bridge));
    }

    #[test]
    fn forwards_register_of_allowed_service() {
        let fixture = Fixture::new();
        let bridge = fixture.connect_to_bridge();
        let provider = Rc::new(FakeServiceProvider::default());
        let provider_receiver = bindings::pipe::<dyn ServiceProvider>(&fixture.queue);
        let (provider_pending, provider_pipe) = provider_receiver;
        let _provider_keep = provider_pipe.bind(Rc::clone(&provider) as Rc<dyn ServiceProvider>);
        bridge.call(move |service_manager| {
            service_manager.register(MONITOR.to_string(), provider_pending)
        });
        fixture.flush();
        assert!(bridge.is_connected());

        let result = fixture.query_directly(MONITOR);
        assert!(is_registered_state(&result));
    }

    #[test]
    fn forwards_request_and_query_of_allowed_services() {
        let fixture = Fixture::new();
        let bridge = fixture.connect_to_bridge();
        for (index, name) in [CAMERA, SCANNER, EVENT_MONITOR].into_iter().enumerate() {
            let provider = Rc::new(FakeServiceProvider::default());
            let (provider_pending, provider_receiver) =
                bindings::pipe::<dyn ServiceProvider>(&fixture.queue);
            let _keep = provider_receiver.bind(Rc::clone(&provider) as Rc<dyn ServiceProvider>);
            let owned_name = name.to_string();
            fixture.direct.call(move |service_manager| {
                service_manager.register(owned_name, provider_pending)
            });

            let (_pipe_pending, pipe_receiver) =
                bindings::pipe::<dyn ServiceManager>(&fixture.queue);
            // A message pipe handle: a number, which the provider gets as is.
            let handle = index as u64 + 7;
            let owned_name = name.to_string();
            bridge.call(move |service_manager| {
                service_manager.request(owned_name, None, Handle(handle))
            });
            drop(pipe_receiver);
            fixture.flush();
            let requests = provider.requests.borrow();
            assert_eq!(requests.len(), 1, "request of {name}");
            assert_eq!(requests[0].0, handle, "request of {name}");

            let result = query(&fixture.queue, &bridge, name);
            assert!(is_registered_state(&result), "query of {name}");
            assert!(bridge.is_connected());
        }
    }

    #[test]
    fn forwards_service_events_of_allowed_services() {
        let fixture = Fixture::new();
        let bridge = fixture.connect_to_bridge();
        let observer = Rc::new(FakeServiceObserver::default());
        let (observer_pending, observer_receiver) =
            bindings::pipe::<dyn ServiceObserver>(&fixture.queue);
        let _observer_keep =
            observer_receiver.bind(Rc::clone(&observer) as Rc<dyn ServiceObserver>);
        bridge.call(move |service_manager| service_manager.add_service_observer(observer_pending));
        fixture.flush();

        for name in [CAMERA, SCANNER, EVENT_MONITOR] {
            let (provider_pending, provider_receiver) =
                bindings::pipe::<dyn ServiceProvider>(&fixture.queue);
            let provider = Rc::new(FakeServiceProvider::default());
            let provider_keep = provider_receiver.bind(provider);
            let owned_name = name.to_string();
            fixture.direct.call(move |service_manager| {
                service_manager.register(owned_name, provider_pending)
            });
            fixture.flush();
            {
                let events = observer.events.borrow();
                let last = events.last().expect("a registered event");
                assert_eq!(
                    last.r#type,
                    ServiceEvent_Type::kRegistered,
                    "event of {name}"
                );
                assert_eq!(last.service_name, name);
            }

            // Dropping the provider unregisters the service.
            drop(provider_keep);
            fixture.flush();
            let events = observer.events.borrow();
            let last = events.last().expect("an unregistered event");
            assert_eq!(
                last.r#type,
                ServiceEvent_Type::kUnRegistered,
                "event of {name}"
            );
            assert_eq!(last.service_name, name);
        }
        assert!(bridge.is_connected());
    }

    #[test]
    fn drops_service_events_of_disallowed_services() {
        let fixture = Fixture::new();
        let bridge = fixture.connect_to_bridge();
        let observer = Rc::new(FakeServiceObserver::default());
        let (observer_pending, observer_receiver) =
            bindings::pipe::<dyn ServiceObserver>(&fixture.queue);
        let _observer_keep =
            observer_receiver.bind(Rc::clone(&observer) as Rc<dyn ServiceObserver>);
        bridge.call(move |service_manager| service_manager.add_service_observer(observer_pending));
        fixture.flush();

        // Registered, but not allowed to be requested, so no event is forwarded.
        let mut keep = Vec::new();
        for name in [HEALTHD, MONITOR, CAMERA] {
            let (provider_pending, provider_receiver) =
                bindings::pipe::<dyn ServiceProvider>(&fixture.queue);
            keep.push(provider_receiver.bind(Rc::new(FakeServiceProvider::default())));
            let owned_name = name.to_string();
            fixture.direct.call(move |service_manager| {
                service_manager.register(owned_name, provider_pending)
            });
        }
        fixture.flush();

        // Events arrive in order. So if the first forwarded event is of the
        // camera service, the events of the services above were dropped.
        let events = observer.events.borrow();
        assert_eq!(
            events.first().map(|event| event.service_name.as_str()),
            Some(CAMERA)
        );
        assert!(bridge.is_connected());
    }

    #[test]
    fn removes_observer_filter_when_observer_closes() {
        let fixture = Fixture::new();
        let bridge = fixture.connect_to_bridge();
        let observer = Rc::new(FakeServiceObserver::default());
        let (observer_pending, observer_receiver) =
            bindings::pipe::<dyn ServiceObserver>(&fixture.queue);
        let observer_keep = observer_receiver.bind(observer);
        bridge.call(move |service_manager| service_manager.add_service_observer(observer_pending));
        fixture.flush();

        // The filter is the remote that the service manager got.
        let filter: Remote<dyn ServiceObserver> = fixture
            .state
            .observers
            .borrow_mut()
            .pop()
            .expect("the filter of the observer");
        let filter_closed = Rc::new(Cell::new(false));
        let filter_closed_for_handler = Rc::clone(&filter_closed);
        filter.set_disconnect_handler(move || filter_closed_for_handler.set(true));

        // The utility process closes its observer.
        drop(observer_keep);
        fixture.flush();
        assert!(filter_closed.get());
        assert!(bridge.is_connected());
    }

    #[test]
    fn rejects_register_of_disallowed_services() {
        for name in [ARC_BRIDGE, HAL_DISPATCHER, JPEG, CAMERA, EVENT_MONITOR] {
            let fixture = Fixture::new();
            let bridge = fixture.connect_to_bridge();
            let (provider_pending, provider_receiver) =
                bindings::pipe::<dyn ServiceProvider>(&fixture.queue);
            let _keep = provider_receiver.bind(Rc::new(FakeServiceProvider::default()));
            let owned_name = name.to_string();
            bridge.call(move |service_manager| {
                service_manager.register(owned_name, provider_pending)
            });
            fixture.flush();

            let messages = fixture.bad_messages.borrow();
            assert_eq!(messages.len(), 1, "bad message of {name}");
            assert!(messages[0].contains(name), "bad message of {name}");
            assert!(!bridge.is_connected(), "{name}");
            assert!(!fixture.reached_service_manager(name), "{name}");
        }
    }

    #[test]
    fn rejects_request_of_disallowed_services() {
        for name in [HEALTHD, MONITOR] {
            let fixture = Fixture::new();
            let bridge = fixture.connect_to_bridge();
            let owned_name = name.to_string();
            bridge
                .call(move |service_manager| service_manager.request(owned_name, None, Handle(9)));
            fixture.flush();

            let messages = fixture.bad_messages.borrow();
            assert_eq!(messages.len(), 1, "bad message of {name}");
            assert!(messages[0].contains(name), "bad message of {name}");
            assert!(!bridge.is_connected(), "{name}");
            assert!(!fixture.reached_service_manager(name), "{name}");
        }
    }

    #[test]
    fn rejects_query_of_disallowed_services() {
        for name in [HEALTHD, MONITOR] {
            let fixture = Fixture::new();
            let bridge = fixture.connect_to_bridge();
            let replied = Rc::new(Cell::new(false));
            let replied_for_callback = Rc::clone(&replied);
            let owned_name = name.to_string();
            bridge.call(move |service_manager| {
                service_manager.query(
                    owned_name,
                    Box::new(move |_| replied_for_callback.set(true)),
                )
            });
            fixture.flush();

            let messages = fixture.bad_messages.borrow();
            assert_eq!(messages.len(), 1, "bad message of {name}");
            assert!(messages[0].contains(name), "bad message of {name}");
            assert!(!bridge.is_connected(), "{name}");
            assert!(!replied.get(), "{name}");
        }
    }
}
