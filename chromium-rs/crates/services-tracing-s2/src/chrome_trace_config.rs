// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The boundary to the two things that the tracing config code uses but that
//! are not ported in this crate:
//!
//! - `base::trace_event::TraceConfig` (`base/trace_event/trace_config.cc`). It
//!   is a class of `base/`, and no crate ports it. [`ChromeTraceConfig`] has
//!   exactly the methods that the ported code calls.
//! - perfetto's generated protobuf messages and the snappy library. Their
//!   sources are not in the tree. [`TracingServices`] has exactly the calls
//!   that the ported code makes to them.
//!
//! The ported functions take these as `&dyn` parameters, and all of the logic
//! around the calls is ported.

use std::collections::BTreeSet;

use chromium_base::value::Dict;

use crate::byte_size::ByteSize;
use crate::perfetto_model::{ChromiumHistogramSamplesConfig, TraceConfig, TrackEventConfig};

/// `base::trace_event::TraceRecordMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceRecordMode {
    RecordUntilFull,
    RecordContinuously,
    RecordAsMuchAsPossible,
    EchoToConsole,
}

/// `base::trace_event::MemoryDumpLevelOfDetail`, for the values that the
/// ported code uses. The C++ enum has one more value (`kLight`), which is not
/// used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MemoryDumpLevelOfDetail {
    Background,
    Light,
    Detailed,
}

/// `base::trace_event::MemoryDumpType`, for the values that the ported code
/// uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryDumpType {
    PeriodicInterval,
    ExplicitlyTriggered,
}

/// `TraceConfig::MemoryDumpConfig::Trigger`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryDumpTrigger {
    pub min_time_between_dumps_ms: u32,
    pub level_of_detail: MemoryDumpLevelOfDetail,
    pub trigger_type: MemoryDumpType,
}

/// `TraceConfig::MemoryDumpConfig`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryDumpConfig {
    pub allowed_dump_modes: BTreeSet<MemoryDumpLevelOfDetail>,
    pub triggers: Vec<MemoryDumpTrigger>,
    /// `HeapProfiler::breakdown_threshold_bytes`. Its default is
    /// `kDefaultBreakdownThresholdBytes`, 1024.
    pub heap_profiler_breakdown_threshold_bytes: u32,
}

impl Default for MemoryDumpConfig {
    fn default() -> Self {
        Self {
            allowed_dump_modes: BTreeSet::new(),
            triggers: Vec::new(),
            heap_profiler_breakdown_threshold_bytes: 1024,
        }
    }
}

/// `base::trace_event::MemoryDumpManager::kTraceCategory`, which is
/// `TRACE_DISABLED_BY_DEFAULT("memory-infra")`.
pub const MEMORY_DUMP_TRACE_CATEGORY: &str = "disabled-by-default-memory-infra";

/// The `base::trace_event::TraceConfig` methods that the ported code calls.
///
/// An implementation is a copyable object, so `clone_box` is the C++ copy
/// constructor. Process IDs are `base::ProcessId`, which is a 32-bit integer.
pub trait ChromeTraceConfig {
    /// `TraceConfig(const TraceConfig&)`.
    fn clone_box(&self) -> Box<dyn ChromeTraceConfig>;

    /// `GetTraceRecordMode()`.
    fn trace_record_mode(&self) -> TraceRecordMode;

    /// `GetTraceBufferSizeInBytes()`.
    fn trace_buffer_size_in_bytes(&self) -> ByteSize;

    /// `SetTraceBufferSizeInBytes()`.
    fn set_trace_buffer_size_in_bytes(&mut self, size: ByteSize);

    /// `SetTraceBufferSizeInEvents()`.
    fn set_trace_buffer_size_in_events(&mut self, events: u64);

    /// `IsSystraceEnabled()`.
    fn is_systrace_enabled(&self) -> bool;

    /// `IsEventPackageNameFilterEnabled()`.
    fn is_event_package_name_filter_enabled(&self) -> bool;

    /// `IsCategoryGroupEnabled()`.
    fn is_category_group_enabled(&self, category_group_name: &str) -> bool;

    /// `process_filter_config().included_process_ids()`, in the order that the
    /// implementation returns them.
    fn included_process_ids(&self) -> Vec<i32>;

    /// `SetProcessFilterConfig(ProcessFilterConfig())`: removes all included
    /// process IDs.
    fn clear_process_filter_config(&mut self);

    /// `histogram_names()`, in the order that the implementation returns them.
    fn histogram_names(&self) -> Vec<String>;

    /// `ResetMemoryDumpConfig()`.
    fn reset_memory_dump_config(&mut self, memory_dump_config: &MemoryDumpConfig);

    /// `ToString()`: the config as the JSON string that Chrome passes to
    /// perfetto.
    fn to_config_string(&self) -> String;

    /// `ToPerfettoTrackEventConfigRaw(privacy_filtering_enabled)`: the
    /// serialized `TrackEventConfig`.
    fn to_perfetto_track_event_config_raw(&self, privacy_filtering_enabled: bool) -> Vec<u8>;
}

/// The constructors of `base::trace_event::TraceConfig` and the perfetto
/// protobuf operations that the ported code calls.
///
/// Parse functions return `None` where the C++ returns `false` or an empty
/// `std::optional`. A message that fails to parse may leave the C++ object
/// partly filled; the port has no such partial result (see the crate
/// documentation).
pub trait TracingServices {
    /// `TraceConfig(category_filter_string, trace_options_string)`.
    fn new_trace_config(&self, categories: &str, trace_options: &str)
        -> Box<dyn ChromeTraceConfig>;

    /// `TraceConfig(const DictValue&)`.
    fn new_trace_config_from_dict(&self, dict: &Dict) -> Box<dyn ChromeTraceConfig>;

    /// `TraceConfig()`: the default config.
    fn new_default_trace_config(&self) -> Box<dyn ChromeTraceConfig>;

    /// `TrackEventConfig::SerializeAsString()`.
    fn serialize_track_event_config(&self, config: &TrackEventConfig) -> Vec<u8>;

    /// `TrackEventConfig::ParseFromString()`.
    fn parse_track_event_config(&self, bytes: &[u8]) -> Option<TrackEventConfig>;

    /// `ChromiumHistogramSamplesConfig::SerializeAsString()`.
    fn serialize_histogram_samples_config(
        &self,
        config: &ChromiumHistogramSamplesConfig,
    ) -> Vec<u8>;

    /// `ChromiumHistogramSamplesConfig::ParseFromString()`.
    fn parse_histogram_samples_config(
        &self,
        bytes: &[u8],
    ) -> Option<ChromiumHistogramSamplesConfig>;

    /// `perfetto::TraceConfig::ParseFromArray()`.
    fn parse_trace_config(&self, bytes: &[u8]) -> Option<TraceConfig>;

    /// `snappy::Uncompress()`: `None` if the input is not compressed data.
    fn snappy_uncompress(&self, compressed: &[u8]) -> Option<Vec<u8>>;

    /// `base::shared_memory::ReadOnlySharedMemoryRegionFrom(handle)`, mapped.
    /// `None` if the handle does not name a valid region.
    fn read_trace_config_handle(&self, handle: &str) -> Option<Vec<u8>>;
}
