// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stand-ins for the classes of perfetto's protobuf messages that the ported
//! code sets.
//!
//! The perfetto protobuf headers (`third_party/perfetto/protos/...gen.h`) are
//! generated at build time, and the perfetto sources are not in the source
//! tree, so the field numbers and the wire format cannot be checked here. These
//! structs hold only the members that the ported code sets. A field that the
//! C++ can test with `has_*()` is an `Option`, so the same check is possible.
//! The serialized forms (`*_raw` fields, and the messages behind them) are
//! produced and read by the caller through
//! [`crate::chrome_trace_config::TracingServices`].

/// `perfetto::TraceConfig::BufferConfig::FillPolicy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FillPolicy {
    #[default]
    Unspecified,
    Discard,
    RingBuffer,
}

/// `perfetto::TraceConfig::BufferConfig`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BufferConfig {
    pub size_kb: Option<u32>,
    pub fill_policy: Option<FillPolicy>,
}

/// `perfetto::protos::gen::BuiltinClock`. The enum is generated from perfetto's
/// `builtin_clock.proto`, which is not in the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltinClock(pub i32);

/// `base::tracing::kTraceClockId` on Linux: `BUILTIN_CLOCK_MONOTONIC`. The
/// value is perfetto's, from `builtin_clock.proto`, which is not in the tree,
/// so it is not compared with the C++ enum.
pub const TRACE_CLOCK_ID: BuiltinClock = BuiltinClock(3);

/// `perfetto::TraceConfig::BuiltinDataSource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BuiltinDataSource {
    pub primary_trace_clock: Option<BuiltinClock>,
    pub disable_trace_config: bool,
    pub disable_system_info: bool,
    pub disable_service_events: bool,
}

/// `perfetto::TraceConfig::IncrementalStateConfig`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IncrementalStateConfig {
    pub clear_period_ms: Option<u32>,
}

/// `perfetto::ChromeConfig`: the settings that Chrome reads from its data
/// source configs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChromeConfig {
    pub trace_config: Option<String>,
    pub privacy_filtering_enabled: Option<bool>,
    pub convert_to_legacy_json: Option<bool>,
    pub event_package_name_filter_enabled: Option<bool>,
    pub json_agent_label_filter: Option<String>,
}

/// `perfetto::protos::gen::TrackEventConfig`, for the fields that the ported
/// code reads or sets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrackEventConfig {
    pub enabled_categories: Vec<String>,
    pub disabled_categories: Vec<String>,
    pub enable_thread_time_sampling: Option<bool>,
    pub timestamp_unit_multiplier: Option<u64>,
    pub filter_dynamic_event_names: Option<bool>,
    pub filter_debug_annotations: Option<bool>,
}

/// `perfetto::protos::gen::ChromiumHistogramSamplesConfig::HistogramSample`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistogramSample {
    pub histogram_name: String,
    /// Samples below this value are left out.
    pub min_value: Option<u64>,
    /// Samples above this value are left out.
    pub max_value: Option<u64>,
}

/// `perfetto::protos::gen::ChromiumHistogramSamplesConfig`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChromiumHistogramSamplesConfig {
    pub filter_histogram_names: bool,
    pub histograms: Vec<HistogramSample>,
}

/// `perfetto::DataSourceConfig`, for the fields that the ported code sets.
/// The `*_raw` fields hold serialized messages; an empty vector is the
/// protobuf default, which `has_*` and `empty()` treat as unset.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DataSourceConfig {
    pub name: String,
    pub target_buffer: Option<u32>,
    pub chrome_config: Option<ChromeConfig>,
    pub track_event_config_raw: Vec<u8>,
    pub chromium_histogram_samples_raw: Vec<u8>,
}

/// `perfetto::TraceConfig::DataSource`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DataSource {
    pub config: DataSourceConfig,
    pub producer_name_filter: Vec<String>,
}

/// `perfetto::TraceConfig`, for the fields that the ported code sets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TraceConfig {
    pub buffers: Vec<BufferConfig>,
    pub builtin_data_sources: BuiltinDataSource,
    pub incremental_state_config: Option<IncrementalStateConfig>,
    pub data_sources: Vec<DataSource>,
    pub duration_ms: Option<u32>,
}
