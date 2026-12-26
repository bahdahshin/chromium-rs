// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/usb/usb_device_handle.h` and `usb_device_handle.cc`.
//!
//! `UsbDeviceHandle` is an interface: each method is pure virtual in C++.
//! The platform handles (`usb_device_handle_impl`, `usbfs`, `win`, `android`)
//! implement it, and are not in this slice. The class is shared between
//! threads in C++ (`RefCountedThreadSafe`), so the methods take `&self`.
//!
//! The `UsbDevice` class that `GetDevice()` returns is in `usb_device.h`,
//! which no crate has. Only a handle to it is needed here, so [`UsbDevice`]
//! is a marker trait. See lib.rs.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_mojom::services::device::public::mojom::usb_device::{
    UsbControlTransferRecipient, UsbControlTransferType, UsbInterfaceInfo, UsbIsochronousPacket,
    UsbTransferDirection, UsbTransferStatus,
};

/// `base::RefCountedBytes`: a buffer that transfers read and write.
pub type RefCountedBytes = Rc<RefCell<Vec<u8>>>;

/// `UsbDevice`, which `usb_device.h` declares. Only the handle to it is used
/// here, so the trait has no methods in this crate.
pub trait UsbDevice {}

/// `UsbDeviceHandle::ResultCallback`.
pub type ResultCallback = Box<dyn FnOnce(bool)>;

/// `UsbDeviceHandle::TransferCallback`: the status, the buffer and the number
/// of bytes transferred.
pub type TransferCallback = Box<dyn FnOnce(UsbTransferStatus, RefCountedBytes, usize)>;

/// `UsbDeviceHandle::IsochronousTransferCallback`: the buffer and the packets.
pub type IsochronousTransferCallback = Box<dyn FnOnce(RefCountedBytes, Vec<UsbIsochronousPacket>)>;

/// The state of the base class: whether the handle may detach kernel drivers
/// marked `unrestricted_only`.
#[derive(Debug, Default)]
pub struct UsbDeviceHandleBase {
    allow_unrestricted_detach: Cell<bool>,
}

/// `UsbDeviceHandle`.
pub trait UsbDeviceHandle {
    /// The base class state, which holds the detach permission.
    fn base(&self) -> &UsbDeviceHandleBase;

    /// `GetDevice()`.
    fn get_device(&self) -> Rc<dyn UsbDevice>;

    /// `Close()`. Notifies the device to drop its reference to this handle, and
    /// cancels all the transfers in flight. The platform handle is closed when
    /// the object is dropped.
    fn close(&self);

    /// `SetConfiguration()`.
    fn set_configuration(&self, configuration_value: i32, callback: ResultCallback);

    /// `ClaimInterface()`.
    fn claim_interface(&self, interface_number: i32, callback: ResultCallback);

    /// `ReleaseInterface()`.
    fn release_interface(&self, interface_number: i32, callback: ResultCallback);

    /// `SetInterfaceAlternateSetting()`.
    fn set_interface_alternate_setting(
        &self,
        interface_number: i32,
        alternate_setting: i32,
        callback: ResultCallback,
    );

    /// `ResetDevice()`.
    fn reset_device(&self, callback: ResultCallback);

    /// `ClearHalt()`.
    fn clear_halt(
        &self,
        direction: UsbTransferDirection,
        endpoint_number: u8,
        callback: ResultCallback,
    );

    /// `ControlTransfer()`.
    #[allow(clippy::too_many_arguments)]
    fn control_transfer(
        &self,
        direction: UsbTransferDirection,
        request_type: UsbControlTransferType,
        recipient: UsbControlTransferRecipient,
        request: u8,
        value: u16,
        index: u16,
        buffer: RefCountedBytes,
        timeout: u32,
        callback: TransferCallback,
    );

    /// `IsochronousTransferIn()`.
    fn isochronous_transfer_in(
        &self,
        endpoint_number: u8,
        packet_lengths: &[u32],
        timeout: u32,
        callback: IsochronousTransferCallback,
    );

    /// `IsochronousTransferOut()`.
    fn isochronous_transfer_out(
        &self,
        endpoint_number: u8,
        buffer: RefCountedBytes,
        packet_lengths: &[u32],
        timeout: u32,
        callback: IsochronousTransferCallback,
    );

    /// `GenericTransfer()`.
    fn generic_transfer(
        &self,
        direction: UsbTransferDirection,
        endpoint_number: u8,
        buffer: RefCountedBytes,
        timeout: u32,
        callback: TransferCallback,
    );

