// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/usb/scoped_libusb_device_ref.h` and `.cc`.
//!
//! libusb is not in the tree. The calls that the C++ makes on a device and on
//! a handle are the trait `LibusbDeviceOps`, which the caller supplies. A
//! `libusb_device*` is a `PlatformUsbDevice`, where 0 is a null pointer.

use std::sync::Arc;

use services_on_device_model_s1::usb_context::UsbContext;

/// An opaque `libusb_device*`. 0 is null.
pub type PlatformUsbDevice = usize;

/// An opaque `libusb_device_handle*`. 0 is null.
pub type PlatformUsbDeviceHandle = usize;

/// The libusb calls on devices and handles that the scoped classes make.
pub trait LibusbDeviceOps: Send + Sync {
    /// `libusb_ref_device()`. Only called for a non-null device.
    fn ref_device(&self, device: PlatformUsbDevice);

    /// `libusb_unref_device()`. Only called for a non-null device.
    fn unref_device(&self, device: PlatformUsbDevice);

    /// `libusb_close()`. Only called for a non-null handle.
    fn close(&self, handle: PlatformUsbDeviceHandle);
}

/// `device::ScopedLibusbDeviceRef`: owns one reference to a libusb device, and
/// keeps its `UsbContext` alive.
pub struct ScopedLibusbDeviceRef {
    /// `device_`. 0 when the reference is empty.
    device: PlatformUsbDevice,
    /// The libusb calls. `None` only when the reference is empty.
    ops: Option<Arc<dyn LibusbDeviceOps>>,
    /// `context_`.
    context: Option<Arc<UsbContext>>,
}

impl Default for ScopedLibusbDeviceRef {
    /// `ScopedLibusbDeviceRef()`: an empty reference.
    fn default() -> Self {
        Self {
            device: 0,
            ops: None,
            context: None,
        }
    }
}

impl ScopedLibusbDeviceRef {
    /// `ScopedLibusbDeviceRef(libusb_device* device, scoped_refptr<UsbContext>
    /// context)`. Takes over a reference that the caller already holds, so it
    /// does not ref the device again.
    pub fn new(
        device: PlatformUsbDevice,
        ops: Arc<dyn LibusbDeviceOps>,
        context: Option<Arc<UsbContext>>,
    ) -> Self {
        Self {
            device,
            ops: Some(ops),
            context,
        }
    }

    /// `get()`: the device, 0 if empty.
    pub fn get(&self) -> PlatformUsbDevice {
        self.device
    }

    /// `GetContext()`.
    pub fn get_context(&self) -> Option<Arc<UsbContext>> {
        self.context.clone()
    }

    /// `Reset()`: unrefs the device, if any, and leaves the reference empty.
    pub fn reset(&mut self) {
        let device = std::mem::take(&mut self.device);
        if device != 0 {
            if let Some(ops) = &self.ops {
                ops.unref_device(device);
            }
        }
    }

    /// `IsValid()`.
    pub fn is_valid(&self) -> bool {
        self.device != 0
    }
}

impl Clone for ScopedLibusbDeviceRef {
    /// The copy constructor and the copy assignment: the copy refs the device.
    /// The C++ refs it even when it is null, which libusb does not allow; here
    /// a null device is not ref'd.
    fn clone(&self) -> Self {
        if self.device != 0 {
            if let Some(ops) = &self.ops {
                ops.ref_device(self.device);
            }
        }
        Self {
            device: self.device,
            ops: self.ops.clone(),
            context: self.context.clone(),
        }
    }
}

impl Drop for ScopedLibusbDeviceRef {
    /// `~ScopedLibusbDeviceRef()`: calls `Reset()`.
    fn drop(&mut self) {
        self.reset();
    }
}

impl PartialEq<PlatformUsbDevice> for ScopedLibusbDeviceRef {
    /// `operator==(const ScopedLibusbDeviceRef&, libusb_device*)`.
    fn eq(&self, device: &PlatformUsbDevice) -> bool {
        self.get() == *device
    }
}
