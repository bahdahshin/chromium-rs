// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Names of the trace data sources and the producer name prefix.
//!
//! The C++ names are C strings. Here they are `&str` without the terminating
//! NUL.

/// `kPerfettoProducerNamePrefix`.
pub const PERFETTO_PRODUCER_NAME_PREFIX: &str = "org.chromium-";
/// `kTraceEventDataSourceName`.
pub const TRACE_EVENT_DATA_SOURCE_NAME: &str = "org.chromium.trace_event";
/// `kMemoryInstrumentationDataSourceName`.
pub const MEMORY_INSTRUMENTATION_DATA_SOURCE_NAME: &str = "org.chromium.memory_instrumentation";
/// `kMetaData2SourceName`.
pub const META_DATA2_SOURCE_NAME: &str = "org.chromium.trace_metadata2";
/// `kSystemTraceDataSourceName`.
pub const SYSTEM_TRACE_DATA_SOURCE_NAME: &str = "org.chromium.trace_system";
/// `kArcTraceDataSourceName`.
pub const ARC_TRACE_DATA_SOURCE_NAME: &str = "org.chromium.trace_arc";
/// `kSamplerProfilerSourceName`.
pub const SAMPLER_PROFILER_SOURCE_NAME: &str = "org.chromium.sampler_profiler";
/// `kNativeHeapProfilerSourceName`.
pub const NATIVE_HEAP_PROFILER_SOURCE_NAME: &str = "org.chromium.native_heap_profiler";
/// `kSystemMetricsSourceName`.
pub const SYSTEM_METRICS_SOURCE_NAME: &str = "org.chromium.system_metrics";
/// `kHistogramSampleSourceName`.
pub const HISTOGRAM_SAMPLE_SOURCE_NAME: &str = "org.chromium.histogram_sample";
