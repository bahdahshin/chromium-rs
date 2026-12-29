// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `bluetooth_gatt_service_floss.{h,cc}`.
//!
//! This module holds the parts of the GATT service that have logic of their
//! own: the two status conversions, the per-handle observer tables, and the
//! routing rules that pick the observer for each event. The `device` base
//! class, the adapter and the Floss client registrations stay with the caller.

use std::collections::BTreeMap;

use chromium_base::time::TimeDelta;

use crate::types::GattStatus;

/// `floss::kResponseTimeout`.
pub const RESPONSE_TIMEOUT: TimeDelta = TimeDelta::from_secs(1);

/// `floss::GattRequest`: a request from a remote device to the local GATT
/// server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GattRequest {
    pub address: String,
    pub request_id: i32,
    pub offset: i32,
}

/// `device::BluetoothGattService::GattErrorCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GattErrorCode {
    Unknown,
    Failed,
    InProgress,
    InvalidLength,
    NotPermitted,
    NotAuthorized,
    NotPaired,
    NotSupported,
}

/// `kGattStatusMap`. Each Floss status is paired with its error code. Some
/// error codes appear twice. The first match wins in both directions, as in
/// the C++ loops.
const GATT_STATUS_MAP: [(GattStatus, GattErrorCode); 6] = [
    (
        GattStatus::InvalidAttributeLen,
        GattErrorCode::InvalidLength,
    ),
    (GattStatus::ReadNotPermitted, GattErrorCode::NotPermitted),
    (GattStatus::WriteNotPermitted, GattErrorCode::NotPermitted),
    (
        GattStatus::InsufficientAuthentication,
        GattErrorCode::NotAuthorized,
    ),
    (
        GattStatus::InsufficientAuthorization,
        GattErrorCode::NotAuthorized,
    ),
    (GattStatus::ReqNotSupported, GattErrorCode::NotSupported),
];

/// `BluetoothGattServiceFloss::GattStatusToServiceError`.
///
/// `GattStatus::Success` is not an error. The C++ `DCHECK` for it is not
/// kept. The loop finds nothing for it and returns `Unknown`, as the C++ does
/// in a release build.
pub fn gatt_status_to_service_error(status: GattStatus) -> GattErrorCode {
    for (source, target) in GATT_STATUS_MAP {
        if status == source {
            return target;
        }
    }
    GattErrorCode::Unknown
}

/// `BluetoothGattServiceFloss::GattServiceErrorToStatus`. An error code with
/// no Floss status gives `GattStatus::Error`.
pub fn gatt_service_error_to_status(error_code: GattErrorCode) -> GattStatus {
    for (target, source) in GATT_STATUS_MAP {
        if error_code == source {
            return target;
        }
    }
    GattStatus::Error
}

/// A map from attribute handle to one observer. It mirrors the C++
/// `std::map<int32_t, raw_ptr<Observer>>`. The C++ holds non-owning pointers,
/// so this port holds a value that the caller chooses, such as an index or
/// a reference to the caller's own observer.
#[derive(Clone, Debug)]
pub struct ObserverTable<T> {
    by_handle: BTreeMap<i32, T>,
}

impl<T> Default for ObserverTable<T> {
    fn default() -> Self {
        Self {
            by_handle: BTreeMap::new(),
        }
    }
}

impl<T> ObserverTable<T> {
    /// `AddObserverForHandle` and `AddServerObserverForHandle`. A handle that
    /// is already present is replaced, as the C++ assignment does. The C++
    /// `DCHECK` against that case is not kept. The replaced value is returned.
    pub fn insert(&mut self, handle: i32, observer: T) -> Option<T> {
        self.by_handle.insert(handle, observer)
    }

    /// `RemoveObserverForHandle` and `RemoveServerObserverForHandle`. Returns
    /// the removed observer, or `None` when the handle had none.
    pub fn remove(&mut self, handle: i32) -> Option<T> {
        self.by_handle.remove(&handle)
    }

    /// The observer for `handle`, if there is one.
    pub fn get(&self, handle: i32) -> Option<&T> {
        self.by_handle.get(&handle)
    }

    /// The observer for `handle` as a mutable reference, if there is one.
    pub fn get_mut(&mut self, handle: i32) -> Option<&mut T> {
        self.by_handle.get_mut(&handle)
    }

    /// The number of observers.
    pub fn len(&self) -> usize {
        self.by_handle.len()
    }

    /// True when no observer is registered.
    pub fn is_empty(&self) -> bool {
        self.by_handle.is_empty()
    }

