// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A test double for `UsbDeviceHandle`, which plays the part of the GoogleMock
//! `MockUsbDeviceHandle` of the C++ tests.
//!
//! Each expectation is a control transfer, with its arguments, the bytes that
//! the device returns for it, and how many times it must happen. A transfer
//! that matches no expectation panics, which fails the test. The bytes are
//! copied into the caller's buffer, as `InvokeCallback` does in the C++, and
//! the callback runs at once.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_mojom::services::device::public::mojom::usb_device::{
    UsbControlTransferRecipient, UsbControlTransferType, UsbInterfaceInfo, UsbTransferDirection,
    UsbTransferStatus,
};
use services_device_s2::usb_device_handle::{
    IsochronousTransferCallback, RefCountedBytes, ResultCallback, TransferCallback, UsbDevice,
    UsbDeviceHandle, UsbDeviceHandleBase,
};

/// The arguments of one control transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlKey {
    pub direction: UsbTransferDirection,
    pub request_type: UsbControlTransferType,
    pub recipient: UsbControlTransferRecipient,
    pub request: u8,
    pub value: u16,
    pub index: u16,
}

struct Expectation {
    key: ControlKey,
    data: Vec<u8>,
    remaining: Cell<usize>,
}

/// The device side of the handle: the expected control transfers.
#[derive(Default)]
pub struct FakeHandle {
    base: UsbDeviceHandleBase,
    expectations: RefCell<Vec<Expectation>>,
}

/// A stand-in for the `UsbDevice` that `GetDevice()` returns. The tests here
/// never look at it.
struct NoDevice;

impl UsbDevice for NoDevice {}

impl FakeHandle {
    /// A handle with no expected transfers.
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// Expects `times` control transfers with `key`, which return `data`.
    pub fn expect_control(&self, key: ControlKey, data: &[u8], times: usize) {
        self.expectations.borrow_mut().push(Expectation {
            key,
            data: data.to_vec(),
            remaining: Cell::new(times),
        });
    }

    /// Fails the test if an expected transfer did not happen as often as it
    /// was expected to.
    pub fn assert_satisfied(&self) {
        for expectation in self.expectations.borrow().iter() {
            assert_eq!(
                expectation.remaining.get(),
                0,
                "control transfer {:?} did not happen as often as expected",
                expectation.key
            );
        }
    }
}

impl UsbDeviceHandle for FakeHandle {
    fn base(&self) -> &UsbDeviceHandleBase {
        &self.base
    }

    fn get_device(&self) -> Rc<dyn UsbDevice> {
        Rc::new(NoDevice)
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
        direction: UsbTransferDirection,
        request_type: UsbControlTransferType,
        recipient: UsbControlTransferRecipient,
        request: u8,
        value: u16,
        index: u16,
        buffer: RefCountedBytes,
        _timeout: u32,
        callback: TransferCallback,
    ) {
        let key = ControlKey {
            direction,
            request_type,
            recipient,
            request,
            value,
            index,
        };
        let data = {
            let expectations = self.expectations.borrow();
            let Some(expectation) = expectations
                .iter()
                .find(|expectation| expectation.key == key && expectation.remaining.get() > 0)
            else {
                panic!("unexpected control transfer {key:?}");
            };
            expectation.remaining.set(expectation.remaining.get() - 1);
            expectation.data.clone()
        };

        // `InvokeCallback`: copy the bytes that fit, and report their number.
        let transferred_length = {
            let mut bytes = buffer.borrow_mut();
            let n = data.len().min(bytes.len());
            bytes[..n].copy_from_slice(&data[..n]);
            n
        };
        callback(UsbTransferStatus::COMPLETED, buffer, transferred_length);
    }

    fn isochronous_transfer_in(
        &self,
        _endpoint_number: u8,
        _packet_lengths: &[u32],
        _timeout: u32,
        _callback: IsochronousTransferCallback,
    ) {
        panic!("isochronous transfers are not used by these tests");
    }

    fn isochronous_transfer_out(
        &self,
        _endpoint_number: u8,
        _buffer: RefCountedBytes,
        _packet_lengths: &[u32],
        _timeout: u32,
        _callback: IsochronousTransferCallback,
    ) {
        panic!("isochronous transfers are not used by these tests");
    }

    fn generic_transfer(
        &self,
        _direction: UsbTransferDirection,
        _endpoint_number: u8,
        _buffer: RefCountedBytes,
        _timeout: u32,
        _callback: TransferCallback,
    ) {
        panic!("generic transfers are not used by these tests");
    }

    fn find_interface_by_endpoint(&self, _endpoint_address: u8) -> Option<&UsbInterfaceInfo> {
        None
    }
}
