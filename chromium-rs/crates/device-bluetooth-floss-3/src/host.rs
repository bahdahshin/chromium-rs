// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The interfaces that the caller supplies to the ported GATT code.
//!
//! The C++ code reaches the adapter, the D-Bus GATT manager client, the device
//! objects and the timers through singletons and pointers. None of those are
//! part of this slice. The ports therefore take them as traits, and the caller
//! implements them. Tests implement them with a fake.

use crate::types::{
    AttrId, AuthRequired, DbusResult, GattErrorCode, GattStatus, GattWriteRequestStatus,
    NotificationType, Permissions, Properties, WriteType,
};

/// Everything the GATT code needs from the adapter, the D-Bus GATT manager
/// client and the timers.
///
/// Calls that the C++ makes asynchronously with a callback are modelled as a
/// return value. A D-Bus reply is therefore handed back by the call itself.
pub trait GattHost {
    /// The device handle that the delegate receives. In C++ this is a
    /// `device::BluetoothDevice*`.
    type Device;

    /// `GetAdapter()` is not null.
    fn has_adapter(&self) -> bool;

    /// `GetAdapter()->GetAddress()`.
    fn adapter_address(&self) -> String;

    /// `GetAdapter()->RegisterGattService(service)`. `identifier` is the
    /// service's `GetIdentifier()`. The result comes later through
    /// `LocalGattService::gatt_server_service_added`.
    fn register_gatt_service(&mut self, identifier: &str);

    /// `GetAdapter()->UnregisterGattService(service)`. The result comes later
    /// through `LocalGattService::gatt_server_service_removed`.
    fn unregister_gatt_service(&mut self, identifier: &str);

    /// `GetAdapter()->RemoveLocalGattService(service)`.
    fn remove_local_gatt_service(&mut self, identifier: &str);

    /// `GetAdapter()->GetDevice(address)`. `None` when the device is unknown.
    fn get_device(&self, address: &str) -> Option<Self::Device>;

    /// `GattManagerClient::SendResponse`. The response is sent with no reply
    /// callback, as the C++ does with `base::DoNothing()`.
    fn send_response(
        &mut self,
        address: &str,
        request_id: i32,
        status: GattStatus,
        offset: i32,
        value: &[u8],
    );

    /// `BluetoothGattCharacteristicFloss::ConvertPropsAndPermsToFloss`.
    fn convert_props_and_perms_to_floss(&self, props: u8, perms: u16) -> (i32, i32);

    /// `BluetoothGattCharacteristicFloss::ConvertPropsAndPermsFromFloss`.
    fn convert_props_and_perms_from_floss(
        &self,
        props: i32,
        perms: i32,
    ) -> (Properties, Permissions);

    /// `BluetoothGattServiceFloss::GattStatusToServiceError`.
    fn status_to_service_error(&self, status: GattStatus) -> GattErrorCode;

    /// `BluetoothGattServiceFloss::GattServiceErrorToStatus`.
    fn service_error_to_status(&self, error: GattErrorCode) -> GattStatus;

    /// Starts the response timer of the attribute with this client instance
    /// id. The timer is `kResponseTimeout` (one second) in C++. When it
    /// expires, the host calls `LocalGattService::response_timeout` with the
    /// same key.
    fn arm_response_timer(&mut self, client_instance_id: u32);

    /// Stops the response timer of the attribute with this client instance id.
    fn disarm_response_timer(&mut self, client_instance_id: u32);

    /// `BluetoothAdapterFloss::SendValueChanged`. `identifier` is the
    /// characteristic's `GetIdentifier()`. Returns false when the service is
    /// not registered.
    fn send_value_changed(&mut self, identifier: &str, value: &[u8]) -> bool;

    /// `GattManagerClient::ReadCharacteristic`. Returns the D-Bus reply.
    fn read_characteristic(
        &mut self,
        address: &str,
        instance_id: i32,
        auth: AuthRequired,
    ) -> DbusResult<()>;

    /// `GattManagerClient::WriteCharacteristic`. Returns the D-Bus reply.
    fn write_characteristic(
        &mut self,
        address: &str,
        instance_id: i32,
        write_type: WriteType,
        auth: AuthRequired,
        value: &[u8],
    ) -> DbusResult<GattWriteRequestStatus>;

    /// `GattManagerClient::RegisterForNotification`. Returns the D-Bus reply.
    fn register_for_notification(
        &mut self,
        address: &str,
        instance_id: i32,
    ) -> DbusResult<GattStatus>;

    /// `GattManagerClient::UnregisterNotification`. Returns the D-Bus reply.
    fn unregister_notification(
        &mut self,
        address: &str,
        instance_id: i32,
    ) -> DbusResult<GattStatus>;

    /// `BluetoothAdapterFloss::NotifyGattCharacteristicValueChanged`.
    /// `identifier` is the remote characteristic's `GetIdentifier()`.
    fn notify_gatt_characteristic_value_changed(&mut self, identifier: &str, value: &[u8]);
}

