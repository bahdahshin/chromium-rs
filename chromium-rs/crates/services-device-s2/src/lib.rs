// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's services/device, services/preferences,
//! services/on_device_model, services/service_manager and
//! services/tracing/public/cpp/perfetto.
//!
//! Each module is a port of the C++ file of the same name. The directories of
//! the C++ files are listed in `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `services/device/binder_overrides.cc`: `GetNFCProviderBinderOverride`
//!   (Android only).
//! - `services/device/time_zone_monitor/time_zone_monitor.h`:
//!   `TimeZoneMonitor::Create()`, the platform factory. It is defined in
//!   `time_zone_monitor_linux.cc` and the other platform files, which are not
//!   in the slice.
//! - `services/device/geolocation/wifi_data_provider_handle.h`:
//!   `WifiDataProviderHandle::DefaultFactoryFunction()`, the platform factory.
//!   It is defined in the platform `wifi_data_provider_*.cc` files, which are
//!   not in the slice. The factory is `None` until a test or the platform sets
//!   one.
//! - `services/device/usb/usb_device_handle.h`: the `UsbDevice` class is in
//!   `usb_device.h`, which no crate has. Only a marker trait is here.
//!   `usb_descriptors.h` is missing from all crates, so only `UsbInterfaceInfo`
//!   of the mojom types is used.
//! - `services/device/usb/usb_device_handle.cc`: the file holds only the
//!   constructor and destructor of the base class. The handle implementation
//!   (`usb_device_handle_impl.cc`) is not in the slice. The handle is the trait
//!   `UsbDeviceHandle`.
//! - `services/device/vibration/vibration_manager_impl.cc`: the C++ `PlatformVibrate()`
//!   and `PlatformCancel()` are empty in the base class, and are the default
//!   methods of the trait `VibrationPlatform`. The platform subclasses are not
//!   in the slice.
//! - `services/device/power_monitor/power_monitor_message_broadcaster.cc`: the
//!   `base::PowerMonitor` singleton is in no crate, so its calls are the trait
//!   `PowerMonitorSource`.
//! - `services/tracing/public/cpp/perfetto/perfetto_session.cc`: the Perfetto
//!   SDK is not in the tree. `QueryTrackEventCategories()` takes its
//!   `QueryServiceState()` call as the trait `TracingSession`. The protocol
//!   buffer parsing is the trait `TracingServiceStateParser`.
//!
//! ## Tests not ported
//!
//! - `services/device/power_monitor/power_monitor_message_broadcaster_unittest.cc`,
//!   `PowerMessageBroadcast`: it runs `PowerMonitorBroadcastSource`
//!   (`services/device/public/cpp/power_monitor/power_monitor_broadcast_source.cc`)
//!   and `DeviceServiceTestBase` (`services/device/device_service_test_base.cc`).
//!   Neither is in a crate. Its checks of repeated events are made by
//!   `PowerMonitorSource::ProcessPowerEvent()` (`base/power_monitor/power_monitor_source.cc`),
//!   which the client of the broadcast source uses. This broadcaster sends each
//!   event it receives.
//! - `services/device/power_monitor/power_monitor_message_broadcaster_unittest.cc`,
//!   `PowerClientUpdateWhenOnBattery`: ported as `power_client_update_when_on_battery`,
//!   with the same inputs and expected values. It calls `AddClient()` of the
//!   broadcaster directly, without `DeviceServiceTestBase`.
//! - `services/device/usb/usb_device_handle_unittest.cc`: `InterruptTransfer`,
//!   `BulkTransfer`, `ControlTransfer`, `SetInterfaceAlternateSetting`,
//!   `CancelOnClose`, `ErrorOnDisconnect`, `Timeout` and `CloseReentrancy` run
//!   a handle from `UsbDevice::Open()`. That is the platform
//!   `UsbDeviceHandleImpl` (`usb_device_handle_impl.cc`), which is in no slice,
//!   on a USB test gadget (`UsbTestGadget::Claim()` in
//!   `services/device/test/usb_test_gadget_impl.cc`). Each test returns at once
//!   unless `UsbTestGadget::IsTestEnabled()`. Own tests of the trait are in
//!   `usb_device_handle.rs`.
//! - `services/device/vibration/vibration_manager_impl_unittest.cc`,
//!   `VibrateThenCancel` and `VibrateNotifiesListener`: they go through
//!   `DeviceServiceTestBase` (`services/device/device_service_test_base.cc`),
//!   which is in no crate. They are ported as `vibrate_then_cancel` and
//!   `vibrate_notifies_listener`, which call the manager directly with the same
//!   inputs and expected values.
//!
//! All tests of `wifi_data_provider_common_unittest.cc` and of
//! `wifi_polling_policy_unittest.cc` are ported.
//!
//! ## Differences from the C++
//!
//! - Process-wide C++ statics are `thread_local!` in this crate: the binder
//!   overrides, the `WifiPollingPolicy` global, the `WifiDataProviderHandle`
//!   storage and factory, the vibration testing values and the registry of
//!   self-owned receivers. Each is per thread.
//! - `WeakPtr` is `Weak` from `Rc`. `RepeatingCallback` is `Rc<dyn Fn()>`.
//!   Callbacks are `Box<dyn FnOnce>`.
//! - Mojo calls are posted. `Remote::call` and `set_disconnect_handler`
//!   run later, as in the C++.
//! - `RemoteSet` has no lookup by id. The self-owned receivers, the power
//!   monitor clients and the time zone monitor clients keep their own
//!   `BTreeMap<u64, ...>`, in the order they were added.
//! - Factories and lookups that can fail return `Option` where the C++
//!   returns a null pointer.
//! - The catalog stores the path of each manifest, as indices into its own
//!   copy, not raw pointers. Its maps are `BTreeMap`s, and a later entry
//!   replaces an earlier one with the same name, as in the C++ map assignment.
//! - The Wi-Fi provider is `WifiDataProviderInstance`, whose scanner is the
//!   trait `WifiDataProviderScanner`, with `&self` methods. It is not the
//!   `WifiDataProviderBackend` of `services-device-geolocation-2`, which takes
//!   `&mut self`. No borrow of the scanner is held while a scan callback runs,
//!   so a WLAN callback that runs before `get_access_point_data()` returns can
//!   call back into the handle.
//! - `base::RefCountedBytes` is `Rc<RefCell<Vec<u8>>>` in `usb_device_handle.rs`.
//! - Protocol buffers and the platform libraries are traits or parameters:
//!   `perfetto_session` (the Perfetto SDK and the protocol buffers),
//!   `chrome_ml_holder` (`dlopen`, through `NativeLibraryLoader`) and
//!   `time_zone_monitor` (ICU, through `IcuRuntime`).
//! - `ReadTraceAsJson()` joins the packets with `TracePacket::raw_bytes_for_testing()`
//!   of `services-network-s5`, which is the only accessor that crate has. It
//!   concatenates the slices in order, as the C++ does.
//! - The C++ `CHECK_IS_TEST()` is an `assert!` in `get_chrome_ml_path`.
//! - Unsigned arithmetic in `get_trace_buffer_usage` wraps, as in C++.
//! - `TempScopedDirCleaner` and `ServiceProcessLauncherDelegate` have no
//!   code in the C++ that needs porting beyond their types and destructors,
//!   so only the traits are here. The switch headers hold only constants.

pub mod binder_overrides;
pub mod catalog;
pub mod chrome_ml_holder;
pub mod hid_report_type;
pub mod hid_switches;
pub mod perfetto_session;
pub mod platform_sensor_util;
pub mod power_monitor_message_broadcaster;
pub mod pref_names;
pub mod sensor_data_linux;
pub mod sensor_traits;
pub mod service_executable_switches;
pub mod service_manager_switches;
pub mod service_process_launcher_delegate;
pub mod temp_scoped_dir_cleaner;
pub mod time_zone_monitor;
pub mod tracked_preference;
pub mod usb_device_handle;
pub mod vibration_manager_impl;
pub mod wake_lock_features;
pub mod wifi_data_provider_common;
pub mod wifi_data_provider_handle;
pub mod wifi_polling_policy;
