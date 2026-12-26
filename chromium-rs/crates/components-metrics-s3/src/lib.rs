// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/metrics` and
//! `components/safe_browsing`, the third slice of the metrics files.
//!
//! Ported in full: `dwa/dwa_pref_names`, `dwa/dwa_recorder`,
//! `dwa/dwa_rotation_scheduler`, `dwa/dwa_entry_builder` (`dwa_entry_builder.{h,cc}`
//! and `dwa_entry_builder_base.{h,cc}`, which no other crate has),
//! `drive_metrics_provider`, `enabled_state_provider`, `histogram_encoder`,
//! `metrics_reporting_default_state`, `private_metrics/private_metrics_features`,
//! `structured/lib/event_storage`, `structured/lib/key_util`,
//! `structured/lib/persistent_proto`, `structured/lib/persistent_proto_internal`,
//! `structured/lib/key_data`, `structured/lib/key_data_provider`,
//! `version_utils`, `safe_browsing/core/common/scheme_logger`,
//! `safe_browsing/core/common/phishing_classifier/features`, the
//! `tailored_security_service` headers and `tailored_security_service_util`, and
//! `safe_browsing/core/browser/web_ui/safe_browsing_local_state_delegate.h`.
//! `structured/lib/arena_persistent_proto.h` is ported except for `arena()`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `structured/lib/arena_persistent_proto::ArenaPersistentProto::arena`: Rust
//!   has no protobuf arena to return.
//!
//! The `PORTED.tsv` file has one row for each function, with the reason for
//! each missing one.
//!
//! ## Tests not ported
//!
//! None. Every C++ test of the six test files is ported:
//! `drive_metrics_provider_unittest.cc`, `dwa/dwa_recorder_unittest.cc`,
//! `histogram_encoder_unittest.cc`, `structured/lib/persistent_proto_unittest.cc`
//! (both `PersistentProto` and `ArenaPersistentProto`, 11 tests each),
//! `safe_browsing/.../features_unittest.cc` and `scheme_logger_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - `EnabledStateProvider::is_reporting_enabled` takes the command line as an
//!   argument. The test override is per thread.
//! - `HashMetricName` is the trait [`histogram_encoder::MetricNameHasher`], and
//!   `HashFieldTrialName` is the trait
//!   [`dwa_recorder::FieldTrialNameHasher`]. The caller supplies both, so the
//!   known answers in the tests are the MD5 and SHA-1 values of the names.
//! - `EncodeHistogramDelta` pushes the new event onto a vector, instead of
//!   calling a callback that returns a slot.
//! - The denylist is read from a `FeatureList` passed in, not a global. The
//!   Android and iOS default names are not ported.
//! - `GetVersionString` takes the version number and the build flags as
//!   arguments. `GetOperatingSystemName` gives "CrOS" or "Linux", and the
//!   Windows, macOS and Android names are not ported.
//! - `GetMetricsReportingDefaultState` reads an unknown stored value as
//!   `DefaultUnknown`. The C++ casts the integer to the enum.
//! - `GetUserActionString` returns `None` where the C++ hits NOTREACHED.
//! - `DriveMetricsProvider::async_init` runs the drive query inline. The C++
//!   runs it on a background thread. The Windows and macOS lines are kept under
//!   `cfg!`, as the C++ uses `#if`.
//! - `DwaRecorder::get` is `DwaRecorder::with_global`, which uses a thread-local
//!   recorder. The C++ sequence checks are not ported.
//! - `DwaEntryBuilder` takes the public suffix list as an argument. The tests
//!   use a list that has only `com`, which gives the same registry-controlled
//!   domains for their hosts as the list that Chromium is built with.
//! - `DwaRotationScheduler` is the base scheduler of `components-metrics-s2`,
//!   built again here from its public parts, with the `DWA.InitSequence`
//!   histogram. The base crate is not changed.
//! - With a zero rotation period, a missing key is made for today. The C++
//!   `RandIntInclusive(0, -1)` has no defined result.
//! - A stored key that is not valid UTF-8 is a parse error in the proto reader,
//!   because `string` fields are `String`. The C++ reads its bytes.
//! - The `TailoredSecurityServiceObserver` methods have empty default bodies,
//!   as the C++ ones do.
//! - The persistent proto runs its reads, writes and deletes on one
//!   [`chromium_base::task::TaskQueue`], which the caller gives. The C++ uses a
//!   background sequence. A read posts its reply back to the queue, and a write
//!   posts its completion back, as the C++ replies do. The file is written with
//!   `write_file_atomically` from `components-prefs-s1`, and the write delay is
//!   kept here, since that crate's `ImportantFileWriter` always waits ten
//!   seconds. Its histograms are not recorded.
//! - `PersistentProtoInternal::get` and `get_mut` return `None` until the read
//!   has completed, where the C++ returns a null pointer. Rust has no operator
//!   that dereferences a null proto, so `operator->` and `operator*` are these.
//! - `ArenaPersistentProto` keeps its message without an arena. Its reads and
//!   writes are the same as `PersistentProto`.
//! - `KeyData` takes the clock, the random numbers and the primitives from the
//!   caller. Where the C++ `CHECK` on a missing or wrongly sized key fails,
//!   `KeyData::id` and `KeyData::hmac_metric` return 0. A zero rotation period
//!   keeps the key, where the C++ divides by zero.
//! - `generate_new_key` takes its random numbers from the caller, where the C++
//!   `UnguessableToken::Create()` takes them from the system.
//! - `KeyDataProvider` is a trait. The observer list is a field that the
//!   implementor gives, and `KeyDataProvider::observers` returns it.
//!
pub mod drive_metrics_provider;
pub mod dwa_entry_builder;
pub mod dwa_pref_names;
pub mod dwa_recorder;
pub mod dwa_rotation_scheduler;
pub mod enabled_state_provider;
pub mod histogram_encoder;
pub mod metrics_reporting_default_state;
pub mod phishing_classifier_features;
pub mod private_metrics_features;
pub mod safe_browsing_local_state_delegate;
pub mod scheme_logger;
pub mod structured;
pub mod tailored_security_notification_result;
pub mod tailored_security_outcome;
pub mod tailored_security_service_observer;
pub mod tailored_security_service_util;
pub mod version_utils;