/// The result of a read request, as the delegate or the timer reports it.
///
/// C++ passes `std::optional<GattErrorCode>` and the value together. The value
/// is sent even when there is an error.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadResult {
    pub error: Option<GattErrorCode>,
    pub value: Vec<u8>,
}

/// Outcome of a local NotifyValueChanged call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationStatus {
    Success,
    NotifyPropertyNotSet,
    IndicatePropertyNotSet,
    ServiceNotRegistered,
}

/// The delegate of a local GATT service (`BluetoothLocalGattService::Delegate`).
///
/// Each request method returns `Some(...)` when the delegate answers at once.
/// It returns `None` when the answer comes later. The caller then passes that
/// answer to the service with `LocalGattService::complete_*`, using the same
/// handle and request id.
pub trait LocalGattDelegate<D> {
    fn on_characteristic_read_request(
        &self,
        device: &D,
        attr: AttrId,
        offset: i32,
    ) -> Option<ReadResult>;

    /// Returns `Some(true)` for success and `Some(false)` for failure.
    fn on_characteristic_write_request(
        &self,
        device: &D,
        attr: AttrId,
        value: &[u8],
        offset: i32,
    ) -> Option<bool>;

    /// Returns `Some(true)` for success and `Some(false)` for failure.
    fn on_characteristic_prepare_write_request(
        &self,
        device: &D,
        attr: AttrId,
        value: &[u8],
        offset: i32,
        has_subsequent_request: bool,
    ) -> Option<bool>;

    fn on_descriptor_read_request(
        &self,
        device: &D,
        attr: AttrId,
        offset: i32,
    ) -> Option<ReadResult>;

    /// Returns `Some(true)` for success and `Some(false)` for failure.
    fn on_descriptor_write_request(
        &self,
        device: &D,
        attr: AttrId,
        value: &[u8],
        offset: i32,
    ) -> Option<bool>;

    fn on_notifications_start(
        &self,
        device: &D,
        notification_type: NotificationType,
        characteristic: AttrId,
    );

    fn on_notifications_stop(&self, device: &D, characteristic: AttrId);
}

#[cfg(test)]
pub(crate) mod test_support {
    //! A fake host that records what the ported code sends.

    use super::*;
    use crate::types::GattErrorCode;

