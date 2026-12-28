// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the ChromeOS attestation, boca receiver and boca session
//! request files of `chromeos/ash/components`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Nothing in the listed files is left out.
//!
//! ## Tests not ported
//!
//! None of the C++ tests is left out. Each test is ported, but some of them
//! differ in form:
//!
//! - `audio_devices_pref_handler_impl_unittest.cc`: each `TEST_P` runs once
//!   for the input device and once for the output device, in one `#[test]`.
//!   The C++ runs them as two gtest parameter cases. The tests that return
//!   early for input in C++ do the same here.
//! - `upload_token_request_unittest.cc`: `UploadTokenAndSucceed` and
//!   `UploadTokenAndFail` use a fake sender that calls the request's hooks
//!   directly. The C++ tests run the request against an `EmbeddedTestServer`
//!   over HTTP. The HTTP stack is not in this crate.
//!
//! ## Differences from the C++
//!
//! - Attestation: the singleton is a `thread_local`. `initialize` takes the
//!   client and a `DelayedTasks` queue as parameters. The client is wrapped
//!   in `ClientFeatures`, which adapts `AttestationClient` to the local
//!   `FeaturesClient` trait. The UMA sink is passed to
//!   `AttestationFlowStatusReporter::new` as a `Histograms` value, not read
//!   from a global.
//! - `STATUS_UNEXPECTED_DEVICE_ERROR` is defined in `attestation/interface.proto`,
//!   which is not in the source tree, so the Rust enum cannot name it. The
//!   failure test in `attestation_features.rs` uses `STATUS_DBUS_ERROR`,
//!   another non-success status, and the test comment says so.
//! - The traffic annotations `kTrafficAnnotation` of the two request classes
//!   are ported as `TRAFFIC_ANNOTATION` constants with the C++ text and ids.
//!   `BocaRequestDelegate` has no method that takes them, so the requests do
//!   not send them.
//! - `util.rs` only delegates to `chromeos_ash_s16::boca_util`. It does not
//!   duplicate it.
//! - Audio preferences: the handler is kept in an `Rc`, so the pref observers
//!   hold a `Weak` to it. Its settings are `RefCell`s, because the trait
//!   methods take `&self`. `register_prefs` takes a `PrefRegistry`, not a
//!   `PrefRegistrySimple`, so that the registry can be handed to a
//!   `PrefServiceFactory`. The clock for last-seen timestamps is injected as
//!   a `Clock`. `new` uses the system clock, and the C++ override of
//!   `Time::Now()` is replaced by a `TestClock` in the tests.
//! - `GetDeviceActive` returns `Option<(bool, bool)>` instead of two out
//!   parameters. For an inactive device it returns `(false, false)`. C++ leaves
//!   `activate_by_user` at the caller's value in that case.
//! - `GetOutputVolumePrefValue` and `GetInputGainPrefValue` return `0.0` when
//!   the stored value is missing or is not a number after the migration. The
//!   C++ code takes the value of an optional here without a default.
//! - `GetInputGainValue` with no device returns the default gain. C++ `DCHECK`s
//!   the device. `GetUserPriority` treats a non-integer stored value as no
//!   priority. `FindDouble` accepts an integer value, as the C++ does.
//! - `DropLeastRecentlySeenDevices` uses a stable sort. The C++ `std::sort`
//!   leaves the order of equal timestamps unspecified.
//! - The JSON request bodies write their keys in sorted order, because
//!   `Dict` is a `BTreeMap`, as `base::DictValue` writes them.

pub mod attestation_features;
pub mod attestation_flow_status_reporter;
pub mod audio_devices_pref_handler_impl;
pub mod get_receiver_connection_info_request;
pub mod kiosk_receiver_parser;
pub mod start_kiosk_receiver_request;
pub mod stub_attestation_features;
pub mod upload_token_request;
pub mod util;
