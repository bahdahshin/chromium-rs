// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A descriptor of a local GATT service (`BluetoothLocalGattDescriptorFloss`).
//!
//! The descriptor answers one read or write request at a time. It also reads
//! the Client Characteristic Configuration (CCCD) value and turns it into a
//! notification or indication start or stop call on the delegate.

use crate::host::{GattHost, LocalGattDelegate, ReadResult};
use crate::types::{
    device_props, new_instance_id, AttrId, GattCharacteristic, GattDescriptor, GattErrorCode,
    GattRequest, GattStatus, NotificationType, Permissions, Uuid, CCCD_UUID,
};

/// The parent characteristic, as a descriptor needs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParentCharacteristic {
    pub attr: AttrId,
    /// The parent's device-level properties (`GetProperties()`).
    pub device_properties: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingKind {
    Read,
    Write { needs_response: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Pending {
    request: GattRequest,
    kind: PendingKind,
    /// The request value, sent back with a write response.
    value: Vec<u8>,
}

/// A local descriptor.
///
/// Ids come from the process-wide counter when the descriptor is created, as
/// in C++. The floss id is set when the service resolves its handles.
#[derive(Debug)]
pub struct LocalDescriptor {
    cccd_type: NotificationType,
    pending: Option<Pending>,
    uuid: Uuid,
    permissions: i32,
    client_instance_id: u32,
    floss_instance_id: i32,
    index: usize,
}

impl LocalDescriptor {
    /// Creates a descriptor. `permissions` are already in Floss form.
    pub fn new(uuid: Uuid, permissions: i32) -> Self {
        Self {
            cccd_type: NotificationType::None,
            pending: None,
            uuid,
            permissions,
            client_instance_id: new_instance_id(),
            floss_instance_id: -1,
            index: 0,
        }
    }

    /// Sets the index of this descriptor in its characteristic.
    pub(crate) fn set_index(&mut self, index: usize) {
        self.index = index;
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

    /// The notification type that the last CCCD write set.
    pub fn cccd_notification_type(&self) -> NotificationType {
        self.cccd_type
    }

    /// `GetPermissions()`: the device-level permissions.
    pub fn permissions<H: GattHost>(&self, host: &H) -> Permissions {
        let (_, perms) = host.convert_props_and_perms_from_floss(0, self.permissions);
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

    /// `ToGattDescriptor()`.
    pub fn to_gatt_descriptor(&self) -> GattDescriptor {
        GattDescriptor {
            uuid: self.uuid.clone(),
            instance_id: self.floss_instance_id,
            permissions: self.permissions,
        }
    }

    /// `ResolveInstanceId()`. Takes the descriptor's floss id from the
    /// characteristic that the GATT manager created. Returns the new handle,
    /// which the service then registers. Returns `None` when the characteristic
    /// has no descriptor at this index.
    pub fn resolve_instance_id(&mut self, characteristic: &GattCharacteristic) -> Option<i32> {
        let descriptor = characteristic.descriptors.get(self.index)?;
        self.floss_instance_id = descriptor.instance_id;
        Some(self.floss_instance_id)
    }

    fn attr_id(&self) -> AttrId {
        AttrId {
            client_instance_id: self.client_instance_id,
            floss_instance_id: self.floss_instance_id,
        }
    }

    /// Handles a read request from a remote device. `delegate` is `None` when
    /// the service has no delegate.
    ///
    /// `is_long` and the handle are not used here. The service routes the
    /// request by handle, and C++ ignores `is_long` too.
    pub fn gatt_server_descriptor_read_request<H: GattHost>(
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

        if let Some(result) = delegate.on_descriptor_read_request(&device, self.attr_id(), offset) {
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
            // The request was already answered.
            return;
        };
        if pending.request.request_id != request_id {
            // A stale response for a request that timed out.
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

    /// Handles a write request from a remote device. The CCCD is handled
    /// here. Other descriptors pass the request to the delegate.
    #[allow(clippy::too_many_arguments)]
    pub fn gatt_server_descriptor_write_request<H: GattHost>(
        &mut self,
        host: &mut H,
        delegate: Option<&dyn LocalGattDelegate<H::Device>>,
        parent: ParentCharacteristic,
        address: &str,
        request_id: i32,
        offset: i32,
        is_prepared_write: bool,
        needs_response: bool,
        value: Vec<u8>,
    ) {
        if is_prepared_write {
            // Prepared writes are not supported for descriptors.
            if needs_response {
                host.send_response(
                    address,
                    request_id,
                    GattStatus::ReqNotSupported,
                    offset,
                    &value,
                );
            }
            return;
        }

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

        if self.uuid.value() == CCCD_UUID {
            let status = self.handle_ccc_descriptor(host, delegate, parent, address, &value);
            if needs_response {
                host.send_response(address, request_id, status, offset, &value);
            }
            return;
        }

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
            kind: PendingKind::Write { needs_response },
            value: value.clone(),
        });
        host.arm_response_timer(self.client_instance_id);

        if let Some(success) =
            delegate.on_descriptor_write_request(&device, self.attr_id(), &value, offset)
        {
            self.on_write_request_callback(host, request_id, needs_response, success);
        }
    }

    /// Runs when the delegate answers a write request, or when the response
    /// timer expires (`success` is false then).
    pub fn on_write_request_callback<H: GattHost>(
        &mut self,
        host: &mut H,
        request_id: i32,
        needs_response: bool,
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

    /// Runs when the response timer of this descriptor expires. The pending
    /// request is answered with an error.
    pub fn on_response_timeout<H: GattHost>(&mut self, host: &mut H) {
        let Some(pending) = self.pending.as_ref() else {
            return;
        };
        let request_id = pending.request.request_id;
        match pending.kind {
            PendingKind::Read => {
                self.on_read_request_callback(
                    host,
                    request_id,
                    ReadResult {
                        error: Some(GattErrorCode::Failed),
                        value: Vec::new(),
                    },
                );
            }
            PendingKind::Write { needs_response } => {
                self.on_write_request_callback(host, request_id, needs_response, false);
            }
        }
    }

    /// `HandleCccDescriptor`: applies a CCCD value and reports the change to
    /// the delegate.
    fn handle_ccc_descriptor<H: GattHost>(
        &mut self,
        host: &mut H,
        delegate: &dyn LocalGattDelegate<H::Device>,
        parent: ParentCharacteristic,
        address: &str,
        value: &[u8],
    ) -> GattStatus {
        let Some(device) = host.get_device(address) else {
            return GattStatus::Error;
        };

        let [low, high] = value else {
            return GattStatus::CccCfgErr;
        };
        let notification_type = (u16::from(*high) << 8) + u16::from(*low);

        let properties = parent.device_properties;
        match notification_type {
            0 => {
                self.cccd_type = NotificationType::None;
                delegate.on_notifications_stop(&device, parent.attr);
            }
            1 => {
                if properties & device_props::PROPERTY_NOTIFY == 0 {
                    return GattStatus::CccCfgErr;
                }
                self.cccd_type = NotificationType::Notification;
                delegate.on_notifications_start(&device, self.cccd_type, parent.attr);
            }
            2 => {
                if properties & device_props::PROPERTY_INDICATE == 0 {
                    return GattStatus::CccCfgErr;
                }
                self.cccd_type = NotificationType::Indication;
                delegate.on_notifications_start(&device, self.cccd_type, parent.attr);
            }
            _ => return GattStatus::CccCfgErr,
        }
        GattStatus::Success
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::test_support::{FakeDelegate, FakeHost};

    fn parent(properties: u32) -> ParentCharacteristic {
        ParentCharacteristic {
            attr: AttrId {
                client_instance_id: 900,
                floss_instance_id: 40,
            },
            device_properties: properties,
        }
    }

    fn descriptor(uuid: &str) -> LocalDescriptor {
        let mut d = LocalDescriptor::new(Uuid::new(uuid), 0);
        d.floss_instance_id = 41;
        d
    }

    #[test]
    fn read_without_delegate_fails_with_error() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let mut d = descriptor("00001801-0002-1000-8000-00805f9b34fb");
        d.gatt_server_descriptor_read_request(&mut host, None, "AA", 7, 3);
        assert_eq!(host.sent.len(), 1);
        assert_eq!(host.sent[0].status, GattStatus::Error);
        assert_eq!(host.sent[0].offset, 3);
    }

    #[test]
    fn read_from_unknown_device_fails_with_error() {
        let mut host = FakeHost::default();
        let delegate = FakeDelegate::default();
        let mut d = descriptor("00001801-0002-1000-8000-00805f9b34fb");
        d.gatt_server_descriptor_read_request(&mut host, Some(&delegate), "BB", 7, 0);
        assert_eq!(host.sent[0].status, GattStatus::Error);
        assert!(delegate.events.borrow().is_empty());
    }

    #[test]
    fn immediate_read_answer_is_sent_and_timer_stopped() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate {
            read_answer: Some(ReadResult {
                error: None,
                value: vec![1, 2, 3],
            }),
            ..Default::default()
        };
        let mut d = descriptor("00001801-0002-1000-8000-00805f9b34fb");
        d.gatt_server_descriptor_read_request(&mut host, Some(&delegate), "AA", 9, 4);
        assert_eq!(host.sent.len(), 1);
        assert_eq!(host.sent[0].status, GattStatus::Success);
        assert_eq!(host.sent[0].value, vec![1, 2, 3]);
        assert_eq!(host.sent[0].offset, 4);
        assert!(host.armed.is_empty());
        assert_eq!(
            *delegate.events.borrow(),
            vec!["desc_read AA 41 4".to_string()]
        );
    }

    #[test]
    fn second_read_while_pending_is_busy() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate::default();
        let mut d = descriptor("00001801-0002-1000-8000-00805f9b34fb");
        d.gatt_server_descriptor_read_request(&mut host, Some(&delegate), "AA", 1, 0);
        assert!(host.sent.is_empty());
        assert_eq!(host.armed, vec![d.client_instance_id()]);
        d.gatt_server_descriptor_read_request(&mut host, Some(&delegate), "AA", 2, 0);
        assert_eq!(host.sent.len(), 1);
        assert_eq!(host.sent[0].status, GattStatus::Busy);
        assert_eq!(host.sent[0].request_id, 2);
    }

    #[test]
    fn late_answer_for_other_request_id_is_ignored() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate::default();
        let mut d = descriptor("00001801-0002-1000-8000-00805f9b34fb");
        d.gatt_server_descriptor_read_request(&mut host, Some(&delegate), "AA", 1, 0);
        d.on_read_request_callback(
            &mut host,
            99,
            ReadResult {
                error: None,
                value: vec![5],
            },
        );
        assert!(host.sent.is_empty());
        // The real answer still goes out.
        d.on_read_request_callback(
            &mut host,
            1,
            ReadResult {
                error: None,
                value: vec![5],
            },
        );
        assert_eq!(host.sent.len(), 1);
        assert_eq!(host.sent[0].value, vec![5]);
    }

    #[test]
    fn response_timeout_answers_pending_read_with_error_and_no_value() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate::default();
        let mut d = descriptor("00001801-0002-1000-8000-00805f9b34fb");
        d.gatt_server_descriptor_read_request(&mut host, Some(&delegate), "AA", 5, 0);
        d.on_response_timeout(&mut host);
        assert_eq!(host.sent.len(), 1);
        assert_eq!(host.sent[0].status, GattStatus::Error);
        assert!(host.sent[0].value.is_empty());
    }

    #[test]
    fn prepared_write_is_not_supported() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate::default();
        let mut d = descriptor("00001801-0002-1000-8000-00805f9b34fb");
        d.gatt_server_descriptor_write_request(
            &mut host,
            Some(&delegate),
            parent(0),
            "AA",
            3,
            0,
            true,
            true,
            vec![9],
        );
        assert_eq!(host.sent[0].status, GattStatus::ReqNotSupported);
        assert_eq!(host.sent[0].value, vec![9]);
        assert!(delegate.events.borrow().is_empty());
    }

    #[test]
    fn prepared_write_without_response_sends_nothing() {
        let mut host = FakeHost::default();
        let delegate = FakeDelegate::default();
        let mut d = descriptor("00001801-0002-1000-8000-00805f9b34fb");
        d.gatt_server_descriptor_write_request(
            &mut host,
            Some(&delegate),
            parent(0),
            "AA",
            3,
            0,
            true,
            false,
            vec![9],
        );
        assert!(host.sent.is_empty());
    }

    #[test]
    fn generic_write_is_answered_by_delegate_and_response_carries_value() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate {
            write_answer: Some(true),
            ..Default::default()
        };
        let mut d = descriptor("00001801-0002-1000-8000-00805f9b34fb");
        d.gatt_server_descriptor_write_request(
            &mut host,
            Some(&delegate),
            parent(0),
            "AA",
            11,
            2,
            false,
            true,
            vec![7, 8],
        );
        assert_eq!(host.sent.len(), 1);
        assert_eq!(host.sent[0].status, GattStatus::Success);
        assert_eq!(host.sent[0].value, vec![7, 8]);
        assert_eq!(host.sent[0].offset, 2);
    }

    #[test]
    fn generic_write_timeout_answers_with_error_when_response_wanted() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate::default();
        let mut d = descriptor("00001801-0002-1000-8000-00805f9b34fb");
        d.gatt_server_descriptor_write_request(
            &mut host,
            Some(&delegate),
            parent(0),
            "AA",
            11,
            0,
            false,
            true,
            vec![7],
        );
        assert!(host.sent.is_empty());
        d.on_response_timeout(&mut host);
        assert_eq!(host.sent[0].status, GattStatus::Error);
        assert_eq!(host.sent[0].value, vec![7]);
    }

    #[test]
    fn cccd_write_of_wrong_length_is_rejected() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate::default();
        let mut d = descriptor(CCCD_UUID);
        d.gatt_server_descriptor_write_request(
            &mut host,
            Some(&delegate),
            parent(device_props::PROPERTY_NOTIFY),
            "AA",
            4,
            0,
            false,
            true,
            vec![1],
        );
        assert_eq!(host.sent[0].status, GattStatus::CccCfgErr);
        assert!(delegate.events.borrow().is_empty());
    }

    #[test]
    fn cccd_enable_notification_needs_notify_property() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate::default();
        let mut d = descriptor(CCCD_UUID);
        d.gatt_server_descriptor_write_request(
            &mut host,
            Some(&delegate),
            parent(device_props::PROPERTY_INDICATE),
            "AA",
            4,
            0,
            false,
            true,
            vec![1, 0],
        );
        assert_eq!(host.sent[0].status, GattStatus::CccCfgErr);
        assert_eq!(d.cccd_notification_type(), NotificationType::None);
        assert!(delegate.events.borrow().is_empty());
    }

    #[test]
    fn cccd_enable_notification_starts_and_sets_type() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate::default();
        let mut d = descriptor(CCCD_UUID);
        d.gatt_server_descriptor_write_request(
            &mut host,
            Some(&delegate),
            parent(device_props::PROPERTY_NOTIFY),
            "AA",
            4,
            0,
            false,
            true,
            vec![1, 0],
        );
        assert_eq!(host.sent[0].status, GattStatus::Success);
        assert_eq!(d.cccd_notification_type(), NotificationType::Notification);
        assert_eq!(
            *delegate.events.borrow(),
            vec!["notify_start AA 40 Notification".to_string()]
        );
    }

    #[test]
    fn cccd_enable_indication_uses_high_byte() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate::default();
        let mut d = descriptor(CCCD_UUID);
        // Little-endian 0x0002 is indication.
        d.gatt_server_descriptor_write_request(
            &mut host,
            Some(&delegate),
            parent(device_props::PROPERTY_INDICATE),
            "AA",
            4,
            0,
            false,
            false,
            vec![2, 0],
        );
        assert!(host.sent.is_empty());
        assert_eq!(d.cccd_notification_type(), NotificationType::Indication);
        assert_eq!(
            *delegate.events.borrow(),
            vec!["notify_start AA 40 Indication".to_string()]
        );
    }

    #[test]
    fn cccd_disable_stops_and_unknown_value_is_rejected() {
        let mut host = FakeHost::default();
        host.add_device("AA");
        let delegate = FakeDelegate::default();
        let mut d = descriptor(CCCD_UUID);
        d.gatt_server_descriptor_write_request(
            &mut host,
            Some(&delegate),
            parent(device_props::PROPERTY_NOTIFY),
            "AA",
            4,
            0,
            false,
            true,
            vec![0, 0],
        );
        assert_eq!(host.sent[0].status, GattStatus::Success);
        assert_eq!(
            *delegate.events.borrow(),
            vec!["notify_stop AA 40".to_string()]
        );

        d.gatt_server_descriptor_write_request(
            &mut host,
            Some(&delegate),
            parent(device_props::PROPERTY_NOTIFY),
            "AA",
            5,
            0,
            false,
            true,
            vec![3, 0],
        );
        assert_eq!(host.sent[1].status, GattStatus::CccCfgErr);
    }

    #[test]
    fn resolve_instance_id_reads_the_characteristic_descriptor_at_index() {
        let mut d = LocalDescriptor::new(Uuid::new("00001801-0002-1000-8000-00805f9b34fb"), 0);
        d.set_index(1);
        let characteristic = GattCharacteristic {
            descriptors: vec![
                GattDescriptor {
                    instance_id: 10,
                    ..Default::default()
                },
                GattDescriptor {
                    instance_id: 11,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert_eq!(d.resolve_instance_id(&characteristic), Some(11));
        assert_eq!(d.instance_id(), 11);

        d.set_index(5);
        assert_eq!(d.resolve_instance_id(&characteristic), None);
        assert_eq!(d.instance_id(), 11);
    }
}
