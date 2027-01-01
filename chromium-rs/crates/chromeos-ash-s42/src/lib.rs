// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the ChromeOS ash files of slice 42, in
//! `chromeos/ash/experiences/arc`, `chromeos/ash/services/bluetooth_config`,
//! `chromeos/ash/components/network`, `chromeos/ash/components/timezone` and
//! `chromeos/ash/experiences/extensions`. The full file list is in `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `chromeos/ash/experiences/arc/app/arc_app_constants.h`
//! - `chromeos/ash/experiences/arc/arc_platform_support.{h,cc}`
//! - `chromeos/ash/experiences/arc/process/arc_process.{h,cc}`
//! - `chromeos/ash/experiences/arc/session/arc_start_params.{h,cc}`
//! - `chromeos/ash/experiences/arc/session/arc_upgrade_params.{h,cc}`
//! - `chromeos/ash/experiences/arc/audio/audio_mojom_traits.{h,cc}`
//! - `chromeos/ash/experiences/arc/bluetooth/bluetooth_mojom_traits.{h,cc}`
//! - `chromeos/ash/experiences/arc/mojom/print_mojom_traits.{h,cc}`
//! - `chromeos/ash/components/heatmap/heatmap_palm_detector_impl.{h,cc}`
//! - `chromeos/ash/components/network/onc/onc_certificate_pattern.{h,cc}`
//! - `chromeos/ash/components/network/policy_certificate_provider.h`
//! - `chromeos/ash/components/timezone/timezone_util.{h,cc}`
//! - `chromeos/ash/experiences/extensions/common/telemetry/chromeos_system_extension_info.{h,cc}`
//! - `chromeos/ash/services/bluetooth_config/discovered_devices_provider.{h,cc}`
//! - `chromeos/ash/services/bluetooth_config/public/cpp/cros_bluetooth_config_util.{h,cc}`
//!
//! ## Not ported
//!
//! None of the files of the slice.
//!
//! ## Tests not ported
//!
//! None. The seven C++ unit tests of the slice are ported in the modules of
//! their files: `heatmap_palm_detector_impl_unittest.cc`,
//! `onc_certificate_pattern_unittest.cc`, `bluetooth_mojom_traits_unittest.cc`,
//! `arc_process_unittest.cc`, `arc_upgrade_params_unittest.cc`,
//! `chromeos_system_extension_info_unittest.cc` and
//! `cros_bluetooth_config_util_unittest.cc`. The other files have no C++ unit
//! test in the tree.
//!
//! ## Differences from the C++
//!
//! - `ArcPlatformSupport::Get()` is a thread-local registration with a guard.
//!   Dropping the guard clears it.
//! - `UpgradeParams` reads the command line that its constructor is given, not
//!   the process command line.
//! - `PolicyCertificateProvider` takes the certificate and scope types as type
//!   parameters. `ScopedObservationTraits` calls its add and remove methods.
//! - `ArcProcess` orders by `(state, Reverse(last_activity_time))`, which gives
//!   the C++ order without negating `i64::MIN`.
//! - `get_paired_device_name` returns UTF-16 code units, as `std::u16string`.
//! - The process-wide table of `chromeos_system_extension_info` is a value,
//!   `SystemExtensionRegistry`, built from a `CommandLine`, a `FeatureList` and
//!   a base32 decoder. Its scoped testing class is the registry itself: the
//!   caller keeps the earlier registry instead of the C++ restore on destruction.
//! - The `arc::mojom` Bluetooth, audio and print types are mirrored in their
//!   modules, since `chromium-mojom` does not generate them. Serialization is
//!   not in this crate: the traits are functions over the mirrored values.
//! - `timezone_util` takes `CrosSettings` and `TimezoneSettings` as parameters
//!   instead of reading the singletons.
//! - In `print_mojom_traits`, the vertical DPI of a resolution is the width, as
//!   the C++ `StructTraits` returns it. The `PrinterCapabilities` `Read` is
//!   `printer_capabilities_read_not_reached`, which panics, as the C++ marks it
//!   NOTREACHED.
//! - `HeatmapPalmDetectorImpl` keeps the reconnect timer as a task of the
//!   `TaskQueue`. A `Start` with a device path that is not UTF-8 sends no
//!   request, since the mojom `heatmap_hidraw_device` is a `String`. A `Start`
//!   with no service connection returns without a request. The crop values are
//!   narrowed to the `uint8` fields of the mojom struct. The C++
//!   `LOG(ERROR)` for an unknown model is not written. Its `Drop` cancels the
//!   pending reconnect.
//! - `OncCertificatePattern` takes a `&dyn X509Certificate`. Its tests use a
//!   fake certificate with the principals of `client_1.pem` (issuer "B CA",
//!   subject "Client Cert A", checked with OpenSSL).

pub mod arc_app_constants;
pub mod arc_platform_support;
pub mod arc_process;
pub mod arc_start_params;
pub mod arc_upgrade_params;
pub mod audio_mojom_traits;
pub mod bluetooth_mojom_traits;
pub mod chromeos_system_extension_info;
pub mod cros_bluetooth_config_util;
pub mod discovered_devices_provider;
pub mod heatmap_palm_detector_impl;
pub mod onc_certificate_pattern;
pub mod policy_certificate_provider;
pub mod print_mojom_traits;
pub mod timezone_util;
