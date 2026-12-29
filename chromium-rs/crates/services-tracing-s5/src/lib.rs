// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of the files of Chromium's `services/tracing` and of
//! `services/shape_detection` and `services/preferences` that this slice covers.
//!
//! The C++ files covered here:
//!
//! - `services/tracing/perfetto/consumer_host.{h,cc}`: [`consumer_host`].
//! - `services/preferences/public/cpp/tracked/configuration.{h,cc}`: [`configuration`].
//! - `services/tracing/public/mojom/chrome_config_mojom_traits.{h,cc}`:
//!   [`chrome_config_mojom_traits`].
//! - `services/shape_detection/barcode_detection_provider_impl.{h,cc}`:
//!   [`barcode_detection_provider_impl`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The `TRACE_EVENT_BEGIN` and `TRACE_EVENT_END` calls, and their named tracks,
//!   of `services/tracing/public/cpp/background_tracing/tracing_scenario.cc` are
//!   not ported. The rest of that file and of its header is in
//!   [`tracing_scenario`], with Perfetto's `TracingSession` as the trait
//!   [`tracing_scenario::TracingSession`], the scenario protos as the plain structs
//!   [`tracing_scenario::ScenarioConfig`] and
//!   [`tracing_scenario::NestedScenarioConfig`], and the process services as the
//!   trait [`tracing_scenario::ScenarioHost`].
//!
//! This crate is not complete. A file with a `missing` row in `PORTED.tsv` does
//! not count as ported.
//!
//! ## Tests not ported
//!
//! The 16 `TEST_F` cases of `services/tracing/perfetto/consumer_host_unittest.cc`
//! are ported in `consumer_host_tests.rs`. They run on a fake of the Perfetto
//! service, which is described in that file.
//!
//! Of the 30 `TEST_F` cases of
//! `services/tracing/public/cpp/background_tracing/tracing_scenario_unittest.cc`,
//! 27 are ported in `tracing_scenario_tests.rs`. Three are not:
//! `TracingScenarioSystemBackendTest` `StartStop`,
//! `SystemConsumerNotAllowedByCallback` and `ScenarioConfigWithoutSystemBackend`.
//! They run a real Perfetto service and producer over sockets. Their helpers,
//! `MockSystemService` in `system_test_utils` (`perfetto::ServiceIPCHost`) and
//! `MockProducer` in `test_utils` (`perfetto::Producer`), are written against
//! the Perfetto SDK, and the SDK's headers are not in the tree
//! (`third_party/perfetto`). The system backend choice is ported, and
//! `FeatureNotEnabled_1` and `FeatureNotEnabled_2` test it.
//!
//! The tests of `configuration.cc` and `chrome_config_mojom_traits.cc` are
//! written by hand from the C++ code, since these files have no unit test file
//! of their own.
//!
//! ## Differences from the C++
//!
//! - `consumer_host`: the Perfetto SDK is not in the tree, so its consumer
//!   endpoint and trace processor are traits. The `TracingServiceState` and
//!   `TrackEventDescriptor` protobufs are not in the tree either. The service
//!   state is the bytes that the endpoint makes, and the tests read back a format
//!   of their own. Packets are framed with Perfetto's preamble, but their
//!   `for_testing` field is not read.
//! - `consumer_host`: the data pipe has no wait for writable space. A write that
//!   does not fit is retried 1 ms later. A `TraceConfig` that does not convert
//!   from mojom, and an empty `UnguessableToken` for `CloneSession`, drop the
//!   call, where the C++ closes the pipe.
//! - `tracing_scenario`: `TracingScenario::create` builds the rules before the
//!   nested scenarios, where the C++ builds the nested scenarios first. Both
//!   return no scenario for an invalid config.
//! - `consumer_host`: the stream writer runs on the queue of the host, not on a
//!   thread-pool sequence, and logs are left out.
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
pub mod consumer_host;
pub mod tracing_scenario;

#[cfg(test)]
mod consumer_host_tests;
#[cfg(test)]
mod tracing_scenario_tests;
