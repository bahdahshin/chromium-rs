// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A characteristic of a remote GATT service
//! (`BluetoothRemoteGattCharacteristicFloss`).
//!
//! Reads, writes and notification subscriptions go through the GATT manager.
//! The replies to those calls, and the notifications the GATT manager sends
//! later, come back through the methods of [`RemoteCharacteristic`].
//!
//! The C++ class also creates the descriptors of the characteristic, and it
//! is the base class of the device-layer characteristic. Both are outside
//! this slice. The port takes the descriptor operations through
//! [`CccDescriptor`].

use crate::host::GattHost;
use crate::types::{
    device_props, AuthRequired, DbusResult, GattCharacteristic, GattErrorCode, GattStatus,
    GattWriteRequestStatus, Permissions, Properties, Uuid, WriteType,
};

/// Callback of a read. It gets the error, if any, and the value.
pub type ValueCallback = Box<dyn FnOnce(Option<GattErrorCode>, &[u8])>;

/// Callback of a write, a subscription or an unsubscription that succeeds.
pub type DoneCallback = Box<dyn FnOnce()>;

/// Callback of a write, a subscription or an unsubscription that fails.
pub type ErrorCallback = Box<dyn FnOnce(GattErrorCode)>;

/// The write type that the device layer asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceWriteType {
    WithResponse,
    WithoutResponse,
}

/// The Client Characteristic Configuration descriptor of a remote
/// characteristic (`device::BluetoothRemoteGattDescriptor`, Floss form).
///
/// The descriptor is outside this slice. `write_remote_descriptor` writes the
/// value, and it calls `callback` or `error_callback` when the write ends.
pub trait CccDescriptor {
    fn write_remote_descriptor(
        &mut self,
        value: &[u8],
        callback: DoneCallback,
        error_callback: ErrorCallback,
    );
}

/// A write that is waiting for the GATT manager to report its result.
struct PendingWrite {
    callback: DoneCallback,
    error_callback: ErrorCallback,
    /// The written value. It becomes the cached value on success.
    data: Vec<u8>,
}

/// A remote characteristic.
pub struct RemoteCharacteristic {
    /// The last value read or notified.
    cached_data: Vec<u8>,
    /// Reads sent to the GATT manager and not yet answered. C++ checks it
    /// before it accepts a read reply, so it is kept as a signed count.
    num_of_reads_in_progress: i32,
    pending_read_callback: Option<ValueCallback>,
    pending_write: Option<PendingWrite>,
    characteristic: GattCharacteristic,
    device_address: String,
    /// The `GetIdentifier()` of the parent service. The C++ asks the service
    /// for it. The port takes the value as given, since the service is outside
    /// this slice.
    service_identifier: String,
}

impl RemoteCharacteristic {
    /// Creates a remote characteristic. The GATT manager reports the
    /// characteristic, and the caller gives the device address and the parent
    /// service's identifier.
    pub fn new(
        characteristic: GattCharacteristic,
        device_address: String,
        service_identifier: String,
    ) -> Self {
        Self {
            cached_data: Vec::new(),
            num_of_reads_in_progress: 0,
            pending_read_callback: None,
            pending_write: None,
            characteristic,
            device_address,
            service_identifier,
        }
    }

    /// `GetIdentifier()`.
    pub fn identifier(&self) -> String {
        format!(
            "{}/{:04x}",
            self.service_identifier, self.characteristic.instance_id
        )
    }

    pub fn uuid(&self) -> &Uuid {
        &self.characteristic.uuid
    }

    pub fn instance_id(&self) -> i32 {
        self.characteristic.instance_id
    }

    /// `GetValue()`.
    pub fn value(&self) -> &[u8] {
        &self.cached_data
    }

    /// `GetProperties()`: the device-level properties.
    pub fn properties<H: GattHost>(&self, host: &H) -> Properties {
        let (props, _) = host.convert_props_and_perms_from_floss(
            self.characteristic.properties,
            self.characteristic.permissions,
        );
        props
    }