    /// One response that the code sent to the GATT manager.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Sent {
        pub address: String,
        pub request_id: i32,
        pub status: GattStatus,
        pub offset: i32,
        pub value: Vec<u8>,
    }

    /// A fake that records responses and timer calls. Devices are addresses
    /// that were added with `add_device`. The device handle is the address.
    #[derive(Default)]
    pub struct FakeHost {
        pub devices: Vec<String>,
        pub sent: Vec<Sent>,
        pub armed: Vec<u32>,
        pub value_changed: Vec<(String, Vec<u8>)>,
        pub send_value_changed_result: bool,
        pub read_reply: Option<DbusResult<()>>,
        pub write_reply: Option<DbusResult<GattWriteRequestStatus>>,
        pub register_reply: Option<DbusResult<GattStatus>>,
        pub unregister_reply: Option<DbusResult<GattStatus>>,
        pub read_calls: Vec<(String, i32, AuthRequired)>,
        pub write_calls: Vec<(String, i32, WriteType, AuthRequired, Vec<u8>)>,
        pub register_calls: Vec<(String, i32)>,
        pub unregister_calls: Vec<(String, i32)>,
        pub remote_notifications: Vec<(String, Vec<u8>)>,
        /// Adapter calls for services, as `"register ID"`, `"unregister ID"`
        /// or `"remove ID"`.
        pub service_calls: Vec<String>,
    }

    impl FakeHost {
        pub fn add_device(&mut self, address: &str) {
            self.devices.push(address.to_string());
        }
    }

    /// A fake delegate. It records each call as one line of text and answers
    /// with the fixed values it was built with. `None` means it answers later.
    #[derive(Default)]
    pub struct FakeDelegate {
        pub events: std::cell::RefCell<Vec<String>>,
        pub read_answer: Option<ReadResult>,
        pub write_answer: Option<bool>,
    }

    impl LocalGattDelegate<String> for FakeDelegate {
        fn on_characteristic_read_request(
            &self,
            device: &String,
            attr: AttrId,
            offset: i32,
        ) -> Option<ReadResult> {
            self.events.borrow_mut().push(format!(
                "char_read {device} {} {offset}",
                attr.floss_instance_id
            ));
            self.read_answer.clone()
        }

        fn on_characteristic_write_request(
            &self,
            device: &String,
            attr: AttrId,
            value: &[u8],
            offset: i32,
        ) -> Option<bool> {
            self.events.borrow_mut().push(format!(
                "char_write {device} {} {offset} {value:?}",
                attr.floss_instance_id
            ));
            self.write_answer
        }

        fn on_characteristic_prepare_write_request(
            &self,
            device: &String,
            attr: AttrId,
            value: &[u8],
            offset: i32,
            has_subsequent_request: bool,
        ) -> Option<bool> {
            self.events.borrow_mut().push(format!(
                "char_prepare {device} {} {offset} {value:?} {has_subsequent_request}",
                attr.floss_instance_id
            ));
            self.write_answer
        }

        fn on_descriptor_read_request(
            &self,
            device: &String,
            attr: AttrId,
            offset: i32,
        ) -> Option<ReadResult> {
            self.events.borrow_mut().push(format!(
                "desc_read {device} {} {offset}",
                attr.floss_instance_id
            ));
            self.read_answer.clone()
        }

        fn on_descriptor_write_request(
            &self,
            device: &String,
            attr: AttrId,
            value: &[u8],
            offset: i32,
        ) -> Option<bool> {
            self.events.borrow_mut().push(format!(
                "desc_write {device} {} {offset} {value:?}",
                attr.floss_instance_id
            ));
            self.write_answer
        }

        fn on_notifications_start(
            &self,
            device: &String,
            notification_type: NotificationType,
            characteristic: AttrId,
        ) {
            self.events.borrow_mut().push(format!(
                "notify_start {device} {} {notification_type:?}",
                characteristic.floss_instance_id
            ));
        }

        fn on_notifications_stop(&self, device: &String, characteristic: AttrId) {
            self.events.borrow_mut().push(format!(
                "notify_stop {device} {}",
                characteristic.floss_instance_id
            ));
        }
    }

    impl GattHost for FakeHost {
        type Device = String;

        fn has_adapter(&self) -> bool {
            true
        }

        fn adapter_address(&self) -> String {
            "00:11:22:33:44:55".to_string()
        }

        fn register_gatt_service(&mut self, identifier: &str) {
            self.service_calls.push(format!("register {identifier}"));
        }

        fn unregister_gatt_service(&mut self, identifier: &str) {
            self.service_calls.push(format!("unregister {identifier}"));
        }

        fn remove_local_gatt_service(&mut self, identifier: &str) {
            self.service_calls.push(format!("remove {identifier}"));
        }

        fn get_device(&self, address: &str) -> Option<String> {
            self.devices.iter().find(|d| d.as_str() == address).cloned()
        }

        fn send_response(
            &mut self,
            address: &str,
            request_id: i32,
            status: GattStatus,
            offset: i32,
            value: &[u8],
        ) {
            self.sent.push(Sent {
                address: address.to_string(),
                request_id,
                status,
                offset,
                value: value.to_vec(),
            });
        }

        fn convert_props_and_perms_to_floss(&self, props: u8, perms: u16) -> (i32, i32) {
            // The fake keeps the bits. The real conversion is outside this slice.
            (i32::from(props), i32::from(perms))
        }

        fn convert_props_and_perms_from_floss(
            &self,
            props: i32,
            perms: i32,
        ) -> (Properties, Permissions) {
            (props as u32, perms as u32)
        }

        fn status_to_service_error(&self, status: GattStatus) -> GattErrorCode {
            if status == GattStatus::Busy {
                GattErrorCode::InProgress
            } else {
                GattErrorCode::Failed
            }
        }

        fn service_error_to_status(&self, error: GattErrorCode) -> GattStatus {
            match error {
                GattErrorCode::InProgress => GattStatus::Busy,
                _ => GattStatus::Error,
            }
        }

        fn arm_response_timer(&mut self, client_instance_id: u32) {
            self.armed.push(client_instance_id);
        }

        fn disarm_response_timer(&mut self, client_instance_id: u32) {
            self.armed.retain(|id| *id != client_instance_id);
        }

        fn send_value_changed(&mut self, identifier: &str, value: &[u8]) -> bool {
            self.value_changed
                .push((identifier.to_string(), value.to_vec()));
            self.send_value_changed_result
        }

        fn read_characteristic(
            &mut self,
            address: &str,
            instance_id: i32,
            auth: AuthRequired,
        ) -> DbusResult<()> {
            self.read_calls
                .push((address.to_string(), instance_id, auth));
            self.read_reply.take().unwrap_or(Ok(()))
        }

        fn write_characteristic(
            &mut self,
            address: &str,
            instance_id: i32,
            write_type: WriteType,
            auth: AuthRequired,
            value: &[u8],
        ) -> DbusResult<GattWriteRequestStatus> {
            self.write_calls.push((
                address.to_string(),
                instance_id,
                write_type,
                auth,
                value.to_vec(),
            ));
            self.write_reply
                .take()
                .unwrap_or(Ok(GattWriteRequestStatus::Success))
        }

        fn register_for_notification(
            &mut self,
            address: &str,
            instance_id: i32,
        ) -> DbusResult<GattStatus> {
            self.register_calls.push((address.to_string(), instance_id));
            self.register_reply
                .take()
                .unwrap_or(Ok(GattStatus::Success))
        }

        fn unregister_notification(
            &mut self,
            address: &str,
            instance_id: i32,
        ) -> DbusResult<GattStatus> {
            self.unregister_calls
                .push((address.to_string(), instance_id));
            self.unregister_reply
                .take()
                .unwrap_or(Ok(GattStatus::Success))
        }

        fn notify_gatt_characteristic_value_changed(&mut self, identifier: &str, value: &[u8]) {
            self.remote_notifications
                .push((identifier.to_string(), value.to_vec()));
        }
    }
}
