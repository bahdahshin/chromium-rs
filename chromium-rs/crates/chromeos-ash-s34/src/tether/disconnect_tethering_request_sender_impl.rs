// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/disconnect_tethering_request_sender_impl.{h,cc}`.
//!
//! The C++ `DisconnectTetheringOperation` derives from `MessageTransferOperation`.
//! The sender uses only four of its calls: create it for a host, add an
//! observer, remove an observer and initialize it. Those are the [`DisconnectOperation`] and
//! [`DisconnectOperationFactory`] traits, which the caller supplies.
//!
//! The C++ `Factory` keeps its test override in a static. Here the override is
//! a field of [`Factory`], so each test owns its own factory.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromeos_ash_s5::tether::tether_host_fetcher::TetherHostFetcher;
use chromeos_ash_s8::tether::disconnect_tethering_request_sender::{
    DisconnectTetheringRequestSender, Observer,
};
use chromium_base::observers::ObserverList;

/// The calls that the sender makes on `TetherHostFetcher`.
pub trait TetherHostSource {
    /// `GetTetherHost()`: a copy of the host, or `None` if there is none.
    fn get_tether_host(&self) -> Option<RemoteDeviceRef>;
}

impl TetherHostSource for TetherHostFetcher {
    fn get_tether_host(&self) -> Option<RemoteDeviceRef> {
        TetherHostFetcher::get_tether_host(self)
    }
}

/// `DisconnectTetheringOperation::Observer`.
pub trait DisconnectOperationObserver {
    /// `OnOperationFinished(device_id, success)`.
    fn on_operation_finished(&self, device_id: &str, success: bool);
}

/// The calls that the sender makes on a `DisconnectTetheringOperation`.
pub trait DisconnectOperation {
    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn DisconnectOperationObserver>);

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn DisconnectOperationObserver>);

    /// `Initialize()`. The operation may finish, and call its observers, before
    /// this returns.
    fn initialize(&self);
}

/// `DisconnectTetheringOperation::Factory`. `H` is the host connection factory,
/// which the operation uses to connect to the host.
pub trait DisconnectOperationFactory<H: ?Sized> {
    /// `Create(tether_host, host_connection_factory)` for the host `tether_host`.
    fn create(
        &self,
        tether_host: RemoteDeviceRef,
        host_connection_factory: Rc<H>,
    ) -> Rc<dyn DisconnectOperation>;
}

/// `DisconnectTetheringRequestSenderImpl::Factory`: creates the sender. Its test
/// override replaces what `create` makes.
pub trait SenderFactory<H: ?Sized> {
    /// `CreateInstance`.
    fn create_instance(
        &self,
        host_connection_factory: Rc<H>,
        tether_host_fetcher: Rc<dyn TetherHostSource>,
        operation_factory: Rc<dyn DisconnectOperationFactory<H>>,
    ) -> Rc<dyn DisconnectTetheringRequestSender>;
}

/// `DisconnectTetheringRequestSenderImpl::Factory`, with its test override.
pub struct Factory<H: ?Sized + 'static> {
    factory_instance: RefCell<Option<Rc<dyn SenderFactory<H>>>>,
}

impl<H: ?Sized + 'static> Default for Factory<H> {
    fn default() -> Self {
        Self::new()
    }
}

impl<H: ?Sized + 'static> Factory<H> {
    /// A factory without a test override.
    pub fn new() -> Self {
        Self {
            factory_instance: RefCell::new(None),
        }
    }

    /// `SetFactoryForTesting(factory)`. `None` removes the override.
    pub fn set_factory_for_testing(&self, factory: Option<Rc<dyn SenderFactory<H>>>) {
        *self.factory_instance.borrow_mut() = factory;
    }

    /// `Create(host_connection_factory, tether_host_fetcher)`. The C++ creates the
    /// operations itself; here `operation_factory` makes them.
    pub fn create(
        &self,
        host_connection_factory: Rc<H>,
        tether_host_fetcher: Rc<dyn TetherHostSource>,
        operation_factory: Rc<dyn DisconnectOperationFactory<H>>,
    ) -> Rc<dyn DisconnectTetheringRequestSender> {
        let override_factory = self.factory_instance.borrow().clone();
        match override_factory {
            Some(factory) => factory.create_instance(
                host_connection_factory,
                tether_host_fetcher,
                operation_factory,
            ),
            None => DisconnectTetheringRequestSenderImpl::new(
                host_connection_factory,
                tether_host_fetcher,
                operation_factory,
            ),
        }
    }
}