    /// `GetPermissions()`: the device-level permissions.
    pub fn permissions<H: GattHost>(&self, host: &H) -> Permissions {
        let (_, perms) = host.convert_props_and_perms_from_floss(
            self.characteristic.properties,
            self.characteristic.permissions,
        );
        perms
    }

    /// `GetAuthForRead()`.
    pub fn auth_for_read<H: GattHost>(&self, host: &H) -> AuthRequired {
        let props = self.properties(host);
        if props & device_props::PROPERTY_READ_ENCRYPTED_AUTHENTICATED != 0 {
            AuthRequired::ReqMitm
        } else if props & device_props::PROPERTY_READ_ENCRYPTED != 0 {
            AuthRequired::NoMitm
        } else {
            AuthRequired::NoAuth
        }
    }

    /// `GetAuthForWrite()`.
    pub fn auth_for_write<H: GattHost>(&self, host: &H) -> AuthRequired {
        let props = self.properties(host);
        let signed = props & device_props::PROPERTY_AUTHENTICATED_SIGNED_WRITES != 0;
        if props & device_props::PROPERTY_WRITE_ENCRYPTED_AUTHENTICATED != 0 {
            if signed {
                AuthRequired::SignedReqMitm
            } else {
                AuthRequired::ReqMitm
            }
        } else if props & device_props::PROPERTY_WRITE_ENCRYPTED != 0 {
            if signed {
                AuthRequired::SignedNoMitm
            } else {
                AuthRequired::NoMitm
            }
        } else {
            AuthRequired::NoAuth
        }
    }

    /// `ReadRemoteCharacteristic`. The result arrives through `callback`.
    pub fn read_remote_characteristic<H: GattHost>(
        &mut self,
        host: &mut H,
        callback: ValueCallback,
    ) {
        self.num_of_reads_in_progress += 1;
        let auth = self.auth_for_read(&*host);
        let reply =
            host.read_characteristic(&self.device_address, self.characteristic.instance_id, auth);
        self.on_read_characteristic(callback, reply);
    }

    /// `OnReadCharacteristic`: the GATT manager's reply to a read request.
    fn on_read_characteristic(&mut self, callback: ValueCallback, reply: DbusResult<()>) {
        match reply {
            Err(_) => {
                self.num_of_reads_in_progress -= 1;
                callback(Some(GattErrorCode::Failed), &[]);
            }
            Ok(()) => {
                self.pending_read_callback = Some(callback);
            }
        }
    }

    /// `GattCharacteristicRead`: a read result from the GATT manager.
    pub fn gatt_characteristic_read<H: GattHost>(
        &mut self,
        host: &H,
        address: &str,
        status: GattStatus,
        handle: i32,
        data: &[u8],
    ) {
        if handle != self.characteristic.instance_id || address != self.device_address {
            return;
        }
        if self.num_of_reads_in_progress == 0 || self.pending_read_callback.is_none() {
            return;
        }

        self.num_of_reads_in_progress -= 1;

        let Some(callback) = self.pending_read_callback.take() else {
            return;
        };
        if status == GattStatus::Success {
            self.cached_data = data.to_vec();
            callback(None, &self.cached_data);
        } else {
            callback(Some(host.status_to_service_error(status)), &[]);
        }
    }

    /// `WriteRemoteCharacteristicImpl`. Common to all writes.
    fn write_remote_characteristic_impl<H: GattHost>(
        &mut self,
        host: &mut H,
        value: &[u8],
        write_type: WriteType,
        callback: DoneCallback,
        error_callback: ErrorCallback,
    ) {
        let auth = self.auth_for_write(&*host);
        let reply = host.write_characteristic(
            &self.device_address,
            self.characteristic.instance_id,
            write_type,
            auth,
            value,
        );
        self.on_write_characteristic(callback, error_callback, value.to_vec(), reply);
    }

    /// `WriteRemoteCharacteristic`. `kWithResponse` maps to a write with a
    /// response. Any other type maps to a write without one.
    pub fn write_remote_characteristic<H: GattHost>(
        &mut self,
        host: &mut H,
        value: &[u8],
        write_type: DeviceWriteType,
        callback: DoneCallback,
        error_callback: ErrorCallback,
    ) {
        let floss_write_type = match write_type {
            DeviceWriteType::WithResponse => WriteType::Write,
            DeviceWriteType::WithoutResponse => WriteType::WriteNoResponse,
        };
        self.write_remote_characteristic_impl(
            host,
            value,
            floss_write_type,
            callback,
            error_callback,
        );
    }

