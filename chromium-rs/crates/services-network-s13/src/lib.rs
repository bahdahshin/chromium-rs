// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `services/network/public/cpp`,
//! `services/media_session/public/cpp`, `services/shape_detection`,
//! `services/on_device_model/public/cpp`, `services/resource_coordinator/
//! public/cpp/memory_instrumentation` and `services/tracing/public`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `services/network/public/cpp/single_request_url_loader_factory.h` and
//!   `.cc`: [`single_request_url_loader_factory`].
//! - `services/network/public/cpp/wrapper_shared_url_loader_factory.h` and
//!   `.cc`: [`wrapper_shared_url_loader_factory`].
//! - `services/network/public/cpp/weak_wrapper_shared_url_loader_factory.h`
//!   and `.cc`: [`weak_wrapper_shared_url_loader_factory`].
//! - `services/network/public/cpp/synthetic_response_util.h` and `.cc`, with
//!   its unit test: [`synthetic_response_util`].
//! - `services/media_session/public/cpp/util.h` and `.cc`:
//!   [`media_session_util`].
//! - `services/shape_detection/chrome_shape_detection_api.h`:
//!   [`chrome_shape_detection_api`].
//! - `services/shape_detection/shape_detection_library_holder.h` and `.cc`:
//!   [`shape_detection_library_holder`].
//! - `services/on_device_model/public/cpp/model_file_mojom_traits.h` and `.cc`:
//!   [`model_file_mojom_traits`].
//! - `services/on_device_model/public/cpp/text_safety_assets.h` and `.cc`:
//!   [`text_safety_assets`].
//! - `services/resource_coordinator/public/cpp/memory_instrumentation/
//!   memory_instrumentation.h` and `.cc`: [`memory_instrumentation`].
//! - `services/resource_coordinator/public/cpp/memory_instrumentation/
//!   tracing_observer.h` and `.cc`: [`tracing_observer`].
//! - `services/tracing/public/cpp/perfetto/histogram_samples_data_source.h`
//!   and `.cc`: [`histogram_samples_data_source`].
//! - `services/tracing/public/cpp/traced_process_impl.h` and `.cc`:
//!   [`traced_process_impl`].
//! - `services/tracing/public/mojom/console_config_mojom_traits.h` and `.cc`:
//!   [`console_config_mojom_traits`].
//!
//! ## Not ported
//!
//! - Perfetto registration (`DataSource::Register`, `DataSourceProxy::Register`)
//!   is not in the tree. The callers do it with the names of
//!   `services-tracing-s1`.
//! - `base::trace_event::MemoryDumpManager` and the `TraceConfig` class of
//!   base are the trait [`tracing_observer::MemoryDumpBackend`], which the
//!   caller supplies.
//! - The Perfetto trace packets that `histogram_samples_data_source` writes
//!   (track descriptors, interned names, incremental state, the TrackEvent
//!   fields) are not encoded. The trait
//!   [`histogram_samples_data_source::HistogramTraceSink`] receives one sample
//!   at a time. The C++ `ResetIncrementalState` is the sink's job.
//! - `shape_detection_library_holder`: the library is loaded through the trait
//!   [`shape_detection_library_holder::NativeLibraryLoader`], since `dlopen` is
//!   not safe Rust. The C++ `LOG(ERROR)` lines are not written.
//! - `chrome_shape_detection_api.h`: the C struct of function pointers is a
//!   trait, and the out parameters of the C functions are return values.
//! - `synthetic_response_util.cc`: the `SCOPED_CRASH_KEY` and
//!   `DumpWithoutCrashing` calls go through the `dump_without_crashing` callback
//!   of [`synthetic_response_util::SyntheticResponseEnv`].
//! - `memory_instrumentation.h`: the `RemoteTemplate` `mojo::SharedRemote` is a
//!   `mojo::Remote` on the current thread. The C++ `base::ProcessId` is the
//!   mojom `ProcessId`, since base has no process id type here.
//!
//! ## Tests not ported
//!
//! Both `TEST_F`s of `synthetic_response_util_unittest.cc` are ported.
//!
//! The four `TEST_F`s of `histogram_samples_data_source_unittest.cc` are
//! ported with a fake trace sink and a fake `StatisticsRecorder`. They check
//! the same samples, names, name hashes and tracks, but not the SQL queries of
//! `base::test::TestTraceProcessor`: its implementation runs Perfetto's trace
//! processor, which is not in the tree. The track test of the C++ reads the
//! pid and tid of the sample's track; here the sink reports the track of the
//! calling thread through `HistogramTraceSink::current_track`, and the test
//! checks it. The C++ check of the `track_hierarchy_missing_uuid` stat is not
//! ported for that reason.
//!
//! ## Differences from the C++
//!
//! - `ResourceRequest` and `URLRequest`: the mojom `URLLoaderFactory` takes the
//!   mojom `URLRequest`, and the C++ `network::ResourceRequest` is that struct.
//!   The handlers here take the mojom value by reference.
//! - Mojo pipes: a pipe needs a [`chromium_base::task::TaskQueue`], so the
//!   constructors that make a pipe take one. The C++ `mojo::Remote` that is
//!   null is an `Option`.
//! - `single_request_url_loader_factory`: every caller is on the thread of the
//!   handler's queue, since the state is not `Send`. The C++ repost to the
//!   handler sequence never happens.
//! - Global state that the C++ reads (feature flags, histograms, crash dumps,
//!   the global observers of `StatisticsRecorder`) is passed in, or kept per
//!   thread.
//! - Files: a mojom `File` is a handle, and the conversion to a `base::File` is
//!   the trait [`model_file_mojom_traits::FileFromHandle`]. A `base::File` that
//!   `LoadTextSafetyParams` opens is returned as a `BaseFile`, not as a handle.
//! - `chromium_base::metrics::Histograms` stands in for the `UmaHistogram*`
//!   functions and records what the C++ records.

pub mod chrome_shape_detection_api;
pub mod console_config_mojom_traits;
pub mod histogram_samples_data_source;
pub mod media_session_util;
pub mod memory_instrumentation;
pub mod model_file_mojom_traits;
pub mod shape_detection_library_holder;
pub mod single_request_url_loader_factory;
pub mod synthetic_response_util;
pub mod text_safety_assets;
pub mod traced_process_impl;
pub mod tracing_observer;
pub mod weak_wrapper_shared_url_loader_factory;
pub mod wrapper_shared_url_loader_factory;
