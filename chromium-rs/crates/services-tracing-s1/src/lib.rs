// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of Chromium's tracing service for perfetto.
//!
//! ## C++ files covered
//! - `services/tracing/perfetto/privacy_filtered_fields-inl.h`
//! - `services/tracing/perfetto/privacy_filtering_check.h`, `.cc`
//! - `services/tracing/public/cpp/perfetto/macros.h`
//! - `services/tracing/public/cpp/perfetto/perfetto_data_source_names.h`
//! - `services/tracing/public/cpp/perfetto/interning_index.h`
//! - `services/tracing/public/cpp/perfetto/trace_string_lookup.h`, `.cc`
//! - `services/tracing/public/cpp/perfetto/custom_event_recorder.h`, `.cc`
//! - `services/tracing/public/cpp/perfetto/flow_event_utils.h`, `.cc`
//! - `services/tracing/public/cpp/perfetto/perfetto_file_util.h`, `.cc`
//! - `services/tracing/public/cpp/perfetto/shared_memory.h`, `.cc`
//! - `services/tracing/public/cpp/background_tracing/background_tracing_agent_impl.h`, `.cc`
//! - `services/tracing/public/cpp/background_tracing/background_tracing_agent_provider_impl.h`, `.cc`
//! - `services/tracing/public/cpp/background_tracing/tracing_agent_observer_manager.h`, `.cc`
//!
//! Each C++ file has a module with the same name, in the modules
//! [`privacy_filtered_fields`], [`privacy_filtering_check`], [`interning_index`],
//! [`trace_string_lookup`], [`custom_event_recorder`], [`flow_event_utils`],
//! [`perfetto_file_util`], [`shared_memory`], [`background_tracing_agent_impl`],
//! [`background_tracing_agent_provider_impl`] and
//! [`tracing_agent_observer_manager`]. The header `macros.h` has no code, and
//! `perfetto_data_source_names.h` has only the names of the data sources.
//!
//! ## Not ported
//! - Perfetto itself: its protocol buffers, `ProtoDecoder`, `TrackEvent`,
//!   `SharedMemory` and `ScopedFile` are not ported. The logic around them is
//!   ported, and the calls into them are traits that the caller supplies.
//! - Trace events (`TRACE_EVENT_INSTANT`, typed macros, `NamedTrack`, and the
//!   `ChromeHistogramSample` and `ActiveProcesses` events written to the trace).
//!   Tracing is left out, so the events are not written.
//! - The Windows and Android branches: the `HANDLE` conversions in
//!   `perfetto_file_util`, and the application state in `custom_event_recorder`.
//!
//! ## Tests not ported
//! None. All the unit tests of the slice are ported:
//! `privacy_filtering_check_unittest.cc` (9 tests),
//! `background_tracing_agent_impl_unittest.cc` (6 tests, with the mojo calls run
//! on [`chromium_base::task::TaskQueue`] and the histograms replaced by a fake
//! observer), and `perfetto_file_util_unittest.cc` (4 tests).
//!
//! ## Differences from the C++
//! - The privacy filter reads the protobuf wire format itself. The field numbers
//!   of `TracePacket`, `TrackEvent`, `TrackDescriptor` and `ChromeHistogramSample`
//!   that the filter uses are the numbers of the allow list in
//!   `privacy_filtered_fields-inl.h`. The `InternedData` field numbers for event
//!   categories, event names and source locations are also from that list. The
//!   number of `log_message_body` (20) is from perfetto's `interned_data.proto`.
//! - A top-level field of a trace that is not the packet field is a C++ `CHECK`
//!   that stops the process. Here it is an error, and `remove_blocked_fields`
//!   clears the buffer.
//! - Histogram observers run synchronously on the thread that records the
//!   sample, and the background tracing agent sends its calls on the same queue.
//! - `base::File` is a `std::fs::File` (`None` when not valid), and perfetto's
//!   `ScopedFile` is an `OwnedFd`. The `HANDLE` conversions are not ported.
//! - The singletons (`CustomEventRecorder::GetInstance`, the observer manager,
//!   and the session observers) are per thread. The C++ ones are per process.
//! - The Android branch of `EmitRecurringUpdates` is not written. The message of
//!   `LogDisallowedField` is built, but not logged. `DCHECK` is a `debug_assert!`.
//! - The `histogram_last_changed_` member of the C++ agent is never read or set
//!   in the C++ code, so it is not kept.

pub mod background_tracing_agent_impl;
pub mod background_tracing_agent_provider_impl;
pub mod custom_event_recorder;
pub mod flow_event_utils;
pub mod interning_index;
pub mod perfetto_data_source_names;
pub mod perfetto_file_util;
pub mod privacy_filtered_fields;
pub mod privacy_filtering_check;
pub mod shared_memory;
pub mod trace_string_lookup;
pub mod tracing_agent_observer_manager;
