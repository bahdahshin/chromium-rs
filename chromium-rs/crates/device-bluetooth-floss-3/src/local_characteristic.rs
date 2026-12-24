// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A characteristic of a local GATT service
//! (`BluetoothLocalGattCharacteristicFloss`).
//!
//! The characteristic answers one read or write request at a time. It also
//! keeps the set of remote devices that have a prepared write waiting for an
//! execute or abort, and it clears that set when the device disconnects.

use std::collections::BTreeSet;

use crate::host::{GattHost, LocalGattDelegate, NotificationStatus, ReadResult};
use crate::local_descriptor::{LocalDescriptor, ParentCharacteristic};
use crate::types::{
    floss_props, new_instance_id, AttrId, GattCharacteristic, GattErrorCode, GattRequest,
    GattService, GattStatus, NotificationType, Permissions, Properties, Uuid, CCCD_UUID,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingKind {
    Read,
    Write {
        needs_response: bool,
        is_prepared_write: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Pending {
    request: GattRequest,
    kind: PendingKind,
    /// The request value, sent back with a write response.
    value: Vec<u8>,
}

/// A local characteristic.
///
/// The properties and permissions are kept in Floss form, as the C++ keeps
/// them. The conversion to device form happens in [`LocalCharacteristic::properties`]
/// and [`LocalCharacteristic::permissions`].
#[derive(Debug)]
pub struct LocalCharacteristic {
    pending: Option<Pending>,
    uuid: Uuid,
    properties: i32,
    permissions: i32,
    client_instance_id: u32,
    floss_instance_id: i32,
    index: usize,
    descriptors: Vec<LocalDescriptor>,
    devices_with_pending_prepared_writes: BTreeSet<String>,
}

impl LocalCharacteristic {
    /// Creates a characteristic. `properties` and `permissions` are in Floss
    /// form.
    pub fn new(uuid: Uuid, properties: i32, permissions: i32) -> Self {
        Self {
            pending: None,
            uuid,
            properties,
            permissions,
            client_instance_id: new_instance_id(),
            floss_instance_id: -1,
            index: 0,
            descriptors: Vec::new(),
            devices_with_pending_prepared_writes: BTreeSet::new(),
        }
    }

    /// Sets the index of this characteristic in its service.
    pub(crate) fn set_index(&mut self, index: usize) {
        self.index = index;
    }

    /// `AddDescriptor`. Returns the index of the new descriptor.
    pub fn add_descriptor(&mut self, mut descriptor: LocalDescriptor) -> usize {
        let index = self.descriptors.len();
        descriptor.set_index(index);
        self.descriptors.push(descriptor);
        index
    }

    pub fn descriptors(&self) -> &[LocalDescriptor] {
        &self.descriptors
    }

    pub fn descriptors_mut(&mut self) -> &mut [LocalDescriptor] {
        &mut self.descriptors
    }

    pub fn uuid(&self) -> &Uuid {
        &self.uuid
    }

    pub fn client_instance_id(&self) -> u32 {
        self.client_instance_id
    }

    pub fn instance_id(&self) -> i32 {
        self.floss_instance_id
    }

    /// `GetProperties()`: the device-level properties.
    pub fn properties<H: GattHost>(&self, host: &H) -> Properties {
        let (props, _) = host.convert_props_and_perms_from_floss(self.properties, self.permissions);
        props
    }

    /// `GetPermissions()`: the device-level permissions.
    pub fn permissions<H: GattHost>(&self, host: &H) -> Permissions {
        let (_, perms) = host.convert_props_and_perms_from_floss(self.properties, self.permissions);
        perms
    }

    /// `GetIdentifier()`. `adapter_address` is the adapter's address.
    pub fn identifier(&self, adapter_address: &str) -> String {
        format!(
            "{}-{}/{:04x}",
            adapter_address,
            self.uuid.value(),
            self.client_instance_id
        )
    }

    /// `ToGattCharacteristic()`.
    ///
    /// C++ leaves `instance_id`, `key_size` and `write_type` unset here. The
    /// port sets them to zero or to `None`.
    pub fn to_gatt_characteristic(&self) -> GattCharacteristic {
        GattCharacteristic {
            uuid: self.uuid.clone(),
            instance_id: 0,
            properties: self.properties,
            permissions: self.permissions,
            key_size: 0,
            write_type: None,
            descriptors: self
                .descriptors
                .iter()
                .map(LocalDescriptor::to_gatt_descriptor)
                .collect(),
        }
    }

    /// `ResolveInstanceId()`. Takes the characteristic's floss id from the
    /// service that the GATT manager created. Returns the new handle, which
    /// the service then registers. Returns `None` when the service has no
    /// characteristic at this index.
    pub fn resolve_instance_id(&mut self, service: &GattService) -> Option<i32> {
        let characteristic = service.characteristics.get(self.index)?;
        self.floss_instance_id = characteristic.instance_id;
        Some(self.floss_instance_id)
    }

    fn attr_id(&self) -> AttrId {
        AttrId {
            client_instance_id: self.client_instance_id,
            floss_instance_id: self.floss_instance_id,
        }
    }

    /// `NotifyValueChanged`. The device argument is not used, as in C++.
    pub fn notify_value_changed<H: GattHost>(
        &self,
        host: &mut H,
        new_value: &[u8],
        indicate: bool,
    ) -> NotificationStatus {
        if indicate && (self.properties & floss_props::GATT_CHAR_PROP_BIT_INDICATE) == 0 {
            return NotificationStatus::IndicatePropertyNotSet;
        }
        if !indicate && (self.properties & floss_props::GATT_CHAR_PROP_BIT_NOTIFY) == 0 {
            return NotificationStatus::NotifyPropertyNotSet;
        }
        let identifier = self.identifier(&host.adapter_address());
        if host.send_value_changed(&identifier, new_value) {
            NotificationStatus::Success
        } else {
            NotificationStatus::ServiceNotRegistered
        }
    }

    /// `CccdNotificationType()`: the notification type of the first CCCD.
    pub fn cccd_notification_type(&self) -> NotificationType {
        for descriptor in &self.descriptors {
            if descriptor.uuid().value() == CCCD_UUID {
                return descriptor.cccd_notification_type();
            }
        }
        // C++ logs a warning here when no CCCD exists.
        NotificationType::None
    }

    /// Handles a read request from a remote device. The service routes the
    /// request by handle. `is_long` is not used, as in C++.
    pub fn gatt_server_characteristic_read_request<H: GattHost>(
        &mut self,
        host: &mut H,
        delegate: Option<&dyn LocalGattDelegate<H::Device>>,
        address: &str,
        request_id: i32,
        offset: i32,
    ) {
        if self.pending.is_some() {
            host.send_response(address, request_id, GattStatus::Busy, offset, &[]);
            return;
        }

        let Some(delegate) = delegate else {
            host.send_response(address, request_id, GattStatus::Error, offset, &[]);
            return;
        };

        let Some(device) = host.get_device(address) else {
            host.send_response(address, request_id, GattStatus::Error, offset, &[]);
            return;
        };

        self.pending = Some(Pending {
            request: GattRequest {
                address: address.to_string(),
                request_id,
                offset,
            },
            kind: PendingKind::Read,
            value: Vec::new(),
        });
        host.arm_response_timer(self.client_instance_id);

        if let Some(result) =
            delegate.on_characteristic_read_request(&device, self.attr_id(), offset)
        {
            self.on_read_request_callback(host, request_id, result);
        }
    }

    /// Runs when the delegate answers a read request, or when the response
    /// timer expires with an error.
    pub fn on_read_request_callback<H: GattHost>(
        &mut self,
        host: &mut H,
        request_id: i32,
        result: ReadResult,
    ) {
        let Some(pending) = self.pending.as_ref() else {
            return;
        };
        if pending.request.request_id != request_id {
            return;
        }
        let request = pending.request.clone();

        host.disarm_response_timer(self.client_instance_id);

        let status = match result.error {
            Some(error) => host.service_error_to_status(error),
            None => GattStatus::Success,
        };
        host.send_response(
            &request.address,
            request_id,
            status,
            request.offset,
            &result.value,
        );
        self.pending = None;
    }

    /// Handles a write request from a remote device. A prepared write goes to
    /// the delegate's prepare path. Any other write goes to its write path.
    #[allow(clippy::too_many_arguments)]
    pub fn gatt_server_characteristic_write_request<H: GattHost>(
        &mut self,
        host: &mut H,
        delegate: Option<&dyn LocalGattDelegate<H::Device>>,
        address: &str,
        request_id: i32,
        offset: i32,
        is_prepared_write: bool,
        needs_response: bool,
        value: Vec<u8>,
    ) {
        if self.pending.is_some() {
            if needs_response {
                host.send_response(address, request_id, GattStatus::Busy, offset, &value);
            }
            return;
        }

        let Some(delegate) = delegate else {
            if needs_response {
                host.send_response(address, request_id, GattStatus::Error, offset, &value);
            }
            return;
        };

        let Some(device) = host.get_device(address) else {
            if needs_response {
                host.send_response(address, request_id, GattStatus::Error, offset, &value);
            }
            return;
        };

        self.pending = Some(Pending {
            request: GattRequest {
                address: address.to_string(),
                request_id,
                offset,
            },
            kind: PendingKind::Write {
                needs_response,
                is_prepared_write,
            },
            value: value.clone(),
        });
        host.arm_response_timer(self.client_instance_id);

        let outcome = if is_prepared_write {
            delegate.on_characteristic_prepare_write_request(
                &device,
                self.attr_id(),
                &value,
                offset,
                true,
            )
        } else {
            delegate.on_characteristic_write_request(&device, self.attr_id(), &value, offset)
        };
        if let Some(success) = outcome {
            self.on_write_request_callback(
                host,
                request_id,
                needs_response,
                is_prepared_write,
                success,
            );
        }
    }

    /// Runs when the delegate answers a write request, or when the response
    /// timer expires (`success` is false then).
    pub fn on_write_request_callback<H: GattHost>(
        &mut self,
        host: &mut H,
        request_id: i32,
        needs_response: bool,
        is_prepared_write: bool,
        success: bool,
    ) {
        let Some(pending) = self.pending.as_ref() else {
            return;
        };
        if pending.request.request_id != request_id {
            return;
        }
        let request = pending.request.clone();
        let value = pending.value.clone();

        host.disarm_response_timer(self.client_instance_id);

        if success && is_prepared_write {
            self.devices_with_pending_prepared_writes
                .insert(request.address.clone());
        }

        if !needs_response {
            self.pending = None;
            return;
        }
        let status = if success {
            GattStatus::Success
        } else {
            GattStatus::Error
        };
        host.send_response(&request.address, request_id, status, request.offset, &value);
        self.pending = None;
    }

    /// Runs when the response timer of this characteristic expires. The
    /// pending request is answered with an error.
    pub fn on_response_timeout<H: GattHost>(&mut self, host: &mut H) {
        let Some(pending) = self.pending.as_ref() else {
            return;
        };
        let request_id = pending.request.request_id;
        match pending.kind {
            PendingKind::Read => self.on_read_request_callback(
                host,
                request_id,
                ReadResult {
                    error: Some(GattErrorCode::Failed),
                    value: Vec::new(),
                },
            ),
            PendingKind::Write {
                needs_response,
                is_prepared_write,
            } => self.on_write_request_callback(
                host,
                request_id,
                needs_response,
                is_prepared_write,
                false,
            ),
        }
    }

    /// Handles an execute or abort of a prepared write from a remote device.
    ///
    /// Nothing is sent when the device has no prepared write pending here.
    /// The service calls this for every characteristic, so only the one that
    /// holds the prepared write answers.
    pub fn gatt_server_execute_write<H: GattHost>(
        &mut self,
        host: &mut H,
        delegate: Option<&dyn LocalGattDelegate<H::Device>>,
        address: &str,
        request_id: i32,
        execute_write: bool,
    ) {
        if !self.devices_with_pending_prepared_writes.contains(address) {
            return;
        }

        self.devices_with_pending_prepared_writes.remove(address);

        if !execute_write {
            // Abort: the pending state is already cleared, so answer success.
            host.send_response(address, request_id, GattStatus::Success, 0, &[]);
            return;
        }

        if self.pending.is_some() {
            host.send_response(address, request_id, GattStatus::Busy, 0, &[]);
            return;
        }

        let Some(delegate) = delegate else {
            host.send_response(address, request_id, GattStatus::Error, 0, &[]);
            return;
        };

        let Some(device) = host.get_device(address) else {
            host.send_response(address, request_id, GattStatus::Error, 0, &[]);
            return;
        };

        self.pending = Some(Pending {
            request: GattRequest {
                address: address.to_string(),
                request_id,
                offset: 0,
            },
            kind: PendingKind::Write {
                needs_response: true,
                is_prepared_write: false,
            },
            value: Vec::new(),
        });
        host.arm_response_timer(self.client_instance_id);

        if let Some(success) =
            delegate.on_characteristic_prepare_write_request(&device, self.attr_id(), &[], 0, false)
        {
            self.on_write_request_callback(host, request_id, true, false, success);
        }
    }

    /// Drops the prepared writes of a device that disconnected, so that the
    /// set does not grow without bound. Connection events for other states
    /// are ignored.
    pub fn gatt_server_connection_state(&mut self, connected: bool, address: &str) {
        if !connected {
            self.devices_with_pending_prepared_writes.remove(address);
        }
    }

    /// The devices that have a prepared write waiting for an execute or abort.
    pub fn devices_with_pending_prepared_writes(&self) -> &BTreeSet<String> {
        &self.devices_with_pending_prepared_writes
    }

    /// The parent view that a descriptor needs for CCCD handling.
    pub(crate) fn parent_view<H: GattHost>(&self, host: &H) -> ParentCharacteristic {
        ParentCharacteristic {
            attr: self.attr_id(),
            device_properties: self.properties(host),
        }
    }

    /// The characteristic's descriptors, for the service's request routing.
    pub(crate) fn descriptor_mut(&mut self, index: usize) -> Option<&mut LocalDescriptor> {
        self.descriptors.get_mut(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::test_support::{FakeDelegate, FakeHost};

    fn characteristic(properties: i32) -> LocalCharacteristic {
        let mut c = LocalCharacteristic::new(
            Uuid::new("00001801-0001-1000-8000-00805f9b34fb"),
            properties,
            0,
        );
        c.floss_instance_id = 20;
        c
    }

    #[test]
    fn notify_requires_the_notify_property() {
        let mut host = FakeHost::default();
        let c = characteristic(0);
        assert_eq!(
            c.notify_value_changed(&mut host, &[1], false),
            NotificationStatus::NotifyPropertyNotSet
        );
        assert_eq!(
            c.notify_value_changed(&mut host, &[1], true),
            NotificationStatus::IndicatePropertyNotSet
        );
        assert!(host.value_changed.is_empty());
    }

    #[test]
    fn notify_reports_unregistered_service() {
        let mut host = FakeHost::default();
        let c = characteristic(floss_props::GATT_CHAR_PROP_BIT_NOTIFY);
        assert_eq!(
            c.notify_value_changed(&mut host, &[1, 2], false),
            NotificationStatus::ServiceNotRegistered
        );
        host.send_value_changed_result = true;
        assert_eq!(
            c.notify_value_changed(&mut host, &[1, 2], false),
            NotificationStatus::Success
        );
        assert_eq!(host.value_changed.len(), 2);
        assert_eq!(host.value_changed[1].1, vec![1, 2]);
    }

    #[test]
    fn identifier_has_four_digit_hex_client_id() {
        let c = characteristic(0);
        let expected = format!(
            "AA-00001801-0001-1000-8000-00805f9b34fb/{:04x}",
            c.client_instance_id()
        );
        assert_eq!(c.identifier("AA"), expected);
    }

    #[test]
    fn read_request_is_answered_by_delegate_and_timer_is_stopped() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate {
            read_answer: Some(ReadResult {
                error: Some(GattErrorCode::InProgress),
                value: vec![4],
            }),
            ..Default::default()
        };
        let mut c = characteristic(0);
        c.gatt_server_characteristic_read_request(&mut host, Some(&delegate), "AA", 3, 1);
        assert_eq!(host.sent.len(), 1);
        // The host maps InProgress to Busy. The value is still sent.
        assert_eq!(host.sent[0].status, GattStatus::Busy);
        assert_eq!(host.sent[0].value, vec![4]);
        assert!(host.armed.is_empty());
    }

    #[test]
    fn read_timeout_answers_failed_with_empty_value() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate::default();
        let mut c = characteristic(0);
        c.gatt_server_characteristic_read_request(&mut host, Some(&delegate), "AA", 3, 0);
        assert!(host.sent.is_empty());
        assert_eq!(host.armed, vec![c.client_instance_id()]);
        c.on_response_timeout(&mut host);
        assert_eq!(host.sent.len(), 1);
        assert_eq!(host.sent[0].status, GattStatus::Error);
        assert!(host.sent[0].value.is_empty());
    }

    #[test]
    fn read_while_pending_is_busy_and_read_without_delegate_is_error() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate::default();
        let mut c = characteristic(0);
        c.gatt_server_characteristic_read_request(&mut host, Some(&delegate), "AA", 1, 0);
        c.gatt_server_characteristic_read_request(&mut host, Some(&delegate), "AA", 2, 0);
        assert_eq!(host.sent[0].status, GattStatus::Busy);

        let mut other = characteristic(0);
        other.gatt_server_characteristic_read_request(&mut host, None, "AA", 5, 0);
        assert_eq!(host.sent[1].status, GattStatus::Error);
    }

    #[test]
    fn plain_write_answered_later_is_sent_with_request_value() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate::default();
        let mut c = characteristic(0);
        c.gatt_server_characteristic_write_request(
            &mut host,
            Some(&delegate),
            "AA",
            8,
            2,
            false,
            true,
            vec![6, 6],
        );
        assert!(host.sent.is_empty());
        c.on_write_request_callback(&mut host, 8, true, false, true);
        assert_eq!(host.sent[0].status, GattStatus::Success);
        assert_eq!(host.sent[0].value, vec![6, 6]);
        assert_eq!(host.sent[0].offset, 2);
        assert!(c.devices_with_pending_prepared_writes().is_empty());
    }

    #[test]
    fn prepared_write_success_queues_device_until_execute() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate {
            write_answer: Some(true),
            ..Default::default()
        };
        let mut c = characteristic(0);
        c.gatt_server_characteristic_write_request(
            &mut host,
            Some(&delegate),
            "AA",
            4,
            0,
            true,
            true,
            vec![1],
        );
        assert_eq!(host.sent[0].status, GattStatus::Success);
        assert!(c.devices_with_pending_prepared_writes().contains("AA"));
        assert_eq!(
            *delegate.events.borrow(),
            vec!["char_prepare AA 20 0 [1] true".to_string()]
        );
    }

    #[test]
    fn execute_write_without_queued_write_sends_nothing() {
        let mut host = FakeHost::default();
        let delegate = FakeDelegate::default();
        let mut c = characteristic(0);
        c.gatt_server_execute_write(&mut host, Some(&delegate), "AA", 9, true);
        assert!(host.sent.is_empty());
        assert!(delegate.events.borrow().is_empty());
    }

    #[test]
    fn abort_clears_queued_write_and_answers_success() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate {
            write_answer: Some(true),
            ..Default::default()
        };
        let mut c = characteristic(0);
        c.gatt_server_characteristic_write_request(
            &mut host,
            Some(&delegate),
            "AA",
            4,
            0,
            true,
            true,
            vec![1],
        );
        assert_eq!(host.sent[0].status, GattStatus::Success);
        c.gatt_server_execute_write(&mut host, Some(&delegate), "AA", 5, false);
        assert_eq!(host.sent[1].status, GattStatus::Success);
        assert_eq!(host.sent[1].request_id, 5);
        assert!(c.devices_with_pending_prepared_writes().is_empty());
    }

    #[test]
    fn failed_execute_calls_prepare_path_with_no_value_and_answers_error() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let queueing = FakeDelegate {
            write_answer: Some(true),
            ..Default::default()
        };
        let mut c = characteristic(0);
        // No response is wanted for the queued write, so nothing is sent yet.
        c.gatt_server_characteristic_write_request(
            &mut host,
            Some(&queueing),
            "AA",
            4,
            0,
            true,
            false,
            vec![1],
        );
        assert!(host.sent.is_empty());

        let executing = FakeDelegate {
            write_answer: Some(false),
            ..Default::default()
        };
        c.gatt_server_execute_write(&mut host, Some(&executing), "AA", 6, true);
        assert_eq!(
            *executing.events.borrow(),
            vec!["char_prepare AA 20 0 [] false".to_string()]
        );
        assert_eq!(host.sent.len(), 1);
        assert_eq!(host.sent[0].status, GattStatus::Error);
        assert_eq!(host.sent[0].request_id, 6);
        assert!(host.sent[0].value.is_empty());
        assert!(c.devices_with_pending_prepared_writes().is_empty());
    }

    #[test]
    fn disconnect_clears_prepared_writes_for_that_device_only() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        host.add_device("BB");
        let delegate = FakeDelegate {
            write_answer: Some(true),
            ..Default::default()
        };
        let mut c = characteristic(0);
        for (id, address) in [(1, "AA"), (2, "BB")] {
            c.gatt_server_characteristic_write_request(
                &mut host,
                Some(&delegate),
                address,
                id,
                0,
                true,
                false,
                vec![],
            );
            c.on_write_request_callback(&mut host, id, false, true, true);
        }
        c.gatt_server_connection_state(false, "AA");
        let left: Vec<&String> = c.devices_with_pending_prepared_writes().iter().collect();
        assert_eq!(left, vec!["BB"]);
        // Connecting does not clear anything.
        c.gatt_server_connection_state(true, "BB");
        assert_eq!(c.devices_with_pending_prepared_writes().len(), 1);
    }

    #[test]
    fn cccd_notification_type_comes_from_first_cccd() {
        let mut c = characteristic(0);
        assert_eq!(c.cccd_notification_type(), NotificationType::None);
        let mut cccd = LocalDescriptor::new(Uuid::new(CCCD_UUID), 2);
        cccd.set_index(0);
        c.add_descriptor(cccd);
        assert_eq!(c.cccd_notification_type(), NotificationType::None);
    }

    #[test]
    fn resolve_instance_id_reads_service_characteristic_at_index() {
        let mut c = characteristic(0);
        c.set_index(0);
        let service = GattService {
            characteristics: vec![GattCharacteristic {
                instance_id: 33,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(c.resolve_instance_id(&service), Some(33));
        assert_eq!(c.instance_id(), 33);
    }
}
