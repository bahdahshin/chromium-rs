// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `services/device/generic_sensor`, `services/device/hid`,
//! `services/device/public/cpp/hid`, `services/device/public/cpp/compute_pressure`,
//! `services/device/serial`, `services/metrics/public/cpp` and
//! `services/data_decoder/public/cpp`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported C++ files
//!
//! - `services/device/generic_sensor/orientation_util.h` and `.cc`: `orientation_util`.
//! - `services/device/public/cpp/hid/hid_device_filter.h` and `.cc`: `hid_device_filter`.
//! - `services/device/public/cpp/hid/hid_blocklist.h` and `.cc`: `hid_blocklist`.
//! - `services/device/hid/hid_device_info.h` and `.cc`: `hid_device_info`.
//! - `services/device/public/cpp/compute_pressure/cpu_pressure_converter.h` and `.cc`:
//!   `cpu_pressure_converter`.
//! - `services/device/serial/bluetooth_serial_port_impl.h` and `.cc`:
//!   `bluetooth_serial_port_impl`.
//! - `services/data_decoder/public/cpp/decode_image.h` and `.cc`: `decode_image`.
//! - `services/metrics/public/cpp/mojo_ukm_recorder.h` and `.cc`:
//!   `mojo_ukm_recorder`. The C++ header has no unit test.
//!
//! ## Not ported
//!
//! Every C++ file of this crate is ported.
//!
//! ## Tests not ported
//!
//! No C++ test of this crate is left out.
//!
//! `bluetooth_serial_port_impl_unittest.cc`: its 14 tests are ported in
//! `bluetooth_serial_port_impl::tests`. The test
//! `FlushReadWhilePipeFullAndReadNewPipe` models the free space of the output
//! pipe with the writer `CappedWriter` of the tests, through a test hook of the
//! port, since `chromium-mojom` does not report the free space of a pipe.
//!
//! `services/data_decoder/public/cpp/decode_image` has no unit test file in the
//! C++ tree. Its tests in `decode_image::tests` check the behaviour the C++
//! code states.
//!
//! The C++ tests of these files are ported in the `tests` module of each Rust
//! module: `hid_device_filter_unittest.cc` in `hid_device_filter::tests`,
//! `hid_device_info_unittest.cc` in `hid_device_info::tests`,
//! `hid_blocklist_unittest.cc` in `hid_blocklist::tests` and
//! `cpu_pressure_converter_unittest.cc` in `cpu_pressure_converter::tests`.
//! `orientation_util` has no C++ unit test; its tests are the crate's own.
//!
//! The C++ `test_report_descriptors.cc` is not in any slice. The tests use a
//! copy of the descriptors they need, in `test_report_descriptors`, which is
//! compiled for tests only.
//!
//! ## Differences from the C++
//!
//! - `ComputeOrientationEulerAnglesFromRotationMatrix` takes the nine matrix
//!   values as a `&[f64; 9]` instead of a `std::vector<double>`, so the size
//!   check is done by the type.
//! - `HidBlocklist::Get()` is not a singleton. `HidBlocklist::new` reads the
//!   feature parameter from a `FeatureList` passed in, and the methods that
//!   check the `disable-hid-blocklist` switch or a feature take them as
//!   arguments.
//! - `HidDeviceInfo` takes the random source for its GUID, and the blocklist,
//!   feature list and command line as arguments.
//! - `HidDeviceInfo` is not reference counted here. Callers choose `Rc` or
//!   `Arc`.
//! - `CpuPressureConverter` takes its random source as `Rc<dyn Random>`. The
//!   C++ uses the global generator.
//! - The randomization timer of `SharedRandomizationState` is not run here. The
//!   owner calls `on_timer_fired` once `randomization_time()` has passed.
//! - `g_shared_state` is a thread-local `Weak`, not a process global. The
//!   state is shared by the converters of one thread.

pub mod bluetooth_serial_port_impl;
pub mod cpu_pressure_converter;
pub mod decode_image;
pub mod hid_blocklist;
pub mod hid_device_filter;
pub mod hid_device_info;
pub mod mojo_ukm_recorder;
pub mod orientation_util;

#[cfg(test)]
mod test_report_descriptors;
