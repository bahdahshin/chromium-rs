// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the Chrome OS nearby, smart dim, smart charging, arc policy,
//! remote apps, secure channel, browser actuator, companion text finder and
//! context hub memory bank C++ files of this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Mojo bindings and Mojo pipes: receivers and remotes are modelled by
//!   traits (`NearbyConnections`, `AnnotationAgent`, `Model`, ...); no Mojo
//!   runtime is used.
//! - The protobuf messages `assist_ranker` RankerExample/Feature/
//!   ExamplePreprocessorConfig and `power_manager` UserChargingEvent/
//!   ChargeHistoryState are modelled as plain Rust structs (`Vec<u8>` for
//!   strings); no protobuf code is generated.
//! - `chaps::KeyPermissions` is taken as the trait `KeyPermissionsProto`.
//! - Preference services are taken as traits (`PlatformKeysPrefs`,
//!   `ProfilePrefRegistry`, `LocalStatePrefRegistry`, `ReportingSettings`).
//! - Histograms are written to a `&Histograms` shim from `chromium-base`
//!   passed as a parameter, not to the global UMA system.
//! - Blink and Chrome OS sources not in the slice are not depended on:
//!   `chrome-browser-s32` is not a dependency of this crate because it does
//!   not build at the moment.
//! - Threads, task posting and sequencing are replaced by direct calls; the
//!   `UiTaskPoster` trait takes over the posting of work to the UI thread.
//!
//! ## Tests not ported
//!
//! - `nearby_endpoint_finder_impl_unittest.cc`: the test
//!   `DISABLED_FailInjectingEndpoint` is not ported, because the C++ test is
//!   disabled with the `DISABLED_` prefix. The other three tests are ported in
//!   `nearby_endpoint_finder_impl.rs` with a fake `NearbyConnections` that keeps
//!   the callbacks until the test runs them.
//! - `bluetooth_adapter_manager_unittest.cc`: the six C++ tests are ported in
//!   `bluetooth_adapter_manager.rs` with a fake adapter, service and receiver.
//!   The C++ tests run twice, with and without the Floss feature flag. The
//!   manager does not read that flag, so each test runs once here.
//! - `smart_charging_ukm_logger_unittest.cc`: both C++ tests are ported in
//!   `smart_charging_ukm_logger.rs` with a fake `UkmRecorder` that keeps the
//!   recorded entries. The expected metrics are checked by their hashed names.
//! - `local_actuation_wire_format_unittest.cc`: the eight C++ tests are ported
//!   in `local_actuation_wire_format.rs` under the same behaviour with
//!   snake_case names (for example `RoundTripsEmptyPayload` becomes
//!   `round_trips_empty_payload`).
//!
//! ## Differences from the C++
//!
//! - `now` is a parameter of `ArcAppInstallPolicyData` methods instead of
//!   `base::TimeTicks::Now()`, so the tests can pass a fixed time.
//! - C++ `CHECK` failures are `assert!` (these panic in Rust); they are
//!   documented on the functions that have them.
//! - The order of evaluation of the operands of `|` in
//!   `ExamplePreprocessor::process` follows the written order of Rust.
//! - Randomness for generated endpoint ids and ids uses `std::collections::
//!   RandomState` instead of the Chromium random number generator.
//! - The `nearby` factory global of the C++ is a `thread_local!` in Rust.
//! - Mach message sizes of `local_actuation_wire_format` (header 24 bytes,
//!   `natural_t` 4 bytes) are written out as constants and are not compared
//!   against the Mach headers of the tree.
//! - `Weak` references replace raw `base::WeakPtr` callbacks; callbacks run
//!   outside of `RefCell` borrows.
//! - The copyright header is kept, and the `TextFinder` rect argument of
//!   `DidFinishAttachment` is dropped because the C++ does not use it.
//! - `DownloadWorker::initialize_from_component` sets the metadata fields only
//!   when the whole metadata is valid. The C++ also clears them when only the
//!   input or output nodes are invalid; the Rust keeps the earlier values.
//! - `ExampleFloatIterator` walks the features in key order. The order of a
//!   protobuf map is not defined.
//! - A key entry of the profile preferences that is not a dictionary is never
//!   read as corporate.
//! - `FakeIdGenerator` returns an empty id after its last id.
//! - The remote apps tests use valid URLs (`https://icon.example/`) where the
//!   C++ tests use `GURL("icon_url")`, which is not a valid URL.

pub mod als_samples;
pub mod arc_app_install_policy_data;
pub mod bluetooth_adapter_manager;
pub mod download_worker;
pub mod example_preprocessing;
pub mod id_generator;
pub mod key_permissions_util;
pub mod local_actuation_wire_format;
pub mod memory_bank;
pub mod metric_reporting_prefs;
pub mod nearby_endpoint_finder_impl;
pub mod remote_apps_model;
pub mod smart_charging_ukm_logger;
pub mod text_finder;