    /// `DeprecatedWriteRemoteCharacteristic`. Uses a write without response
    /// when the characteristic has that property, and a write otherwise.
    pub fn deprecated_write_remote_characteristic<H: GattHost>(
        &mut self,
        host: &mut H,
        value: &[u8],
        callback: DoneCallback,
        error_callback: ErrorCallback,
    ) {
        let props = self.properties(&*host);
        let write_type = if props & device_props::PROPERTY_WRITE_WITHOUT_RESPONSE != 0 {
            WriteType::WriteNoResponse
        } else {
            WriteType::Write
        };
        self.write_remote_characteristic_impl(host, value, write_type, callback, error_callback);
    }

    /// `OnWriteCharacteristic`: the GATT manager's reply to a write request.
    fn on_write_characteristic(
        &mut self,
        callback: DoneCallback,
        error_callback: ErrorCallback,
        data: Vec<u8>,
        reply: DbusResult<GattWriteRequestStatus>,
    ) {
        match reply {
            Err(_) => error_callback(GattErrorCode::Failed),
            Ok(GattWriteRequestStatus::Success) => {
                self.pending_write = Some(PendingWrite {
                    callback,
                    error_callback,
                    data,
                });
            }
            Ok(status) => {
                let error = if status == GattWriteRequestStatus::Busy {
                    GattErrorCode::InProgress
                } else {
                    GattErrorCode::Failed
                };
                error_callback(error);
            }
        }
    }

    /// `GattCharacteristicWrite`: the result of a write from the GATT manager.
    pub fn gatt_characteristic_write<H: GattHost>(
        &mut self,
        host: &H,
        address: &str,
        status: GattStatus,
        handle: i32,
    ) {
        if handle != self.characteristic.instance_id || address != self.device_address {
            return;
        }

        // Taking the pending write consumes it, as the C++ move does, even
        // when the write fails.
        let Some(pending) = self.pending_write.take() else {
            return;
        };

        if status == GattStatus::Success {
            self.cached_data = pending.data;
            (pending.callback)();
        } else {
            (pending.error_callback)(host.status_to_service_error(status));
        }
    }

    /// `GattNotify`: a value that the GATT manager pushed for this characteristic.
    pub fn gatt_notify<H: GattHost>(
        &mut self,
        host: &mut H,
        address: &str,
        handle: i32,
        data: &[u8],
    ) {
        if handle != self.characteristic.instance_id || address != self.device_address {
            return;
        }
        self.cached_data = data.to_vec();
        self.notify_value_changed(host);
    }

    /// `NotifyValueChanged()`: tells the adapter that the value changed.
    fn notify_value_changed<H: GattHost>(&self, host: &mut H) {
        let identifier = self.identifier();
        host.notify_gatt_characteristic_value_changed(&identifier, &self.cached_data);
    }

    /// `SubscribeToNotifications`, on the non-ChromeOS build. It always uses
    /// notification type `kNotification`, which is value `[1, 0]`.
    pub fn subscribe_to_notifications<H: GattHost>(
        &mut self,
        host: &mut H,
        ccc_descriptor: &mut dyn CccDescriptor,
        callback: DoneCallback,
        error_callback: ErrorCallback,
    ) {
        let value = [1u8, 0u8];
        let reply =
            host.register_for_notification(&self.device_address, self.characteristic.instance_id);
        self.on_register_for_notification(
            host,
            ccc_descriptor,
            &value,
            callback,
            error_callback,
            reply,
        );
    }