/// `DisconnectTetheringRequestSenderImpl`.
pub struct DisconnectTetheringRequestSenderImpl<H: ?Sized + 'static> {
    host_connection_factory: Rc<H>,
    tether_host_fetcher: Rc<dyn TetherHostSource>,
    operation_factory: Rc<dyn DisconnectOperationFactory<H>>,
    /// The operations in flight, by device ID. A `BTreeMap` gives the order of
    /// `std::map`.
    device_id_to_operation_map: RefCell<BTreeMap<String, Rc<dyn DisconnectOperation>>>,
    observers: ObserverList<dyn Observer>,
    /// The observer that the operations call. It refers back to the sender
    /// weakly, so the sender does not form a cycle with it.
    operation_observer: Rc<dyn DisconnectOperationObserver>,
}

/// The observer that the operations call: it forwards to the sender while the
/// sender is alive.
struct OperationObserverAdapter<H: ?Sized + 'static> {
    sender: Weak<DisconnectTetheringRequestSenderImpl<H>>,
}

impl<H: ?Sized + 'static> DisconnectOperationObserver for OperationObserverAdapter<H> {
    fn on_operation_finished(&self, device_id: &str, success: bool) {
        if let Some(sender) = self.sender.upgrade() {
            sender.on_operation_finished(device_id, success);
        }
    }
}

impl<H: ?Sized + 'static> DisconnectTetheringRequestSenderImpl<H> {
    /// The C++ constructor, which `Factory::Create` calls.
    pub fn new(
        host_connection_factory: Rc<H>,
        tether_host_fetcher: Rc<dyn TetherHostSource>,
        operation_factory: Rc<dyn DisconnectOperationFactory<H>>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| {
            let adapter: Rc<dyn DisconnectOperationObserver> = Rc::new(OperationObserverAdapter {
                sender: weak_self.clone(),
            });
            DisconnectTetheringRequestSenderImpl {
                host_connection_factory,
                tether_host_fetcher,
                operation_factory,
                device_id_to_operation_map: RefCell::new(BTreeMap::new()),
                observers: ObserverList::default(),
                operation_observer: adapter,
            }
        })
    }

    /// `OnOperationFinished(device_id, success)`.
    fn on_operation_finished(&self, device_id: &str, success: bool) {
        if success {
            chromeos_ash_s1::pa_log!(
                Info,
                "Successfully sent DisconnectTetheringRequest to device with ID {}",
                chromeos_ash_s4::remote_device_ref::RemoteDeviceRef::truncate_device_id_for_logs(
                    device_id
                )
            );
        } else {
            chromeos_ash_s1::pa_log!(
                Error,
                "Failed to send DisconnectTetheringRequest to device with ID {}",
                chromeos_ash_s4::remote_device_ref::RemoteDeviceRef::truncate_device_id_for_logs(
                    device_id
                )
            );
        }

        let had_pending_requests = self.has_pending_requests();

        // Take the operation out of the map before the borrow ends, and drop it
        // after the observer is removed, so no borrow is held while it is dropped.
        let removed = self
            .device_id_to_operation_map
            .borrow_mut()
            .remove(device_id);
        match removed {
            Some(operation) => {
                // Regardless of success or failure, unregister and delete the
                // operation.
                operation.remove_observer(&self.operation_observer);
                drop(operation);
            }
            None => {
                chromeos_ash_s1::pa_log!(
                    Error,
                    "Operation finished, but device with ID {} was not being tracked by DisconnectTetheringRequestSender.",
                    chromeos_ash_s4::remote_device_ref::RemoteDeviceRef::truncate_device_id_for_logs(
                        device_id
                    )
                );
            }
        }

        // If there were pending requests but now there are none, notify the
        // observers.
        if had_pending_requests && !self.has_pending_requests() {
            self.notify_pending_disconnect_requests_complete();
        }
    }
}

