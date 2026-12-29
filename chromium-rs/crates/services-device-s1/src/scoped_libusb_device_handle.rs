// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/usb/scoped_libusb_device_handle.h` and `.cc`.

use std::sync::Arc;

use services_on_device_model_s1::usb_context::UsbContext;

use crate::scoped_libusb_device_ref::{
    LibusbDeviceOps, PlatformUsbDeviceHandle, ScopedLibusbDeviceRef,
};

/// `device::ScopedLibusbDeviceHandle`: owns an open libusb device handle, and
/// keeps its context and device alive until it is closed.
pub struct ScopedLibusbDeviceHandle {
    /// `handle_`. 0 when the handle is empty (moved from).
    handle: PlatformUsbDeviceHandle,
    /// The libusb calls. `None` only when the handle is empty.
    ops: Option<Arc<dyn LibusbDeviceOps>>,
    /// `device_`. Declared before `context`, so that it is dropped first, as
    /// the members are in C++. It is only held: it is dropped with the handle.
    _device: ScopedLibusbDeviceRef,
    /// `context_`. Only held, so that the context outlives the handle.
    _context: Option<Arc<UsbContext>>,
}

impl ScopedLibusbDeviceHandle {
    /// `ScopedLibusbDeviceHandle(libusb_device_handle* handle,
    /// scoped_refptr<UsbContext> context, ScopedLibusbDeviceRef device)`.
    pub fn new(
        handle: PlatformUsbDeviceHandle,
        ops: Arc<dyn LibusbDeviceOps>,
        context: Option<Arc<UsbContext>>,
        device: ScopedLibusbDeviceRef,
    ) -> Self {
        Self {
            handle,
            ops: Some(ops),
            _device: device,
            _context: context,
        }
    }

    /// `get()`: the handle, 0 if empty.
    pub fn get(&self) -> PlatformUsbDeviceHandle {
        self.handle
    }

    /// `IsValid()`.
    pub fn is_valid(&self) -> bool {
        self.handle != 0
    }

    /// `Reset()`: closes the handle, if any, and leaves it empty.
    fn reset(&mut self) {
        let handle = std::mem::take(&mut self.handle);
        if handle != 0 {
            if let Some(ops) = &self.ops {
                ops.close(handle);
            }
        }
    }
}

impl Drop for ScopedLibusbDeviceHandle {
    /// `~ScopedLibusbDeviceHandle()`: calls `Reset()`.
    fn drop(&mut self) {
        self.reset();
    }
}