    /// Every observer, in ascending handle order. This is the order the C++
    /// `std::map` iteration gives.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.by_handle.values()
    }

    /// Every observer as a mutable reference, in the same order as `iter`.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.by_handle.values_mut()
    }
}

/// Routes events to observers by handle. The client side (reads, writes and
/// notifications from the remote device) and the server side (requests from
/// the remote device to the local server) each have their own table.
#[derive(Clone, Debug, Default)]
pub struct HandleRouter<C, S> {
    pub client: ObserverTable<C>,
    pub server: ObserverTable<S>,
}

impl<C, S> HandleRouter<C, S> {
    /// The client observer for a client event on `handle`. The event goes
    /// only to that observer. With none, the event is dropped.
    pub fn client_for_handle(&self, handle: i32) -> Option<&C> {
        self.client.get(handle)
    }

    /// The server observer for a server request on `handle`. As with the
    /// client side, the request is dropped when no observer is registered.
    pub fn server_for_handle(&self, handle: i32) -> Option<&S> {
        self.server.get(handle)
    }

    /// Every server observer, for `GattServerExecuteWrite`. That event is not
    /// tied to a handle, so it goes to all of them, in handle order.
    pub fn all_server_observers(&self) -> impl Iterator<Item = &S> {
        self.server.iter()
    }
}

/// `floss::FlossGattClientObserver`. The client events that the service hands
/// to the observer for a handle.
pub trait FlossGattClientObserver {
    /// `GattCharacteristicRead`.
    fn gatt_characteristic_read(
        &mut self,
        address: &str,
        status: GattStatus,
        handle: i32,
        data: &[u8],
    );
    /// `GattCharacteristicWrite`.
    fn gatt_characteristic_write(&mut self, address: &str, status: GattStatus, handle: i32);
    /// `GattDescriptorRead`.
    fn gatt_descriptor_read(&mut self, address: &str, status: GattStatus, handle: i32, data: &[u8]);
    /// `GattDescriptorWrite`.
    fn gatt_descriptor_write(&mut self, address: &str, status: GattStatus, handle: i32);
    /// `GattNotify`.
    fn gatt_notify(&mut self, address: &str, handle: i32, data: &[u8]);
}

/// The arguments of a write request to the local GATT server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerWriteRequest<'a> {
    pub address: &'a str,
    pub request_id: i32,
    pub offset: i32,
    pub length: i32,
    pub is_prepared_write: bool,
    pub needs_response: bool,
    pub handle: i32,
    pub value: &'a [u8],
}

