// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's services/device, services/audio,
//! services/screen_ai and services/on_device_model/ml.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files
//!
//! - `services/device/fingerprint/fingerprint.h`
//! - `services/device/generic_sensor/platform_sensor_fusion_algorithm.h` and `.cc`
//! - `services/device/geolocation/location_coarsener.h` and `.cc`
//! - `services/device/public/cpp/bluetooth/bluetooth_utils.h` and `.cc`
//! - `services/device/public/cpp/generic_sensor/platform_sensor_configuration.h` and `.cc`
//! - `services/device/usb/scoped_libusb_device_ref.h` and `.cc`
//! - `services/device/usb/scoped_libusb_device_handle.h` and `.cc`
//! - `services/device/usb/usb_interface_detach_allowlist.h` and `.cc`
//! - `services/screen_ai/public/cpp/metrics.h` and `.cc`
//! - `services/screen_ai/screen_ai_library_wrapper.h`
//! - `services/audio/muteable.h`, `snoopable.h`, `loopback_source.h`
//! - `services/audio/loopback_coordinator.h` and `.cc`
//! - `services/audio/output_tapper.h` and `.cc`
//! - `services/audio/realtime_audio_thread.h` and `.cc`
//! - `services/on_device_model/ml/chrome_ml_tool_types.h` and `.cc`
//! - `services/on_device_model/ml/chrome_ml_types.h`
//! - `services/on_device_model/ml/chrome_ml_api.h` and `.cc`
//!
//! ## Not ported
//!
//! - `RealtimeAudioThread::GetRealtimePeriod()` is compiled for Apple only.
//!   The value is kept in the struct, and nothing reads it on Linux.
//! - The `kInvalidPlatformFile` definition in `chrome_ml_api.cc` is for
//!   Windows only, where `PlatformFile` is a `void*`.
//! - `Fingerprint::Create()` is implemented by each platform. Only the trait is
//!   here.
//! - The S2 geometry (`third_party/s2cellid`) is not in any crate. Its two calls
//!   are the trait `location_coarsener::S2Cells`, which the caller supplies.
//! - `base::Thread` is not in `chromium-base`. The thread is the trait
//!   `realtime_audio_thread::BaseThread`, which the caller supplies.
//! - libusb is not in the tree. Its calls are the traits
//!   `scoped_libusb_device_ref::LibusbDeviceOps`.
//! - The headers of Dawn, WebGPU and TensorFlow Lite are not in the tree. Their
//!   types are opaque `usize` handles in `chrome_ml_api`.
//! - `base::i18n::LanguageTagConverter` and `base::HashMetricName()` are not in
//!   any crate. They are the traits `metrics::LanguageTagConverter` and
//!   `metrics::MetricNameHasher`, which the caller supplies.
//! - `ScreenAILibraryWrapper::Load()` and the other functions that load the
//!   library are traits. The library itself is not called here.
//!
//! ## Tests not ported
//!
//! - The S2 cell-centre checks of `LocationCoarsenerTest.CoarsensPositionAndStripsSensitiveFields`
//!   and `LocationCoarsenerTest.EquatorAndPrimeMeridian` are not ported. They
//!   compare the position with the centre of a level 11 S2 cell, which the S2
//!   library computes. The S2 library is not in the source tree of this slice,
//!   so its expected values cannot be derived here. The rest of both tests is
//!   ported as `coarsens_position_and_strips_sensitive_fields` and
//!   `equator_and_prime_meridian`.
//!
//! The other C++ tests are ported with the same inputs and expected values:
//! the loopback coordinator (17 tests), the location coarsener (8 tests, two of
//! them without their S2 cell-centre checks), the USB interface detach
//! allowlist (5) and the screen AI metrics (4).
//!
//! Two of the ported tests use stand-ins for a library that is not in the tree.
//! The location tests use `IdentityS2`, which performs the normalisation of
//! `S2LatLng` and returns the point as the cell centre. The metrics tests use a
//! FNV hash for `base::HashMetricName()`, and check which name is hashed.
//!
//! ## Differences from the C++
//!
//! - Observers, listeners and sources are shared with `Rc`, and the C++ raw
//!   pointers become `Weak`. A dropped object is skipped, where the C++ would
//!   use a dangling pointer. Members and observers are kept in `BTreeMap`s keyed
//!   by address, so they are visited in the C++ order.
//! - `LoopbackCoordinator` and `LoopbackGroupObserver` take `&self`, and keep
//!   their state in a `RefCell`. Each callback runs after the borrow is
//!   released, so a callback may call back into the coordinator. `ForEachMember`
//!   runs its callback on a copy of the members.
//! - The C++ `CHECK(loopback_source)` is not needed, since a source is never
//!   null. The `Member::operator<` friend functions, which allow lookup by
//!   pointer, are `Member::key`: the maps are keyed by address.
//! - `Muteable`, `Snoopable` and `Snooper` take `&self`, so that the sources can
//!   be shared. `Snooper::on_data` runs on the realtime thread in the C++.
//! - `OutputTapper` holds the listener in an `Rc<RefCell<L>>`. The listener is
//!   borrowed only while the provider is called.
//! - `LocationCoarsener` takes the random numbers and the clock. `new()` uses
//!   the system random numbers and clock, and `with_sources()` takes others.
//! - The metrics function takes the converter and the hasher as parameters.
//! - `ScreenAILibraryWrapper::set_file_content_functions` gives the buffer as a
//!   slice, so its length is the buffer size.
//! - `ScopedLibusbDeviceRef` and `ScopedLibusbDeviceHandle` call libusb only for
//!   a non-null device or handle. A `PlatformUsbDevice` of 0 is null.
//!   `ScopedLibusbDeviceRef::clone` does not ref a null device, where the C++
//!   calls `libusb_ref_device()` on it.
//! - In `chrome_ml_api`, C strings are owned `String`s, arrays are `Vec`s, and
//!   the function tables are structs of `fn` pointers. The strings that come
//!   from the library (generated text, thoughts, tool call fields, transcripts,
//!   error messages and the fatal error message) are `String`s, so they must
//!   be valid UTF-8. This crate does not convert other bytes: a caller that
//!   receives bytes that are not UTF-8 has to decide how to handle them. The
//!   tokenizer data is `Vec<u8>` and the session texts are `&[u8]`. `ChromeMLModelData` has
//!   the C++ defaults: every file is `kInvalidPlatformFile`.
//! - The C++ `kInvalidPlatformFile`, `kMinTopK` and `kMinTemperature` are
//!   constants of the same names in Rust style.
//! - The C++ member initialisers of `ChromeMLASRStreamOptions`,
//!   `ChromeMLGenerateOptions` and `ChromeMLExecuteOptions` are the `Default`
//!   values of those structs. `ChromeMLModelDescriptor`,
//!   `ChromeMLAdaptationDescriptor` and `ChromeMLGenerateOutput` have no
//!   `Default`, because they hold a required value (the model data, or the
//!   status); their initialisers are written by the caller.

pub mod bluetooth_utils;
pub mod chrome_ml_api;
pub mod chrome_ml_tool_types;
pub mod chrome_ml_types;
pub mod fingerprint;
pub mod location_coarsener;
pub mod loopback_coordinator;
pub mod loopback_source;
pub mod metrics;
pub mod muteable;
pub mod output_tapper;
pub mod platform_sensor_configuration;
pub mod platform_sensor_fusion_algorithm;
pub mod realtime_audio_thread;
pub mod scoped_libusb_device_handle;
pub mod scoped_libusb_device_ref;
pub mod screen_ai_library_wrapper;
pub mod snoopable;
pub mod usb_interface_detach_allowlist;
