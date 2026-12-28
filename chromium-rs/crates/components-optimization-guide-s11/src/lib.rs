// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of one slice of Chromium's
//! `components/optimization_guide/core/model_execution` and of some
//! neighbouring files: password manager, Zucchini type headers.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/optimization_guide/core/model_execution/performance_class.{h,cc}`:
//!   [`performance_class`]
//! - `components/zucchini/type_dex.h`: [`type_dex`]
//! - `components/zucchini/type_elf.h`: [`type_elf`]
//! - `components/password_manager/content/common/credential_manager_mojom_traits.{h,cc}`:
//!   [`credential_manager_mojom_traits`]
//! - `components/password_manager/core/browser/actor_login/internal/actor_login_metrics.{h,cc}`:
//!   [`actor_login_metrics`]
//! - `components/password_manager/core/common/password_manager_ui.{h,cc}`:
//!   [`password_manager_ui`]
//!
//! ## Not ported
//!
//! - Nothing else in these files is left out. The Chrome for Testing branch of
//!   the performance class (`CHROME_FOR_TESTING`) is compiled behind
//!   `BUILD_WITH_CHROME_FOR_TESTING`, which is false in this port, as the
//!   internal build flag is.
//!
//! ## Tests not ported
//!
//! - `performance_class_unittest.cc`,
//!   `EnsurePerformanceClassAvailable_DisconnectNotifiesAllSubscribers`: the
//!   second subscriber reconnects the service from inside its disconnect
//!   callback, with `ServiceClient::add_pending_usage`. The callbacks of
//!   `services-on-device-model-s1`'s `ServiceClient` run inside
//!   `poll_disconnects(&mut self)` and get only the reason, so they cannot reach
//!   the client. That call cannot be made here. The rest of the test is ported.
//! - `PerformanceClassPossibleHintsTest::SetUp` skips the test when the machine
//!   has no CPU support. The tests give the classifier a fixed 16 GiB and eight
//!   processors instead, so they always run.
//! - `actor_login_metrics` and the credential manager traits have no C++ unit
//!   tests in this slice. `password_manager_ui_unittest.cc` is ported.
//! - The `kOnDeviceModelFetchPerformanceClassEveryStartup` feature and the other
//!   startup tests run against a fake service. The C++ fake is
//!   `FakeServiceLauncher` in `services/on_device_model/public/cpp/test_support`.
//!   This port does not port it: `FakeRemote` in `performance_class/tests.rs`
//!   answers the calls these tests make.
//!
//! ## Differences from the C++
//!
//! - Global state is passed in. [`performance_class::ClassifierEnvironment`]
//!   holds the feature list, the UMA histograms (a [`chromium_base::metrics::Histograms`]),
//!   the command line, the total memory and processor count, and the browser
//!   version. `base::SysInfo` and `version_info::GetVersionNumber()` are not
//!   ported, so the caller supplies them. `set_features` replaces the feature
//!   list, as the C++ tests do with `ScopedFeatureList`.
//! - The service is `Rc<RefCell<ServiceClient<R>>>`, where the C++ has a
//!   `base::SafeRef<ServiceClient>`. The service calls are the trait
//!   `performance_class::PerformanceInfoRemote`, which extends the
//!   `ServiceRemote` of `services-on-device-model-s1`. Disconnects are reported
//!   when the event loop calls `ServiceClient::poll_disconnects`.
//! - `GetSafeRef` gives a [`performance_class::WeakPerformanceClassifier`], as
//!   `content-public-s3` does for `GetSafeRef`. A `SafeRef` is never null, and
//!   the weak handle can give `None` once the classifier is destroyed.
//! - `ScheduleEvaluation` posts to the [`chromium_base::task::TaskQueue`] that
//!   the caller passes, instead of the current sequenced task runner.
//! - `FeatureParam` only reads `ParamValue` types, and the list features are
//!   strings. The classifier reads its string feature parameters with the same
//!   rule as `FeatureParam` (no value or an empty value gives the default).
//! - `OnDeviceModelPerformanceClass` is an `i32` enum with the C++ values. A
//!   number outside `0..=11` from the command line or the prefs gives `Unknown`,
//!   as in C++.
//! - `operator<<` is `fmt::Display`. `StateToString` in `password_manager_ui`
//!   is a `String` function, and the state is an `i32` newtype so that out of
//!   range values can be printed as the C++ test does.
//! - `GetMinimumVramRequired` and the "Enough VRAM" property are compiled and
//!   type checked, but they are behind `BUILD_WITH_INTERNAL_OPTIMIZATION_GUIDE`,
//!   which is false in this port, as in a public build.
//! - Mojo's `DeviceInfo::vendor_id` and `device_id` are `i32` in the Rust
//!   bindings. They are printed as `u32`, which is how the C++ `%x` prints them.
//! - Credential Management: mojo string16 becomes `String`. A UTF-16 string
//!   with an unpaired surrogate cannot be sent, and
//!   `credential_manager_mojom_traits::credential_info_to_mojom` returns `None`
//!   for it. The C++ data views become whole-struct conversions, and `Read`
//!   failures become `None`.
//! - `url::SchemeHostPort` is built with the `ICU` trait `Idna`, which the
//!   caller supplies. `GURL` is read with `url_parse_s1::gurl`.
//! - The enumerations of `type_dex.h` and `type_elf.h` are constants with the
//!   type of the field they are compared with. `Instruction::new` is the
//!   constexpr constructor. The C++ default constructor leaves the opcode,
//!   layout and format unset; that is not ported, because a Rust value needs
//!   them set.
//! - The `kByteCode` table has the 64 entries of the C++, in the same order. It
//!   is not indexed by opcode: a `variant` of N covers N successive opcodes.
//! - The `TEST` and `TEST_F` of `performance_class_unittest.cc` are ported in
//!   `performance_class/tests.rs`, and two tests are added there for
//!   `ScheduleEvaluation` and the feature names.

pub mod actor_login_metrics;
pub mod credential_manager_mojom_traits;
pub mod password_manager_ui;
pub mod performance_class;
pub mod type_dex;
pub mod type_elf;
