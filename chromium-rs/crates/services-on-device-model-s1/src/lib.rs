// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of one slice of Chromium's on-device model
//! service and its device, USB and printing neighbours.
//!
//! ## C++ files covered
//!
//! - `services/on_device_model/ml/chrome_ml_audio_buffer.{h,cc}`
//! - `services/on_device_model/backend_session.h`, `backend_model.{h,cc}`,
//!   `backend.h`
//! - `services/on_device_model/public/cpp/model_assets.{h,cc}`,
//!   `service_client.{h,cc}`, `cpu.{h,cc}`
//! - `services/webnn/ort/context_provider_ort.{h,cc}`, `trivial_model.h`
//! - `services/webnn/public/cpp/ml_tensor_usage.h`,
//!   `webgpu_context_properties.h`, `webnn_features.{h,cc}`
//! - `services/device/generic_sensor/generic_sensor_consts.h`
//! - `services/device/geolocation/geolocation_provider.h`
//! - `services/device/public/cpp/generic_sensor/sensor_reading.{h,cc}`
//! - `services/device/public/cpp/geolocation/geoposition.{h,cc}`,
//!   `location_provider.h`, `location_system_permission_status.h`
//! - `services/device/usb/usb_error.{h,cc}`, `usb_context.{h,cc}`
//! - `printing/backend/cups_deleters.{h,cc}`, `print_backend.{h,cc}`,
//!   `print_backend_consts.{h,cc}`
//!
//! ## Not ported
//!
//! - `PrintBackend::GetPrinterCapsAndDefaults` and
//!   `PrintBackend::GetPaperPrintableArea` are Windows-only and not ported.
//! - `print_backend_consts.cc`: `kLocationTagName`, which is only for Windows,
//!   is not ported.
//! - `ServiceClient::GetWeakPtr` and `ServiceClient::GetSafeRef` are not
//!   ported. They need the client to be owned by an `Rc`, and here it is owned
//!   by value.
//! - `PrintBackend::CreateInstanceImpl` builds the platform backend, which is
//!   not in this slice. `create_instance` takes it as a parameter.
//! - `GeolocationProvider::GetInstance` falls back to the production provider,
//!   `GeolocationProviderImpl::GetInstance`, which is in another slice.
//!   `get_instance` takes that fallback as a parameter.
//! - `PrefetchFile` on Windows (which runs on a thread pool) is not ported.
//!   Only the Linux and ChromeOS call is.
//!
//! ## Tests not ported
//!
//! - `printing/backend/print_backend_unittest.cc`:
//!   `MANUAL_EnumeratePrintersSomeInstalled` and
//!   `MANUAL_EnumeratePrintersNoneInstalled` test the platform print backend
//!   that `CreateInstanceImpl` builds (CUPS), which is not in this crate. The
//!   Paper tests are ported.
//! - `services/device/usb/usb_context_unittest.cc`: `GracefulShutdown` is
//!   ported with a fake libusb, which the caller supplies through `LibUsb`.
//! - `services/on_device_model/public/cpp/model_assets_unittest.cc`: all eleven
//!   tests are ported, against a temporary directory.
//!
//! ## Differences from the C++
//!
//! - The `base::File` of the C++ is `BaseFile`, a `std::fs::File` that may be
//!   invalid. Its file descriptors are closed when it is dropped, not on a
//!   thread pool.
//! - The fingerprints are byte strings (`&[u8]`, `Vec<u8>`), as the C++
//!   `std::string` fingerprints are. The Dawn version is passed in by the
//!   caller, because the Dawn library is not in the tree. The Chrome version
//!   number is passed in as well.
//! - `load_model_assets` takes the program fingerprint and a `FilePrefetch`.
//!   The OS read-ahead call is a trait for the same reason.
//! - `ModelFile::file()` and `path()` return `Option`, where the C++ CHECKs
//!   which alternative is held.
//! - `ServiceClient` gets its remote as a `ServiceRemote`. Its disconnect
//!   notifications are queued by the remote and run by
//!   `ServiceClient::poll_disconnects`, which the event loop calls. The C++
//!   runs them inside the mojo dispatch.
//! - `UsbContext` takes its libusb calls from a `LibUsb` trait, and its
//!   `libusb_context*` as the opaque `PlatformUsbContext` value.
//! - `device::SensorReading` is a union in C++. Here it holds
//!   `SensorReadingRaw`, and its typed views are copied in and out, with the
//!   same field positions.
//! - The `SysInfo` values of `IsCpuCapable` (physical memory and processor
//!   count) are passed in.
//! - The `Feature` definitions of the WebNN, on-device-model and device features
//!   that are not in the tree are passed in by the caller. The on-device-model
//!   ones come from `services_webnn_s1`.
//! - `webnn::MLTensorUsage` is a `BTreeSet` of flags, in place of
//!   `base::EnumSet`.
//! - The libcups handles are opaque `usize` values, and the libcups frees are
//!   the `CupsFree` trait, which the caller supplies.
//! - `GeolocationProvider::SetInstanceForTesting` keeps its instance per thread,
//!   as a weak reference. The C++ keeps a raw pointer in a global.
//! - `PrintBackend` is an `Arc<dyn PrintBackend + Send + Sync>`, and the
//!   test backend set by `set_print_backend_for_testing` is held as a `Weak`
//!   reference in a thread-local, so the caller keeps the backend alive as in
//!   the C++.
//! - Logging (`LOG`, `VLOG`, `DLOG`) is not ported.

pub mod backend;
pub mod backend_model;
pub mod backend_session;
pub mod chrome_ml_audio_buffer;
pub mod context_provider_ort;
pub mod cpu;
pub mod cups_deleters;
pub mod generic_sensor_consts;
pub mod geolocation_provider;
pub mod geoposition;
pub mod location_provider;
pub mod location_system_permission_status;
pub mod ml_tensor_usage;
pub mod model_assets;
pub mod print_backend;
pub mod print_backend_consts;
pub mod sensor_reading;
pub mod service_client;
pub mod trivial_model;
pub mod usb_context;
pub mod usb_error;
pub mod webgpu_context_properties;
pub mod webnn_features;
