// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files of Chromium's `services/network/public/cpp`, `services/viz/privileged/cpp`,
//! `services/shape_detection`, `services/audio/public/cpp` and
//! `services/resource_coordinator/public/cpp/memory_instrumentation`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `services/network/public/cpp/isolation_info_mojom_traits.{h,cc}`:
//!   [`isolation_info_mojom_traits`]
//! - `services/network/public/cpp/network_anonymization_key_mojom_traits.{h,cc}`:
//!   [`network_anonymization_key_mojom_traits`]
//! - `services/network/public/cpp/network_isolation_key_mojom_traits.{h,cc}`:
//!   [`network_isolation_key_mojom_traits`]
//! - `services/network/public/cpp/network_param_mojom_traits.{h,cc}`:
//!   [`network_param_mojom_traits`]
//! - `services/network/public/cpp/network_quality_tracker.{h,cc}`:
//!   [`network_quality_tracker`]
//! - `services/network/public/cpp/originating_process_id_mojom_traits.{h,cc}`:
//!   [`originating_process_id_mojom_traits`]
//! - `services/network/public/cpp/web_transport_keying_material_params_mojom_traits.{h,cc}`:
//!   [`web_transport_keying_material_params_mojom_traits`]
//! - `services/viz/privileged/cpp/context_lost_reason_mojom_traits.h`:
//!   [`context_lost_reason_mojom_traits`]
//! - `services/shape_detection/face_detection_provider_impl.{h,cc}`:
//!   [`face_detection_provider_impl`]
//! - `services/audio/public/cpp/audio_device_description_mojom_traits.{h,cc}`:
//!   [`audio_device_description_mojom_traits`]
//! - `services/audio/public/cpp/audio_system_to_service_adapter.{h,cc}`:
//!   [`audio_system_to_service_adapter`]
//! - `services/resource_coordinator/public/cpp/memory_instrumentation/tracing_observer_proto.{h,cc}`:
//!   [`tracing_observer_proto`]
//!
//! The `wire_origin` module holds helpers that the mojom traits need for
//! origins and schemeful sites. It has no C++ file of its own.
//!
//! The `audio_parameters_mojom_traits` module ports
//! `media/mojo/mojom/audio_parameters_mojom_traits.{h,cc}` and the
//! `ChannelLayoutConfig` union of `media/mojo/mojom/channel_layout_mojom_traits.{h,cc}`.
//! No crate of the tree ported them, and the audio adapter needs them. The C++
//! unit test of the first file is ported in `audio_parameters_mojom_traits_tests`.
//!
//! ## Not ported
//!
//! - The tracing calls of `audio_system_to_service_adapter.cc`: the
//!   `TRACE_EVENT` macros and the Perfetto tracks, and the helpers that only
//!   build their arguments. Tracing is not ported in this crate. The callbacks
//!   that these helpers wrap are passed on as they are.
//! - `audio::SystemInfo` (`services/audio/system_info.cc`) is not in any slice.
//!   The adapter is written against the mojom interface only.
//! - The per-process allocator dumps are written by
//!   `base::trace_event::ProcessMemoryDump::SerializeAllocatorDumpsInto`, which is
//!   in `base/trace_event/process_memory_dump.cc`, in no slice. The port takes it
//!   as the trait [`tracing_observer_proto::SerializeAllocatorDumps`].
//! - The Perfetto protobuf types are not in any crate. `tracing_observer_proto`
//!   writes the plain structs that it mirrors, see its module documentation.
//!
//! ## Tests not ported
//!
//! - `services/audio/public/cpp/audio_system_to_service_adapter_unittest.cc`:
//!   the `SystemInfoVoiceIsolationTest` tests. They are compiled only with
//!   `BUILDFLAG(CHROME_WIDE_ECHO_CANCELLATION)`, which `media-base-s2` sets to
//!   false. They test `audio::SystemInfo` (`services/audio/system_info.cc`,
//!   in no slice), not the adapter. The other 12 TEST_F and the 16 typed tests
//!   of the `AudioSystemTestTemplate` instance (`media/audio/audio_system_test_util.h`)
//!   are ported in `audio_system_to_service_adapter_tests`, with a fake
//!   `SystemInfo` that gives the values of the mock manager, changed as the
//!   C++ tests change them.
//! - `services/resource_coordinator/public/cpp/memory_instrumentation/tracing_observer_proto_unittest.cc`:
//!   `TracingObserverProtoTest.AddChromeDumpToTraceIfEnabled` and
//!   `TracingObserverProtoTest.AsProtoInto`. Both check the allocator dumps,
//!   edges and entries that the base serializer writes (see above). A fake
//!   serializer would only check itself. The other three TEST_F are ported in
//!   `tracing_observer_proto_tests`. `AddChromeDumpToTraceIfEnabled_When_TraceLog_Disabled`
//!   is `DISABLED_` on Linux in the C++, and it is ported too, since it checks
//!   only return values.
//!
//! The other C++ unit tests of the covered files are ported in the modules
//! themselves (for example `network_quality_tracker_tests`, which holds the
//! tests of `network_quality_tracker_unittest.cc`).
//!
//! ## Differences from the C++
//!
//! - Mojo traits are plain functions. `to_mojom` returns `Option` where the
//!   C++ `Read` could fail, and `from_mojom` returns `None` where it would
//!   return false. The C++ DataView reads are replaced by reads of the wire
//!   structs in `chromium_mojom`.
//! - The C++ serialization tests (`mojo::test::SerializeAndDeserialize`) are
//!   ported as round trips through the wire structs. There is no byte encoding.
//! - `network_quality_tracker` takes a narrow trait,
//!   `NetworkServiceQualityEstimators`, for the one NetworkService call it makes,
//!   instead of the whole NetworkService interface. Its tests use a fake
//!   network quality estimator manager. The C++ test NetworkService is not used.
//! - `NetworkQualityTracker::report_rtts_and_throughput_for_testing` passes the
//!   HTTP RTT as the transport RTT, as the C++ does.
//! - `FaceDetectionProviderImpl::create` returns the receiver that owns the
//!   provider, where the C++ `MakeSelfOwnedReceiver` keeps it alive itself.
//!   The provider refuses every detector request by dropping it, as in C++.
//! - Crash keys are set through `services_network_s2::crash_keys`, with the
//!   same key names as the C++.
//! - Pipes and callbacks run on one thread (`TaskQueue`). Mojo calls are
//!   delivered asynchronously, as in C++.
//! - `AudioSystemToServiceAdapter` takes the `TaskQueue` that its pipes run on,
//!   and the localized device names, which the C++ gets from the built in strings.
//!   Its idle disconnect is a delayed task of the queue, not a mojo option.
//! - `TracingObserverProto` keeps its singleton per thread, and its packets are
//!   plain structs instead of Perfetto protobuf messages.
//! - No `unsafe` code is used, and the crate has no logging.

pub mod audio_device_description_mojom_traits;
pub mod audio_parameters_mojom_traits;
#[cfg(test)]
mod audio_parameters_mojom_traits_tests;
pub mod audio_system_to_service_adapter;
#[cfg(test)]
mod audio_system_to_service_adapter_tests;
pub mod context_lost_reason_mojom_traits;
pub mod face_detection_provider_impl;
pub mod isolation_info_mojom_traits;
pub mod network_anonymization_key_mojom_traits;
pub mod network_isolation_key_mojom_traits;
pub mod network_param_mojom_traits;
pub mod network_quality_tracker;
pub mod tracing_observer_proto;
#[cfg(test)]
mod tracing_observer_proto_tests;

#[cfg(test)]
mod network_quality_tracker_tests;
pub mod originating_process_id_mojom_traits;
pub mod web_transport_keying_material_params_mojom_traits;
pub mod wire_origin;
