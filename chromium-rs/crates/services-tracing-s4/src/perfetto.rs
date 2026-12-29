// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stand-ins for the Perfetto classes that the mojom traits convert.
//!
//! Perfetto is a third-party library, so its config classes are not ported.
//! These plain structs hold the members that the traits read and write. Only
//! the members that the traits use are here.
//!
//! Perfetto keeps a "has field" bit for each optional field, and it compares
//! configs by their serialized form. The C++ traits set an empty raw field only
//! when it is not empty, so an unset field and an empty one read the same. These
//! structs keep no such bit: an empty `String` or `Vec` means unset.

/// `perfetto::ChromeConfig`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChromeConfig {
    pub trace_config: String,
    pub privacy_filtering_enabled: bool,
    pub convert_to_legacy_json: bool,
    pub event_package_name_filter_enabled: bool,
}

/// `perfetto::protos::gen`: the generated protobuf classes that are used here.
pub mod gen {
    /// `perfetto::protos::gen::ConsoleConfig`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ConsoleConfig {
        pub output: Output,
        pub enable_colors: bool,
    }

    /// `perfetto::protos::gen::ConsoleConfig::Output`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Output {
        #[default]
        OutputUnspecified,
        OutputStdout,
        OutputStderr,
    }

    /// `perfetto::protos::gen::InterceptorConfig`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct InterceptorConfig {
        pub name: String,
        pub console_config: Option<ConsoleConfig>,
    }
}

/// `perfetto::DataSourceConfig`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DataSourceConfig {
    pub name: String,
    pub target_buffer: u32,
    pub trace_duration_ms: u32,
    pub tracing_session_id: u64,
    pub chrome_config: ChromeConfig,
    pub interceptor_config: Option<gen::InterceptorConfig>,
    pub legacy_config: String,
    pub track_event_config_raw: Vec<u8>,
    pub etw_config_raw: Vec<u8>,
    pub chromium_system_metrics_raw: Vec<u8>,
    pub chromium_histogram_samples_raw: Vec<u8>,
    pub chromium_sampling_heap_profiler_raw: Vec<u8>,
    pub chromium_stack_sampling_profiler_raw: Vec<u8>,
}

/// `perfetto::DataSourceDescriptor`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DataSourceDescriptor {
    pub name: String,
    pub id: u64,
    pub will_notify_on_start: bool,
    pub will_notify_on_stop: bool,
    pub handles_incremental_state_clear: bool,
    pub track_event_descriptor_raw: Vec<u8>,
}

/// `perfetto::TraceConfig`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TraceConfig {
    pub data_sources: Vec<trace_config::DataSource>,
    pub builtin_data_sources: trace_config::BuiltinDataSource,
    pub buffers: Vec<trace_config::BufferConfig>,
    pub incremental_state_config: trace_config::IncrementalStateConfig,
    pub duration_ms: u32,
    pub flush_period_ms: u32,
    pub flush_timeout_ms: u32,
    pub write_into_file: bool,
    /// `trace_uuid_msb` and `trace_uuid_lsb`, each set or not. A `None` for
    /// either one is the "has" bit that is off.
    pub trace_uuid_msb: Option<u64>,
    pub trace_uuid_lsb: Option<u64>,
    pub unique_session_name: Option<String>,
}

/// The nested messages of `perfetto::TraceConfig`.
pub mod trace_config {
    use super::DataSourceConfig;

    /// `perfetto::TraceConfig::BufferConfig`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct BufferConfig {
        pub size_kb: u32,
        pub fill_policy: FillPolicy,
    }

    /// `perfetto::TraceConfig::BufferConfig::FillPolicy`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum FillPolicy {
        #[default]
        Unspecified,
        RingBuffer,
        Discard,
    }

    /// `perfetto::TraceConfig::DataSource`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct DataSource {
        pub config: DataSourceConfig,
        pub producer_name_filter: Vec<String>,
    }

    /// `perfetto::TraceConfig::BuiltinDataSource`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct BuiltinDataSource {
        pub disable_clock_snapshotting: bool,
        pub disable_trace_config: bool,
        pub disable_system_info: bool,
        pub disable_service_events: bool,
        /// `primary_trace_clock()`, a `BuiltinClock` value.
        pub primary_trace_clock: i32,
    }

    /// `perfetto::TraceConfig::IncrementalStateConfig`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct IncrementalStateConfig {
        pub clear_period_ms: u32,
    }
}
