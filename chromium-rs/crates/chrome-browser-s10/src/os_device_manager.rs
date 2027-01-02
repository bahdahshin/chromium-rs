// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/credential_provider/gaiacp/os_device_manager.{h,cc}`.
//!
//! `OSDeviceManager` opens OS devices (HID devices) and reads the usage page of
//! an open device. The Win32 calls (`CreateFile`, `HidD_GetPreparsedData`,
//! `HidP_GetCaps`, and so on) are the [`DeviceApi`] trait, which the OS layer
//! implements. The logic of the C++ file is here.
//!
//! C++ `Get()` always returns the instance. Here the instance of the current
//! thread is installed with [`set_instance_for_testing`], and [`get`] returns
//! `None` until one is installed.

use std::cell::RefCell;
use std::rc::Rc;

use crate::scoped_handle::{FileHandleTraits, GenericScopedHandle, HandleCloser, RawHandle};

/// The access that `CreateFile` asks for. The OS layer maps each one to its
/// flags (`GENERIC_WRITE | GENERIC_READ`, `GENERIC_READ` and `0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceAccess {
    /// Request read and write access.
    ReadWrite,
    /// Request read-only access.
    ReadOnly,
    /// Do not request read or write access.
    NoAccess,
}

/// `HIDP_CAPS`, with the one field that this file reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HidpCaps {
    /// `HIDP_CAPS::UsagePage`.
    pub usage_page: u16,
}

/// The Win32 and HID calls that `OSDeviceManager` makes.
pub trait DeviceApi: HandleCloser {
    /// `CreateFile(device_path, access, FILE_SHARE_READ | FILE_SHARE_WRITE,
    /// nullptr, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, nullptr)`. Returns the
    /// handle, which is [`Self::invalid_handle_value`] if the call failed.
    fn create_file(&self, device_path: &[u16], access: DeviceAccess) -> RawHandle;

    /// `GetLastError() == ERROR_ACCESS_DENIED`, for the last call.
    fn last_error_is_access_denied(&self) -> bool;

    /// `INVALID_HANDLE_VALUE`.
    fn invalid_handle_value(&self) -> RawHandle;

    /// `HidD_GetPreparsedData`. Returns the preparsed data, or `None` if the
    /// call returns FALSE.
    fn hid_get_preparsed_data(&self, device_handle: RawHandle) -> Option<RawHandle>;

    /// `HidD_FreePreparsedData`.
    fn hid_free_preparsed_data(&self, preparsed_data: RawHandle);

    /// `HidP_GetCaps`. Returns the capabilities, or `None` if the status is not
    /// `HIDP_STATUS_SUCCESS`.
    fn hid_get_caps(&self, preparsed_data: RawHandle) -> Option<HidpCaps>;
}

/// `ScopedPreparsedData`: a `base::ScopedGeneric` that frees the preparsed data
/// with `HidD_FreePreparsedData`. The invalid value is NULL.
struct ScopedPreparsedData {
    preparsed_data: RawHandle,
    api: Rc<dyn DeviceApi>,
}

impl Drop for ScopedPreparsedData {
    fn drop(&mut self) {
        if self.preparsed_data != 0 {
            self.api.hid_free_preparsed_data(self.preparsed_data);
        }
    }
}

/// `credential_provider::OSDeviceManager`.
pub struct OsDeviceManager {
    api: Rc<dyn DeviceApi>,
}

thread_local! {
    /// `OSDeviceManager::GetInstanceStorage()`: the instance of this thread.
    static INSTANCE: RefCell<Option<Rc<OsDeviceManager>>> = const { RefCell::new(None) };
}

/// `OSDeviceManager::Get()`: the instance of this thread, if one was installed.
pub fn get() -> Option<Rc<OsDeviceManager>> {
    INSTANCE.with(|instance| instance.borrow().clone())
}

/// `OSDeviceManager::SetInstanceForTesting`.
pub fn set_instance_for_testing(instance: Option<Rc<OsDeviceManager>>) {
    INSTANCE.with(|slot| *slot.borrow_mut() = instance);
}

impl OsDeviceManager {
    /// The manager that makes its calls through `api`.
    pub fn new(api: Rc<dyn DeviceApi>) -> Self {
        Self { api }
    }