/// `floss::FlossGattServerObserver`. The requests from a remote device to the
/// local GATT server, which the service hands to the observer for a handle.
pub trait FlossGattServerObserver {
    /// `GattServerCharacteristicReadRequest`.
    fn gatt_server_characteristic_read_request(
        &mut self,
        address: &str,
        request_id: i32,
        offset: i32,
        is_long: bool,
        handle: i32,
    );
    /// `GattServerDescriptorReadRequest`.
    fn gatt_server_descriptor_read_request(
        &mut self,
        address: &str,
        request_id: i32,
        offset: i32,
        is_long: bool,
        handle: i32,
    );
    /// `GattServerCharacteristicWriteRequest`.
    fn gatt_server_characteristic_write_request(&mut self, request: &ServerWriteRequest<'_>);
    /// `GattServerDescriptorWriteRequest`.
    fn gatt_server_descriptor_write_request(&mut self, request: &ServerWriteRequest<'_>);
    /// `GattServerExecuteWrite`.
    fn gatt_server_execute_write(&mut self, address: &str, request_id: i32, execute_write: bool);
}

/// `BluetoothGattServiceFloss::GattCharacteristicRead`. The event goes to the
/// observer for `handle`. With none, it is dropped.
pub fn dispatch_gatt_characteristic_read(
    observers: &mut ObserverTable<Box<dyn FlossGattClientObserver>>,
    address: &str,
    status: GattStatus,
    handle: i32,
    data: &[u8],
) {
    if let Some(observer) = observers.get_mut(handle) {
        observer.gatt_characteristic_read(address, status, handle, data);
    }
}

/// `BluetoothGattServiceFloss::GattCharacteristicWrite`.
pub fn dispatch_gatt_characteristic_write(
    observers: &mut ObserverTable<Box<dyn FlossGattClientObserver>>,
    address: &str,
    status: GattStatus,
    handle: i32,
) {
    if let Some(observer) = observers.get_mut(handle) {
        observer.gatt_characteristic_write(address, status, handle);
    }
}

/// `BluetoothGattServiceFloss::GattDescriptorRead`.
pub fn dispatch_gatt_descriptor_read(
    observers: &mut ObserverTable<Box<dyn FlossGattClientObserver>>,
    address: &str,
    status: GattStatus,
    handle: i32,
    data: &[u8],
) {
    if let Some(observer) = observers.get_mut(handle) {
        observer.gatt_descriptor_read(address, status, handle, data);
    }
}

/// `BluetoothGattServiceFloss::GattDescriptorWrite`.
pub fn dispatch_gatt_descriptor_write(
    observers: &mut ObserverTable<Box<dyn FlossGattClientObserver>>,
    address: &str,
    status: GattStatus,
    handle: i32,
) {
    if let Some(observer) = observers.get_mut(handle) {
        observer.gatt_descriptor_write(address, status, handle);
    }
}

/// `BluetoothGattServiceFloss::GattNotify`.
pub fn dispatch_gatt_notify(
    observers: &mut ObserverTable<Box<dyn FlossGattClientObserver>>,
    address: &str,
    handle: i32,
    data: &[u8],
) {
    if let Some(observer) = observers.get_mut(handle) {
        observer.gatt_notify(address, handle, data);
    }
}

/// `BluetoothGattServiceFloss::GattServerCharacteristicReadRequest`.
pub fn dispatch_gatt_server_characteristic_read_request(
    observers: &mut ObserverTable<Box<dyn FlossGattServerObserver>>,
    address: &str,
    request_id: i32,
    offset: i32,
    is_long: bool,
    handle: i32,
) {
    if let Some(observer) = observers.get_mut(handle) {
        observer
            .gatt_server_characteristic_read_request(address, request_id, offset, is_long, handle);
    }
}

/// `BluetoothGattServiceFloss::GattServerDescriptorReadRequest`.
pub fn dispatch_gatt_server_descriptor_read_request(
    observers: &mut ObserverTable<Box<dyn FlossGattServerObserver>>,
    address: &str,
    request_id: i32,
    offset: i32,
    is_long: bool,
    handle: i32,
) {
    if let Some(observer) = observers.get_mut(handle) {
        observer.gatt_server_descriptor_read_request(address, request_id, offset, is_long, handle);
    }
}

/// `BluetoothGattServiceFloss::GattServerCharacteristicWriteRequest`. The
/// handle is taken from `request`.
pub fn dispatch_gatt_server_characteristic_write_request(
    observers: &mut ObserverTable<Box<dyn FlossGattServerObserver>>,
    request: &ServerWriteRequest<'_>,
) {
    if let Some(observer) = observers.get_mut(request.handle) {
        observer.gatt_server_characteristic_write_request(request);
    }
}

/// `BluetoothGattServiceFloss::GattServerDescriptorWriteRequest`. The handle
/// is taken from `request`.
pub fn dispatch_gatt_server_descriptor_write_request(
    observers: &mut ObserverTable<Box<dyn FlossGattServerObserver>>,
    request: &ServerWriteRequest<'_>,
) {
    if let Some(observer) = observers.get_mut(request.handle) {
        observer.gatt_server_descriptor_write_request(request);
    }
}

/// `BluetoothGattServiceFloss::GattServerExecuteWrite`. This event is not tied
/// to a handle, so it goes to every observer, in handle order.
pub fn dispatch_gatt_server_execute_write(
    observers: &mut ObserverTable<Box<dyn FlossGattServerObserver>>,
    address: &str,
    request_id: i32,
    execute_write: bool,
) {
    for observer in observers.iter_mut() {
        observer.gatt_server_execute_write(address, request_id, execute_write);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn status_to_error_maps_known_statuses() {
        assert_eq!(
            gatt_status_to_service_error(GattStatus::InvalidAttributeLen),
            GattErrorCode::InvalidLength
        );
        assert_eq!(
            gatt_status_to_service_error(GattStatus::ReadNotPermitted),
            GattErrorCode::NotPermitted
        );
        assert_eq!(
            gatt_status_to_service_error(GattStatus::WriteNotPermitted),
            GattErrorCode::NotPermitted
        );
        assert_eq!(
            gatt_status_to_service_error(GattStatus::InsufficientAuthentication),
            GattErrorCode::NotAuthorized
        );
        assert_eq!(
            gatt_status_to_service_error(GattStatus::InsufficientAuthorization),
            GattErrorCode::NotAuthorized
        );
        assert_eq!(
            gatt_status_to_service_error(GattStatus::ReqNotSupported),
            GattErrorCode::NotSupported
        );
    }

    #[test]
    fn status_to_error_defaults_to_unknown() {
        assert_eq!(
            gatt_status_to_service_error(GattStatus::InvalidHandle),
            GattErrorCode::Unknown
        );
        assert_eq!(
            gatt_status_to_service_error(GattStatus::Error),
            GattErrorCode::Unknown
        );
        // Success is not an error, and the C++ release build gives Unknown.
        assert_eq!(
            gatt_status_to_service_error(GattStatus::Success),
            GattErrorCode::Unknown
        );
    }

    #[test]
    fn error_to_status_takes_first_match() {
        // NotPermitted comes from both read and write, and the read entry is
        // first in the table.
        assert_eq!(
            gatt_service_error_to_status(GattErrorCode::NotPermitted),
            GattStatus::ReadNotPermitted
        );
        // NotAuthorized comes from both authentication and authorization, and
        // the authentication entry is first.
        assert_eq!(
            gatt_service_error_to_status(GattErrorCode::NotAuthorized),
            GattStatus::InsufficientAuthentication
        );
        assert_eq!(
            gatt_service_error_to_status(GattErrorCode::InvalidLength),
            GattStatus::InvalidAttributeLen
        );
        assert_eq!(
            gatt_service_error_to_status(GattErrorCode::NotSupported),
            GattStatus::ReqNotSupported
        );
    }

    #[test]
    fn error_without_status_gives_error() {
        for code in [
            GattErrorCode::Unknown,
            GattErrorCode::Failed,
            GattErrorCode::InProgress,
            GattErrorCode::NotPaired,
        ] {
            assert_eq!(gatt_service_error_to_status(code), GattStatus::Error);
        }
    }

    #[test]
    fn response_timeout_is_one_second() {
        assert_eq!(RESPONSE_TIMEOUT, TimeDelta::from_secs(1));
    }

    #[test]
    fn observer_table_insert_replaces_and_remove_reports() {
        let mut table = ObserverTable::default();
        assert!(table.is_empty());
        assert_eq!(table.insert(5, "a"), None);
        assert_eq!(table.insert(5, "b"), Some("a"));
        assert_eq!(table.len(), 1);
        assert_eq!(table.get(5), Some(&"b"));
        assert_eq!(table.remove(5), Some("b"));
        assert_eq!(table.remove(5), None);
        assert!(table.is_empty());
    }

    #[test]
    fn router_sends_client_events_only_to_their_handle() {
        let mut router: HandleRouter<u32, u32> = HandleRouter::default();
        router.client.insert(10, 1);
        router.client.insert(11, 2);
        assert_eq!(router.client_for_handle(10), Some(&1));
        assert_eq!(router.client_for_handle(12), None);
        // A server observer on the same handle does not get client events.
        assert_eq!(router.server_for_handle(10), None);
    }

    #[test]
    fn execute_write_goes_to_every_server_observer_in_handle_order() {
        let mut router: HandleRouter<u32, u32> = HandleRouter::default();
        router.server.insert(30, 3);
        router.server.insert(7, 7);
        router.server.insert(12, 12);
        let order: Vec<u32> = router.all_server_observers().copied().collect();
        // Handles 7, 12 and 30 hold the observers 7, 12 and 3, in that order.
        assert_eq!(order, vec![7, 12, 3]);
    }

    /// An observer that writes each event it gets to a shared log, with its
    /// own id.
    struct Recorder {
        id: i32,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl Recorder {
        fn note(&self, text: String) {
            self.log.borrow_mut().push(format!("{}:{text}", self.id));
        }
    }

    impl FlossGattClientObserver for Recorder {
        fn gatt_characteristic_read(
            &mut self,
            address: &str,
            status: GattStatus,
            handle: i32,
            data: &[u8],
        ) {
            self.note(format!("char_read:{address}:{status:?}:{handle}:{data:?}"));
        }
        fn gatt_characteristic_write(&mut self, address: &str, status: GattStatus, handle: i32) {
            self.note(format!("char_write:{address}:{status:?}:{handle}"));
        }
        fn gatt_descriptor_read(
            &mut self,
            address: &str,
            status: GattStatus,
            handle: i32,
            data: &[u8],
        ) {
            self.note(format!("desc_read:{address}:{status:?}:{handle}:{data:?}"));
        }
        fn gatt_descriptor_write(&mut self, address: &str, status: GattStatus, handle: i32) {
            self.note(format!("desc_write:{address}:{status:?}:{handle}"));
        }
        fn gatt_notify(&mut self, address: &str, handle: i32, data: &[u8]) {
            self.note(format!("notify:{address}:{handle}:{data:?}"));
        }
    }

    impl FlossGattServerObserver for Recorder {
        fn gatt_server_characteristic_read_request(
            &mut self,
            address: &str,
            request_id: i32,
            offset: i32,
            is_long: bool,
            handle: i32,
        ) {
            self.note(format!(
                "srv_char_read:{address}:{request_id}:{offset}:{is_long}:{handle}"
            ));
        }
        fn gatt_server_descriptor_read_request(
            &mut self,
            address: &str,
            request_id: i32,
            offset: i32,
            is_long: bool,
            handle: i32,
        ) {
            self.note(format!(
                "srv_desc_read:{address}:{request_id}:{offset}:{is_long}:{handle}"
            ));
        }
        fn gatt_server_characteristic_write_request(&mut self, request: &ServerWriteRequest<'_>) {
            self.note(format!(
                "srv_char_write:{}:{}",
                request.handle, request.request_id
            ));
        }
        fn gatt_server_descriptor_write_request(&mut self, request: &ServerWriteRequest<'_>) {
            self.note(format!(
                "srv_desc_write:{}:{}",
                request.handle, request.request_id
            ));
        }
        fn gatt_server_execute_write(
            &mut self,
            address: &str,
            request_id: i32,
            execute_write: bool,
        ) {
            self.note(format!("exec:{address}:{request_id}:{execute_write}"));
        }
    }

    fn client(id: i32, log: &Rc<RefCell<Vec<String>>>) -> Box<dyn FlossGattClientObserver> {
        Box::new(Recorder {
            id,
            log: Rc::clone(log),
        })
    }

    fn server(id: i32, log: &Rc<RefCell<Vec<String>>>) -> Box<dyn FlossGattServerObserver> {
        Box::new(Recorder {
            id,
            log: Rc::clone(log),
        })
    }

    #[test]
    fn client_events_reach_only_the_observer_for_their_handle() {
        let log = Rc::new(RefCell::new(Vec::<String>::new()));
        let mut table = ObserverTable::default();
        table.insert(10, client(1, &log));
        table.insert(11, client(2, &log));
        dispatch_gatt_notify(&mut table, "aa", 10, &[1, 2]);
        dispatch_gatt_notify(&mut table, "aa", 12, &[3]);
        dispatch_gatt_characteristic_read(&mut table, "bb", GattStatus::Success, 11, &[9]);
        assert_eq!(
            *log.borrow(),
            vec!["1:notify:aa:10:[1, 2]", "2:char_read:bb:Success:11:[9]"]
        );
    }

    #[test]
    fn client_events_on_a_handle_without_an_observer_are_dropped() {
        let log = Rc::new(RefCell::new(Vec::<String>::new()));
        let mut table: ObserverTable<Box<dyn FlossGattClientObserver>> = ObserverTable::default();
        dispatch_gatt_characteristic_write(&mut table, "aa", GattStatus::Error, 4);
        dispatch_gatt_descriptor_read(&mut table, "aa", GattStatus::Error, 4, &[]);
        dispatch_gatt_descriptor_write(&mut table, "aa", GattStatus::Error, 4);
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn server_execute_write_reaches_every_observer_in_handle_order() {
        let log = Rc::new(RefCell::new(Vec::<String>::new()));
        let mut table = ObserverTable::default();
        table.insert(30, server(3, &log));
        table.insert(7, server(7, &log));
        table.insert(12, server(12, &log));
        dispatch_gatt_server_execute_write(&mut table, "aa", 9, true);
        assert_eq!(
            *log.borrow(),
            vec!["7:exec:aa:9:true", "12:exec:aa:9:true", "3:exec:aa:9:true"]
        );
    }

    #[test]
    fn server_write_request_is_routed_by_its_own_handle() {
        let log = Rc::new(RefCell::new(Vec::<String>::new()));
        let mut table = ObserverTable::default();
        table.insert(5, server(5, &log));
        let request = ServerWriteRequest {
            address: "aa",
            request_id: 2,
            offset: 0,
            length: 1,
            is_prepared_write: false,
            needs_response: true,
            handle: 5,
            value: &[7],
        };
        dispatch_gatt_server_characteristic_write_request(&mut table, &request);
        dispatch_gatt_server_descriptor_write_request(
            &mut table,
            &ServerWriteRequest {
                handle: 6,
                ..request
            },
        );
        dispatch_gatt_server_characteristic_read_request(&mut table, "aa", 3, 0, false, 5);
        assert_eq!(
            *log.borrow(),
            vec!["5:srv_char_write:5:2", "5:srv_char_read:aa:3:0:false:5"]
        );
    }
}