impl<H: ?Sized + 'static> Drop for DisconnectTetheringRequestSenderImpl<H> {
    /// `~DisconnectTetheringRequestSenderImpl`: unregisters from every operation.
    fn drop(&mut self) {
        let operations = std::mem::take(self.device_id_to_operation_map.get_mut());
        for operation in operations.values() {
            operation.remove_observer(&self.operation_observer);
        }
    }
}

impl<H: ?Sized + 'static> DisconnectTetheringRequestSender
    for DisconnectTetheringRequestSenderImpl<H>
{
    fn observers(&self) -> &ObserverList<dyn Observer> {
        &self.observers
    }

    /// `SendDisconnectRequestToDevice(device_id)`.
    fn send_disconnect_request_to_device(&self, device_id: &str) {
        if self
            .device_id_to_operation_map
            .borrow()
            .contains_key(device_id)
        {
            return;
        }

        let tether_host = self.tether_host_fetcher.get_tether_host();
        let tether_host = match tether_host {
            Some(host) if host.get_device_id() == device_id => host,
            _ => {
                chromeos_ash_s1::pa_log!(
                    Error,
                    "Could not fetch device with ID {}. Unable to send DisconnectTetheringRequest.",
                    chromeos_ash_s4::remote_device_ref::RemoteDeviceRef::truncate_device_id_for_logs(
                        device_id
                    )
                );
                return;
            }
        };

        chromeos_ash_s1::pa_log!(
            Verbose,
            "Attempting to send DisconnectTetheringRequest to device with ID {}",
            chromeos_ash_s4::remote_device_ref::RemoteDeviceRef::truncate_device_id_for_logs(
                device_id
            )
        );

        let operation = self
            .operation_factory
            .create(tether_host, Rc::clone(&self.host_connection_factory));

        // Add to the map. Then start the operation; on_operation_finished runs
        // when it finishes, so no borrow of the map is held here.
        self.device_id_to_operation_map
            .borrow_mut()
            .insert(device_id.to_string(), Rc::clone(&operation));
        operation.add_observer(&self.operation_observer);
        operation.initialize();
    }

    /// `HasPendingRequests()`.
    fn has_pending_requests(&self) -> bool {
        !self.device_id_to_operation_map.borrow().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::rc::Rc;
    use std::sync::Arc;

    use chromeos_ash_s4::remote_device::RemoteDevice;
    use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
    use chromeos_ash_s8::tether::disconnect_tethering_request_sender::{
        DisconnectTetheringRequestSender, Observer,
    };

    use super::{
        DisconnectOperation, DisconnectOperationFactory, DisconnectOperationObserver, Factory,
        TetherHostSource,
    };

    /// `multidevice::CreateRemoteDeviceRefListForTest(count)`: devices with
    /// different keys.
    fn create_devices(count: u8) -> Vec<RemoteDeviceRef> {
        (1..=count)
            .map(|i| {
                RemoteDeviceRef::new(Arc::new(RemoteDevice {
                    user_email: format!("user{i}@example.com"),
                    instance_id: format!("instance{i}"),
                    name: format!("Device {i}"),
                    pii_free_name: format!("Device {i}"),
                    public_key: vec![i; 32],
                    persistent_symmetric_key: vec![i; 32],
                    last_update_time_millis: 1000 * i64::from(i),
                    software_features: BTreeMap::new(),
                    beacon_seeds: Vec::new(),
                    bluetooth_public_address: format!("00:00:00:00:00:0{i}"),
                }))
            })
            .collect()
    }

    /// `FakeTetherHostFetcher`.
    struct FakeTetherHostFetcher {
        tether_host: RefCell<Option<RemoteDeviceRef>>,
    }

    impl FakeTetherHostFetcher {
        fn set_tether_host(&self, host: Option<RemoteDeviceRef>) {
            *self.tether_host.borrow_mut() = host;
        }
    }

    impl TetherHostSource for FakeTetherHostFetcher {
        fn get_tether_host(&self) -> Option<RemoteDeviceRef> {
            self.tether_host.borrow().clone()
        }
    }

    /// `FakeHostConnection::Factory`: the operations of the fake do not connect.
    struct FakeHostConnectionFactory;

    /// `FakeDisconnectTetheringOperation`: it records the observers and reports
    /// the finish when the test asks.
    struct FakeDisconnectTetheringOperation {
        device_id: String,
        observers: RefCell<Vec<Rc<dyn DisconnectOperationObserver>>>,
    }

    impl FakeDisconnectTetheringOperation {
        /// `NotifyObserversOperationFinished(success)`.
        fn notify_finished(&self, success: bool) {
            let observers: Vec<Rc<dyn DisconnectOperationObserver>> =
                self.observers.borrow().clone();
            for observer in observers {
                observer.on_operation_finished(&self.device_id, success);
            }
        }

        fn device_id(&self) -> &str {
            &self.device_id
        }
    }

    impl DisconnectOperation for FakeDisconnectTetheringOperation {
        fn add_observer(&self, observer: &Rc<dyn DisconnectOperationObserver>) {
            self.observers.borrow_mut().push(Rc::clone(observer));
        }

        fn remove_observer(&self, observer: &Rc<dyn DisconnectOperationObserver>) {
            self.observers
                .borrow_mut()
                .retain(|existing| !Rc::ptr_eq(existing, observer));
        }

        fn initialize(&self) {}
    }

    /// `FakeDisconnectTetheringOperationFactory`.
    #[derive(Default)]
    struct FakeDisconnectTetheringOperationFactory {
        created_operations: RefCell<Vec<Rc<FakeDisconnectTetheringOperation>>>,
    }

    impl DisconnectOperationFactory<FakeHostConnectionFactory>
        for FakeDisconnectTetheringOperationFactory
    {
        fn create(
            &self,
            tether_host: RemoteDeviceRef,
            _host_connection_factory: Rc<FakeHostConnectionFactory>,
        ) -> Rc<dyn DisconnectOperation> {
            let operation = Rc::new(FakeDisconnectTetheringOperation {
                device_id: tether_host.get_device_id(),
                observers: RefCell::new(Vec::new()),
            });
            self.created_operations
                .borrow_mut()
                .push(Rc::clone(&operation));
            operation
        }
    }

    /// `FakeDisconnectTetheringRequestSenderObserver`.
    #[derive(Default)]
    struct FakeSenderObserver {
        num_no_more_pending_requests_events: Cell<u32>,
    }

    impl Observer for FakeSenderObserver {
        fn on_pending_disconnect_requests_complete(&self) {
            self.num_no_more_pending_requests_events
                .set(self.num_no_more_pending_requests_events.get() + 1);
        }
    }

    struct Fixture {
        test_devices: Vec<RemoteDeviceRef>,
        fetcher: Rc<FakeTetherHostFetcher>,
        operation_factory: Rc<FakeDisconnectTetheringOperationFactory>,
        sender: Rc<dyn DisconnectTetheringRequestSender>,
        observer: Rc<FakeSenderObserver>,
        // Kept so that the sender can be created again with the same observer.
        _observer_handle: Rc<dyn Observer>,
    }

    impl Fixture {
        fn new() -> Self {
            let test_devices = create_devices(2);
            let fetcher = Rc::new(FakeTetherHostFetcher {
                tether_host: RefCell::new(Some(test_devices[0].clone())),
            });
            let operation_factory = Rc::new(FakeDisconnectTetheringOperationFactory::default());
            let sender = Factory::new().create(
                Rc::new(FakeHostConnectionFactory),
                Rc::clone(&fetcher) as Rc<dyn TetherHostSource>,
                Rc::clone(&operation_factory)
                    as Rc<dyn DisconnectOperationFactory<FakeHostConnectionFactory>>,
            );
            let observer = Rc::new(FakeSenderObserver::default());
            let observer_handle: Rc<dyn Observer> = Rc::clone(&observer) as Rc<dyn Observer>;
            sender.add_observer(&observer_handle);
            Self {
                test_devices,
                fetcher,
                operation_factory,
                sender,
                observer,
                _observer_handle: observer_handle,
            }
        }

        fn device_id(&self, index: usize) -> String {
            self.test_devices[index].get_device_id()
        }

        fn created_count(&self) -> usize {
            self.operation_factory.created_operations.borrow().len()
        }

        fn created(&self, index: usize) -> Rc<FakeDisconnectTetheringOperation> {
            Rc::clone(&self.operation_factory.created_operations.borrow()[index])
        }

        fn complete_count(&self) -> u32 {
            self.observer.num_no_more_pending_requests_events.get()
        }
    }

    #[test]
    fn send_request_success() {
        let fixture = Fixture::new();
        fixture
            .sender
            .send_disconnect_request_to_device(&fixture.device_id(0));
        assert!(fixture.sender.has_pending_requests());

        assert_eq!(1, fixture.created_count());
        assert_eq!(fixture.device_id(0), fixture.created(0).device_id());
        fixture.created(0).notify_finished(true);
        assert!(!fixture.sender.has_pending_requests());
        assert_eq!(1, fixture.complete_count());
    }

    #[test]
    fn send_request_cannot_fetch_host() {
        let fixture = Fixture::new();
        // Remove the host from the fetcher. The fetcher then returns no device.
        fixture.fetcher.set_tether_host(None);

        fixture
            .sender
            .send_disconnect_request_to_device(&fixture.device_id(0));

        assert_eq!(0, fixture.created_count());
        assert_eq!(0, fixture.complete_count());
    }

    #[test]
    fn multiple_request_attempts_concurrent_same_device_id_operation_successful() {
        call_send_request_twice_with_one_device(true);
    }

    #[test]
    fn multiple_request_attempts_concurrent_same_device_id_operation_failed() {
        call_send_request_twice_with_one_device(false);
    }

    /// `CallSendRequestTwiceWithOneDevice`.
    fn call_send_request_twice_with_one_device(operation_successful: bool) {
        let fixture = Fixture::new();
        fixture
            .sender
            .send_disconnect_request_to_device(&fixture.device_id(0));
        fixture
            .sender
            .send_disconnect_request_to_device(&fixture.device_id(0));
        assert!(fixture.sender.has_pending_requests());
        assert_eq!(0, fixture.complete_count());

        // When several attempts are made to send a request to the same device,
        // only one operation is created.
        assert_eq!(1, fixture.created_count());
        assert_eq!(fixture.device_id(0), fixture.created(0).device_id());
        fixture.created(0).notify_finished(operation_successful);
        assert!(!fixture.sender.has_pending_requests());
        assert_eq!(1, fixture.complete_count());
    }

    #[test]
    fn send_multiple_requests_notify_finished() {
        // When several requests are sent, a new operation is created once the
        // previous one has finished. This holds whether or not it succeeded.
        let fixture = Fixture::new();
        fixture
            .sender
            .send_disconnect_request_to_device(&fixture.device_id(0));
        assert!(fixture.sender.has_pending_requests());
        assert_eq!(0, fixture.complete_count());
        assert_eq!(1, fixture.created_count());
        assert_eq!(fixture.device_id(0), fixture.created(0).device_id());
        fixture.created(0).notify_finished(true);
        assert!(!fixture.sender.has_pending_requests());
        assert_eq!(1, fixture.complete_count());

        fixture
            .sender
            .send_disconnect_request_to_device(&fixture.device_id(0));
        assert_eq!(2, fixture.created_count());
        assert_eq!(fixture.device_id(0), fixture.created(1).device_id());
        fixture.created(1).notify_finished(false);
        assert!(!fixture.sender.has_pending_requests());
        assert_eq!(2, fixture.complete_count());

        fixture
            .sender
            .send_disconnect_request_to_device(&fixture.device_id(0));
        assert_eq!(3, fixture.created_count());
        assert_eq!(fixture.device_id(0), fixture.created(2).device_id());
        fixture.created(2).notify_finished(true);
        assert!(!fixture.sender.has_pending_requests());
        assert_eq!(3, fixture.complete_count());
    }

    #[test]
    fn requests_for_a_device_other_than_the_host_are_refused() {
        // The C++ fixture sends to the second device while the fetcher returns
        // the first. The sender refuses the request, as it does for any device
        // that is not the tether host.
        let fixture = Fixture::new();
        fixture
            .sender
            .send_disconnect_request_to_device(&fixture.device_id(1));
        assert_eq!(0, fixture.created_count());
        assert!(!fixture.sender.has_pending_requests());
    }
}