    /// `UnsubscribeFromNotifications`. Writes the default CCCD value `[0, 0]`.
    pub fn unsubscribe_from_notifications<H: GattHost>(
        &mut self,
        host: &mut H,
        ccc_descriptor: &mut dyn CccDescriptor,
        callback: DoneCallback,
        error_callback: ErrorCallback,
    ) {
        let value = [0u8, 0u8];
        let reply =
            host.unregister_notification(&self.device_address, self.characteristic.instance_id);
        self.on_register_for_notification(
            host,
            ccc_descriptor,
            &value,
            callback,
            error_callback,
            reply,
        );
    }

    /// `OnRegisterForNotification`: the GATT manager's reply to a register or
    /// unregister request. On success, the CCCD gets `value`.
    fn on_register_for_notification<H: GattHost>(
        &mut self,
        host: &H,
        ccc_descriptor: &mut dyn CccDescriptor,
        value: &[u8],
        callback: DoneCallback,
        error_callback: ErrorCallback,
        reply: DbusResult<GattStatus>,
    ) {
        match reply {
            Ok(GattStatus::Success) => {
                ccc_descriptor.write_remote_descriptor(value, callback, error_callback);
            }
            Ok(status) => error_callback(host.status_to_service_error(status)),
            // A D-Bus error reply has no status to map, so report a generic failure.
            Err(_) => error_callback(GattErrorCode::Failed),
        }
    }
}

