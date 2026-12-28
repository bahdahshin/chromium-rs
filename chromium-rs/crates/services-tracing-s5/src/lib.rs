// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of the files of Chromium's `services/tracing` and of
//! `services/shape_detection` and `services/preferences` that this slice covers.
//!
//! The C++ files covered here:
//!
//! - `services/preferences/public/cpp/tracked/configuration.{h,cc}`: [`configuration`].
//! - `services/tracing/public/mojom/chrome_config_mojom_traits.{h,cc}`:
//!   [`chrome_config_mojom_traits`].
//! - `services/shape_detection/barcode_detection_provider_impl.{h,cc}`:
//!   [`barcode_detection_provider_impl`].
//!
//! ## State
//!
//! This crate has not been accepted, because the consumer host is not ported,
//! with its 16 C++ tests.
//!
//! ## Not ported
//!
//! - `services/tracing/perfetto/consumer_host.{h,cc}`: the consumer host of the
//!   Perfetto service. It needs the Perfetto consumer endpoint and the tracing
//!   service classes, which are not ported yet. Every row in `PORTED.tsv` is
//!   `missing`.
//! - `services/tracing/public/cpp/background_tracing/tracing_scenario.{h,cc}`:
//!   the background tracing scenarios, with their nested scenarios, rules and
//!   session handling. It is [`tracing_scenario`]. Perfetto's `TracingSession`
//!   is the trait [`tracing_scenario::TracingSession`], the scenario protos are
//!   the plain structs [`tracing_scenario::ScenarioConfig`] and
//!   [`tracing_scenario::NestedScenarioConfig`], and the process services are the
//!   trait [`tracing_scenario::ScenarioHost`]. Trace events and the
//!   `TRACE_EVENT_BEGIN` and `TRACE_EVENT_END` calls are not ported.
//!
//! This crate is not complete. A file with a `missing` row in `PORTED.tsv` does
//! not count as ported.
//!
//! ## Tests not ported
//!
//! The `consumer_host` tests are not ported, since `consumer_host` is not
//! ported. They are the 16 cases of
//! `services/tracing/perfetto/consumer_host_unittest.cc`.
//!
//! Of the 30 `TEST_F` cases of
//! `services/tracing/public/cpp/background_tracing/tracing_scenario_unittest.cc`,
//! 27 are ported in `tracing_scenario_tests.rs`. Three are not:
//! `TracingScenarioSystemBackendTest` `StartStop`,
//! `SystemConsumerNotAllowedByCallback` and `ScenarioConfigWithoutSystemBackend`.
//! They need the Perfetto system service over sockets, with `MockSystemService`,
//! `MockProducer` and the consumer connection factory of
//! `PerfettoTracedProcess`, which no crate here provides. The system backend
//! choice is ported, and `FeatureNotEnabled_1` and `FeatureNotEnabled_2` test it.
//!
//! The tests of `configuration.cc` and `chrome_config_mojom_traits.cc` are
//! written by hand from the C++ code, since these files have no unit test file
//! of their own.
//!
//! ## Differences from the C++
//!
//! - `prefs::TrackedPreferenceMetadata::name` is a `&'static str` where the C++
//!   has a `const char*`. Its reporting id is a `usize`, which is the C++
//!   `size_t`, and is stored as `u64` in the mojom struct.
//! - A `mojom::TrackedPreferenceMetadataPtr` is `Option<Box<...>>`, so a null
//!   entry is `None`. `clone_tracked_configuration` keeps `None` entries, as the
//!   C++ `StructPtr::Clone()` does.
//! - `chrome_config_mojom_traits::read` fills an existing `ChromeConfig`, as the C++
//!   `Read` does. It cannot fail, because a Rust `String` is always valid UTF-8.
//! - `BarcodeDetectionProviderImpl` logs nothing, since this crate has no
//!   logging. The C++ `DLOG(ERROR)` lines are dropped.
//! - The self-owned receivers of `BarcodeDetectionProviderImpl::create` are
//!   kept in a registry per thread, as in `services-device-s2`.

pub mod barcode_detection_provider_impl;
pub mod chrome_config_mojom_traits;
pub mod configuration;
pub mod tracing_scenario;

#[cfg(test)]
mod tracing_scenario_tests;