    /// `OpenDevice`: opens a device handle for the given device path. It asks
    /// for read and write access first, then read-only, then no access, and
    /// stops at the first attempt that works or fails with another error than
    /// access denied. The handle is invalid if every attempt failed.
    pub fn open_device(&self, device_path: &[u16]) -> GenericScopedHandle<FileHandleTraits> {
        let closer: Rc<dyn HandleCloser> = self.api.clone();
        let mut file = GenericScopedHandle::<FileHandleTraits>::new(closer);
        for access in [
            DeviceAccess::ReadWrite,
            DeviceAccess::ReadOnly,
            DeviceAccess::NoAccess,
        ] {
            file.set(self.api.create_file(device_path, access));
            if file.is_valid() || !self.api.last_error_is_access_denied() {
                break;
            }
        }
        file
    }

    /// `GetUsagePage`: the usage page of the device, or 0 if it cannot be read.
    pub fn get_usage_page(&self, device_handle: RawHandle) -> u16 {
        if device_handle == self.api.invalid_handle_value() {
            return 0;
        }
        let Some(preparsed_data) = self.api.hid_get_preparsed_data(device_handle) else {
            return 0;
        };
        let preparsed = ScopedPreparsedData {
            preparsed_data,
            api: self.api.clone(),
        };
        match self.api.hid_get_caps(preparsed.preparsed_data) {
            Some(caps) => caps.usage_page,
            None => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    const VALID_FILE: RawHandle = 100;
    const INVALID: RawHandle = usize::MAX;
    const PREPARSED: RawHandle = 200;

    /// A device API with fixed answers. It records the calls.
    struct FakeDevice {
        /// The answer of `create_file` for each access, in order.
        create_results: RefCell<Vec<RawHandle>>,
        /// The access-denied flag after each `create_file` call.
        access_denied: Cell<bool>,
        access_denied_after: Vec<bool>,
        attempts: RefCell<Vec<DeviceAccess>>,
        preparsed: Option<RawHandle>,
        caps: Option<HidpCaps>,
        freed: RefCell<Vec<RawHandle>>,
        closed: RefCell<Vec<RawHandle>>,
        usage_page_calls: Cell<u32>,
    }

    impl Default for FakeDevice {
        fn default() -> Self {
            Self {
                create_results: RefCell::new(Vec::new()),
                access_denied: Cell::new(false),
                access_denied_after: Vec::new(),
                attempts: RefCell::new(Vec::new()),
                preparsed: Some(PREPARSED),
                caps: Some(HidpCaps { usage_page: 0x0d }),
                freed: RefCell::new(Vec::new()),
                closed: RefCell::new(Vec::new()),
                usage_page_calls: Cell::new(0),
            }
        }
    }

    impl HandleCloser for FakeDevice {
        fn close_window_station(&self, _: RawHandle) -> bool {
            panic!("not used by the device manager");
        }
        fn close_desktop(&self, _: RawHandle) -> bool {
            panic!("not used by the device manager");
        }
        fn win_http_close_handle(&self, _: RawHandle) -> bool {
            panic!("not used by the device manager");
        }
        fn close_handle(&self, handle: RawHandle) -> bool {
            self.closed.borrow_mut().push(handle);
            true
        }
        fn is_valid_handle(&self, handle: RawHandle) -> bool {
            handle != 0 && handle != INVALID
        }
    }

    impl DeviceApi for FakeDevice {
        fn create_file(&self, _device_path: &[u16], access: DeviceAccess) -> RawHandle {
            let index = self.attempts.borrow().len();
            self.attempts.borrow_mut().push(access);
            if let Some(&denied) = self.access_denied_after.get(index) {
                self.access_denied.set(denied);
            }
            self.create_results
                .borrow()
                .get(index)
                .copied()
                .unwrap_or(INVALID)
        }
        fn last_error_is_access_denied(&self) -> bool {
            self.access_denied.get()
        }
        fn invalid_handle_value(&self) -> RawHandle {
            INVALID
        }
        fn hid_get_preparsed_data(&self, device_handle: RawHandle) -> Option<RawHandle> {
            assert_eq!(device_handle, VALID_FILE);
            self.usage_page_calls.set(self.usage_page_calls.get() + 1);
            self.preparsed
        }
        fn hid_free_preparsed_data(&self, preparsed_data: RawHandle) {
            self.freed.borrow_mut().push(preparsed_data);
        }
        fn hid_get_caps(&self, preparsed_data: RawHandle) -> Option<HidpCaps> {
            assert_eq!(preparsed_data, PREPARSED);
            self.caps
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn make_manager(device: FakeDevice) -> (Rc<FakeDevice>, OsDeviceManager) {
        let device = Rc::new(device);
        let api: Rc<dyn DeviceApi> = device.clone();
        (device, OsDeviceManager::new(api))
    }

    #[test]
    fn first_attempt_succeeds() {
        let (device, manager) = make_manager(FakeDevice {
            create_results: RefCell::new(vec![VALID_FILE]),
            ..FakeDevice::default()
        });
        let file = manager.open_device(&utf16("\\\\?\\hid#device"));
        assert_eq!(file.get(), VALID_FILE);
        assert_eq!(*device.attempts.borrow(), vec![DeviceAccess::ReadWrite]);
    }

    #[test]
    fn access_denied_falls_back_to_read_only() {
        let (device, manager) = make_manager(FakeDevice {
            create_results: RefCell::new(vec![INVALID, VALID_FILE]),
            access_denied_after: vec![true, false],
            ..FakeDevice::default()
        });
        let file = manager.open_device(&utf16("path"));
        assert_eq!(file.get(), VALID_FILE);
        assert_eq!(
            *device.attempts.borrow(),
            vec![DeviceAccess::ReadWrite, DeviceAccess::ReadOnly]
        );
    }

    #[test]
    fn other_errors_stop_the_attempts() {
        let (device, manager) = make_manager(FakeDevice {
            create_results: RefCell::new(vec![INVALID, VALID_FILE]),
            access_denied_after: vec![false, false],
            ..FakeDevice::default()
        });
        let file = manager.open_device(&utf16("path"));
        assert_eq!(file.get(), 0);
        assert!(!file.is_valid());
        assert_eq!(*device.attempts.borrow(), vec![DeviceAccess::ReadWrite]);
    }

    #[test]
    fn all_attempts_denied_gives_an_invalid_handle() {
        let (device, manager) = make_manager(FakeDevice {
            create_results: RefCell::new(vec![INVALID, INVALID, INVALID]),
            access_denied_after: vec![true, true, true],
            ..FakeDevice::default()
        });
        let file = manager.open_device(&utf16("path"));
        assert!(!file.is_valid());
        assert_eq!(
            *device.attempts.borrow(),
            vec![
                DeviceAccess::ReadWrite,
                DeviceAccess::ReadOnly,
                DeviceAccess::NoAccess
            ]
        );
    }

    #[test]
    fn opened_handle_is_closed_when_dropped() {
        let (device, manager) = make_manager(FakeDevice {
            create_results: RefCell::new(vec![VALID_FILE]),
            ..FakeDevice::default()
        });
        drop(manager.open_device(&utf16("path")));
        assert_eq!(*device.closed.borrow(), vec![VALID_FILE]);
    }

    #[test]
    fn usage_page_is_read_and_preparsed_data_freed() {
        let (device, manager) = make_manager(FakeDevice::default());
        assert_eq!(manager.get_usage_page(VALID_FILE), 0x0d);
        assert_eq!(*device.freed.borrow(), vec![PREPARSED]);
    }

    #[test]
    fn usage_page_is_zero_for_invalid_handle_without_calls() {
        let (device, manager) = make_manager(FakeDevice::default());
        assert_eq!(manager.get_usage_page(INVALID), 0);
        assert_eq!(device.usage_page_calls.get(), 0);
    }

    #[test]
    fn usage_page_is_zero_when_preparsed_data_or_caps_fail() {
        let (device, manager) = make_manager(FakeDevice {
            preparsed: None,
            ..FakeDevice::default()
        });
        assert_eq!(manager.get_usage_page(VALID_FILE), 0);
        assert!(device.freed.borrow().is_empty());

        let (device, manager) = make_manager(FakeDevice {
            caps: None,
            ..FakeDevice::default()
        });
        assert_eq!(manager.get_usage_page(VALID_FILE), 0);
        assert_eq!(*device.freed.borrow(), vec![PREPARSED]);
    }

    #[test]
    fn instance_for_testing_is_per_thread() {
        assert!(get().is_none());
        let (_device, manager) = make_manager(FakeDevice::default());
        set_instance_for_testing(Some(Rc::new(manager)));
        assert!(get().is_some());
        set_instance_for_testing(None);
        assert!(get().is_none());
    }
}