impl Drop for RemoteCharacteristic {
    /// Answers the callbacks that are still waiting, with `kUnknown`.
    fn drop(&mut self) {
        if let Some(pending) = self.pending_write.take() {
            (pending.error_callback)(GattErrorCode::Unknown);
        }
        if let Some(callback) = self.pending_read_callback.take() {
            callback(Some(GattErrorCode::Unknown), &[]);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::host::test_support::FakeHost;

    const ADDRESS: &str = "AA:BB:CC:DD:EE:FF";
    const INSTANCE: i32 = 12;

    /// Records what the CCCD was written with, and answers the callback.
    #[derive(Default)]
    struct FakeCcc {
        writes: RefCell<Vec<Vec<u8>>>,
    }

    impl CccDescriptor for FakeCcc {
        fn write_remote_descriptor(
            &mut self,
            value: &[u8],
            callback: DoneCallback,
            _error_callback: ErrorCallback,
        ) {
            self.writes.borrow_mut().push(value.to_vec());
            callback();
        }
    }

    fn characteristic(properties: i32) -> RemoteCharacteristic {
        RemoteCharacteristic::new(
            GattCharacteristic {
                uuid: Uuid::new("00001801-0001-1000-8000-00805f9b34fb"),
                instance_id: INSTANCE,
                properties,
                ..Default::default()
            },
            ADDRESS.to_string(),
            "svc".to_string(),
        )
    }

    /// What a value callback was last called with.
    type ValueSlot = Rc<RefCell<Option<(Option<GattErrorCode>, Vec<u8>)>>>;

    /// A value callback that stores what it was called with.
    fn value_sink() -> (ValueCallback, ValueSlot) {
        let slot: ValueSlot = Rc::new(RefCell::new(None));
        let in_callback = slot.clone();
        let callback: ValueCallback = Box::new(move |error, value: &[u8]| {
            *in_callback.borrow_mut() = Some((error, value.to_vec()));
        });
        (callback, slot)
    }

    /// A done callback and an error callback that record which one ran.
    fn outcome_sinks() -> (DoneCallback, ErrorCallback, Rc<RefCell<Vec<String>>>) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let done_log = log.clone();
        let error_log = log.clone();
        let done: DoneCallback = Box::new(move || done_log.borrow_mut().push("done".into()));
        let error: ErrorCallback = Box::new(move |e: GattErrorCode| {
            error_log.borrow_mut().push(format!("error {e:?}"));
        });
        (done, error, log)
    }

    #[test]
    fn identifier_has_four_digit_hex_instance() {
        let c = characteristic(0);
        assert_eq!(c.identifier(), "svc/000c");
    }

    #[test]
    fn read_reply_then_value_completes_callback_and_caches_value() {
        let mut host = FakeHost::default();
        let mut c = characteristic(0);
        let (callback, slot) = value_sink();
        c.read_remote_characteristic(&mut host, callback);
        assert_eq!(host.read_calls.len(), 1);
        assert_eq!(host.read_calls[0].1, INSTANCE);
        assert!(slot.borrow().is_none());

        c.gatt_characteristic_read(&host, ADDRESS, GattStatus::Success, INSTANCE, &[1, 2]);
        assert_eq!(*slot.borrow(), Some((None, vec![1, 2])));
        assert_eq!(c.value(), &[1, 2]);
    }

    #[test]
    fn read_failure_reply_completes_callback_at_once() {
        let mut host = FakeHost {
            read_reply: Some(Err(crate::types::DbusError)),
            ..Default::default()
        };
        let mut c = characteristic(0);
        let (callback, slot) = value_sink();
        c.read_remote_characteristic(&mut host, callback);
        assert_eq!(*slot.borrow(), Some((Some(GattErrorCode::Failed), vec![])));
    }

    #[test]
    fn read_result_without_pending_read_is_ignored() {
        let host = FakeHost::default();
        let mut c = characteristic(0);
        c.gatt_characteristic_read(&host, ADDRESS, GattStatus::Success, INSTANCE, &[9]);
        assert!(c.value().is_empty());
    }

    #[test]
    fn read_result_for_other_device_or_handle_is_ignored() {
        let mut host = FakeHost::default();
        let mut c = characteristic(0);
        let (callback, slot) = value_sink();
        c.read_remote_characteristic(&mut host, callback);
        c.gatt_characteristic_read(&host, "00:00", GattStatus::Success, INSTANCE, &[9]);
        c.gatt_characteristic_read(&host, ADDRESS, GattStatus::Success, INSTANCE + 1, &[9]);
        assert!(slot.borrow().is_none());
    }

    #[test]
    fn read_error_status_is_mapped_and_value_is_empty() {
        let mut host = FakeHost::default();
        let mut c = characteristic(0);
        let (callback, slot) = value_sink();
        c.read_remote_characteristic(&mut host, callback);
        c.gatt_characteristic_read(&host, ADDRESS, GattStatus::Error, INSTANCE, &[9]);
        assert_eq!(*slot.borrow(), Some((Some(GattErrorCode::Failed), vec![])));
        assert!(c.value().is_empty());
    }

    #[test]
    fn read_auth_follows_encryption_properties() {
        let host = FakeHost::default();
        let encrypted = characteristic(device_props::PROPERTY_READ_ENCRYPTED as i32);
        assert_eq!(encrypted.auth_for_read(&host), AuthRequired::NoMitm);
        let authenticated = characteristic(
            (device_props::PROPERTY_READ_ENCRYPTED
                | device_props::PROPERTY_READ_ENCRYPTED_AUTHENTICATED) as i32,
        );
        assert_eq!(authenticated.auth_for_read(&host), AuthRequired::ReqMitm);
        assert_eq!(characteristic(0).auth_for_read(&host), AuthRequired::NoAuth);
    }

    #[test]
    fn write_auth_follows_encryption_and_signing_properties() {
        let host = FakeHost::default();
        let plain = characteristic(0);
        assert_eq!(plain.auth_for_write(&host), AuthRequired::NoAuth);
        let encrypted = characteristic(device_props::PROPERTY_WRITE_ENCRYPTED as i32);
        assert_eq!(encrypted.auth_for_write(&host), AuthRequired::NoMitm);
        let signed = characteristic(
            (device_props::PROPERTY_WRITE_ENCRYPTED
                | device_props::PROPERTY_AUTHENTICATED_SIGNED_WRITES) as i32,
        );
        assert_eq!(signed.auth_for_write(&host), AuthRequired::SignedNoMitm);
        let mitm = characteristic(
            (device_props::PROPERTY_WRITE_ENCRYPTED_AUTHENTICATED
                | device_props::PROPERTY_AUTHENTICATED_SIGNED_WRITES) as i32,
        );
        assert_eq!(mitm.auth_for_write(&host), AuthRequired::SignedReqMitm);
    }

    #[test]
    fn write_success_reply_then_status_completes_and_caches_written_value() {
        let mut host = FakeHost::default();
        let mut c = characteristic(0);
        let (done, error, log) = outcome_sinks();
        c.write_remote_characteristic(
            &mut host,
            &[3, 4],
            DeviceWriteType::WithResponse,
            done,
            error,
        );
        assert_eq!(host.write_calls[0].2, WriteType::Write);
        assert!(log.borrow().is_empty());
        c.gatt_characteristic_write(&host, ADDRESS, GattStatus::Success, INSTANCE);
        assert_eq!(*log.borrow(), vec!["done".to_string()]);
        assert_eq!(c.value(), &[3, 4]);
    }

    #[test]
    fn write_without_response_type_maps_to_write_no_response() {
        let mut host = FakeHost {
            write_reply: Some(Ok(GattWriteRequestStatus::Success)),
            ..Default::default()
        };
        let mut c = characteristic(0);
        let (done, error, _log) = outcome_sinks();
        c.write_remote_characteristic(
            &mut host,
            &[1],
            DeviceWriteType::WithoutResponse,
            done,
            error,
        );
        assert_eq!(host.write_calls[0].2, WriteType::WriteNoResponse);
    }

    #[test]
    fn deprecated_write_picks_type_from_property() {
        let mut host = FakeHost::default();
        let mut c = characteristic(device_props::PROPERTY_WRITE_WITHOUT_RESPONSE as i32);
        let (done, error, _log) = outcome_sinks();
        c.deprecated_write_remote_characteristic(&mut host, &[1], done, error);
        assert_eq!(host.write_calls[0].2, WriteType::WriteNoResponse);

        let mut host = FakeHost::default();
        let mut plain = characteristic(0);
        let (done, error, _log) = outcome_sinks();
        plain.deprecated_write_remote_characteristic(&mut host, &[1], done, error);
        assert_eq!(host.write_calls[0].2, WriteType::Write);
    }

    #[test]
    fn write_busy_reply_is_in_progress_and_other_status_is_failed() {
        let mut host = FakeHost {
            write_reply: Some(Ok(GattWriteRequestStatus::Busy)),
            ..Default::default()
        };
        let mut c = characteristic(0);
        let (done, error, log) = outcome_sinks();
        c.write_remote_characteristic(&mut host, &[1], DeviceWriteType::WithResponse, done, error);
        assert_eq!(*log.borrow(), vec!["error InProgress".to_string()]);

        let mut host = FakeHost {
            write_reply: Some(Ok(GattWriteRequestStatus::Fail)),
            ..Default::default()
        };
        let (done, error, log) = outcome_sinks();
        c.write_remote_characteristic(&mut host, &[1], DeviceWriteType::WithResponse, done, error);
        assert_eq!(*log.borrow(), vec!["error Failed".to_string()]);
    }

    #[test]
    fn write_dbus_error_is_failed_and_write_result_is_not_cached() {
        let mut host = FakeHost {
            write_reply: Some(Err(crate::types::DbusError)),
            ..Default::default()
        };
        let mut c = characteristic(0);
        let (done, error, log) = outcome_sinks();
        c.write_remote_characteristic(&mut host, &[1], DeviceWriteType::WithResponse, done, error);
        assert_eq!(*log.borrow(), vec!["error Failed".to_string()]);
        c.gatt_characteristic_write(&host, ADDRESS, GattStatus::Success, INSTANCE);
        assert_eq!(log.borrow().len(), 1);
        assert!(c.value().is_empty());
    }

    #[test]
    fn write_failure_status_maps_error_and_consumes_pending_write() {
        let mut host = FakeHost::default();
        let mut c = characteristic(0);
        let (done, error, log) = outcome_sinks();
        c.write_remote_characteristic(&mut host, &[1], DeviceWriteType::WithResponse, done, error);
        c.gatt_characteristic_write(&host, ADDRESS, GattStatus::Error, INSTANCE);
        assert_eq!(*log.borrow(), vec!["error Failed".to_string()]);
        // The pending write is gone, so a second result does nothing.
        c.gatt_characteristic_write(&host, ADDRESS, GattStatus::Success, INSTANCE);
        assert_eq!(log.borrow().len(), 1);
        assert!(c.value().is_empty());
    }

    #[test]
    fn notify_caches_value_and_tells_adapter() {
        let mut host = FakeHost::default();
        let mut c = characteristic(0);
        c.gatt_notify(&mut host, ADDRESS, INSTANCE, &[7, 8]);
        assert_eq!(c.value(), &[7, 8]);
        assert_eq!(
            host.remote_notifications,
            vec![("svc/000c".to_string(), vec![7, 8])]
        );
        c.gatt_notify(&mut host, ADDRESS, INSTANCE + 1, &[1]);
        assert_eq!(host.remote_notifications.len(), 1);
    }

    #[test]
    fn subscribe_writes_notification_value_to_ccc_on_success() {
        let mut host = FakeHost::default();
        let mut c = characteristic(0);
        let mut ccc = FakeCcc::default();
        let (done, error, log) = outcome_sinks();
        c.subscribe_to_notifications(&mut host, &mut ccc, done, error);
        assert_eq!(host.register_calls, vec![(ADDRESS.to_string(), INSTANCE)]);
        assert_eq!(*ccc.writes.borrow(), vec![vec![1u8, 0u8]]);
        assert_eq!(*log.borrow(), vec!["done".to_string()]);
    }

    #[test]
    fn unsubscribe_writes_default_value_to_ccc() {
        let mut host = FakeHost::default();
        let mut c = characteristic(0);
        let mut ccc = FakeCcc::default();
        let (done, error, log) = outcome_sinks();
        c.unsubscribe_from_notifications(&mut host, &mut ccc, done, error);
        assert_eq!(host.unregister_calls, vec![(ADDRESS.to_string(), INSTANCE)]);
        assert_eq!(*ccc.writes.borrow(), vec![vec![0u8, 0u8]]);
        assert_eq!(*log.borrow(), vec!["done".to_string()]);
    }

    #[test]
    fn subscribe_status_failure_reports_mapped_error_and_skips_ccc() {
        let mut host = FakeHost {
            register_reply: Some(Ok(GattStatus::Busy)),
            ..Default::default()
        };
        let mut c = characteristic(0);
        let mut ccc = FakeCcc::default();
        let (done, error, log) = outcome_sinks();
        c.subscribe_to_notifications(&mut host, &mut ccc, done, error);
        assert!(ccc.writes.borrow().is_empty());
        assert_eq!(*log.borrow(), vec!["error InProgress".to_string()]);
    }

    #[test]
    fn subscribe_dbus_error_reports_failed_and_skips_ccc() {
        let mut host = FakeHost {
            register_reply: Some(Err(crate::types::DbusError)),
            ..Default::default()
        };
        let mut c = characteristic(0);
        let mut ccc = FakeCcc::default();
        let (done, error, log) = outcome_sinks();
        c.subscribe_to_notifications(&mut host, &mut ccc, done, error);
        assert!(ccc.writes.borrow().is_empty());
        assert_eq!(*log.borrow(), vec!["error Failed".to_string()]);
    }

    #[test]
    fn dropping_with_pending_write_reports_unknown() {
        let mut host = FakeHost::default();
        let mut c = characteristic(0);
        let (done, error, log) = outcome_sinks();
        c.write_remote_characteristic(&mut host, &[1], DeviceWriteType::WithResponse, done, error);
        drop(c);
        assert_eq!(*log.borrow(), vec!["error Unknown".to_string()]);
    }

    #[test]
    fn dropping_with_pending_read_reports_unknown() {
        let mut host = FakeHost::default();
        let mut c = characteristic(0);
        let (callback, slot) = value_sink();
        c.read_remote_characteristic(&mut host, callback);
        drop(c);
        assert_eq!(*slot.borrow(), Some((Some(GattErrorCode::Unknown), vec![])));
    }

    #[test]
    fn permissions_come_from_the_host_conversion() {
        let host = FakeHost::default();
        let c = RemoteCharacteristic::new(
            GattCharacteristic {
                permissions: 5,
                ..Default::default()
            },
            ADDRESS.to_string(),
            "svc".to_string(),
        );
        let perms: Permissions = c.permissions(&host);
        assert_eq!(perms, 5);
    }
}