    /// `FindInterfaceByEndpoint()`. Returns the interface that contains the
    /// endpoint, among the claimed interfaces, or `None`.
    fn find_interface_by_endpoint(&self, endpoint_address: u8) -> Option<&UsbInterfaceInfo>;

    /// `set_allow_unrestricted_detach()`. Permits this handle to detach kernel
    /// drivers marked `unrestricted_only`. Only internal callers, which open
    /// the device with `GetUnrestrictedDevice`, set it.
    fn set_allow_unrestricted_detach(&self, allow: bool) {
        self.base().allow_unrestricted_detach.set(allow);
    }

    /// `allow_unrestricted_detach()`.
    fn allow_unrestricted_detach(&self) -> bool {
        self.base().allow_unrestricted_detach.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Handle {
        base: UsbDeviceHandleBase,
    }

    struct Device;
    impl UsbDevice for Device {}

    impl UsbDeviceHandle for Handle {
        fn base(&self) -> &UsbDeviceHandleBase {
            &self.base
        }
        fn get_device(&self) -> Rc<dyn UsbDevice> {
            Rc::new(Device)
        }
        fn close(&self) {}
        fn set_configuration(&self, _configuration_value: i32, callback: ResultCallback) {
            callback(true);
        }
        fn claim_interface(&self, _interface_number: i32, callback: ResultCallback) {
            callback(true);
        }
        fn release_interface(&self, _interface_number: i32, callback: ResultCallback) {
            callback(true);
        }
        fn set_interface_alternate_setting(
            &self,
            _interface_number: i32,
            _alternate_setting: i32,
            callback: ResultCallback,
        ) {
            callback(true);
        }
        fn reset_device(&self, callback: ResultCallback) {
            callback(true);
        }
        fn clear_halt(
            &self,
            _direction: UsbTransferDirection,
            _endpoint_number: u8,
            callback: ResultCallback,
        ) {
            callback(true);
        }
        fn control_transfer(
            &self,
            _direction: UsbTransferDirection,
            _request_type: UsbControlTransferType,
            _recipient: UsbControlTransferRecipient,
            _request: u8,
            _value: u16,
            _index: u16,
            buffer: RefCountedBytes,
            _timeout: u32,
            callback: TransferCallback,
        ) {
            callback(UsbTransferStatus::COMPLETED, buffer, 0);
        }
        fn isochronous_transfer_in(
            &self,
            _endpoint_number: u8,
            _packet_lengths: &[u32],
            _timeout: u32,
            callback: IsochronousTransferCallback,
        ) {
            callback(Rc::new(RefCell::new(Vec::new())), Vec::new());
        }
        fn isochronous_transfer_out(
            &self,
            _endpoint_number: u8,
            buffer: RefCountedBytes,
            _packet_lengths: &[u32],
            _timeout: u32,
            callback: IsochronousTransferCallback,
        ) {
            callback(buffer, Vec::new());
        }
        fn generic_transfer(
            &self,
            _direction: UsbTransferDirection,
            _endpoint_number: u8,
            buffer: RefCountedBytes,
            _timeout: u32,
            callback: TransferCallback,
        ) {
            callback(UsbTransferStatus::COMPLETED, buffer, 0);
        }
        fn find_interface_by_endpoint(&self, _endpoint_address: u8) -> Option<&UsbInterfaceInfo> {
            None
        }
    }

    #[test]
    fn unrestricted_detach_is_off_by_default_and_can_be_set() {
        let handle = Handle {
            base: UsbDeviceHandleBase::default(),
        };
        assert!(!handle.allow_unrestricted_detach());
        handle.set_allow_unrestricted_detach(true);
        assert!(handle.allow_unrestricted_detach());
        handle.set_allow_unrestricted_detach(false);
        assert!(!handle.allow_unrestricted_detach());
    }

    #[test]
    fn the_interface_is_usable_through_a_trait_object() {
        let handle: Rc<dyn UsbDeviceHandle> = Rc::new(Handle {
            base: UsbDeviceHandleBase::default(),
        });
        let answered = Rc::new(Cell::new(false));
        let answered_for_callback = answered.clone();
        handle.reset_device(Box::new(move |ok| answered_for_callback.set(ok)));
        assert!(answered.get());
        assert!(handle.find_interface_by_endpoint(0x81).is_none());
        handle.close();
    }
}
