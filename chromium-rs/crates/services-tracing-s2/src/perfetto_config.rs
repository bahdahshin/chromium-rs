// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `services/tracing/public/cpp/perfetto/perfetto_config.cc`.
//!
//! The C++ class `base::trace_event::TraceConfig` and perfetto's protobuf
//! messages are reached through [`crate::chrome_trace_config`]: the caller
//! supplies a [`ChromeTraceConfig`] and a [`TracingServices`]. The logic around
//! those calls is ported here in full.

use services_tracing_s1::perfetto_data_source_names::{
    ARC_TRACE_DATA_SOURCE_NAME, HISTOGRAM_SAMPLE_SOURCE_NAME,
    MEMORY_INSTRUMENTATION_DATA_SOURCE_NAME, META_DATA2_SOURCE_NAME, PERFETTO_PRODUCER_NAME_PREFIX,
    SAMPLER_PROFILER_SOURCE_NAME, SYSTEM_METRICS_SOURCE_NAME, SYSTEM_TRACE_DATA_SOURCE_NAME,
    TRACE_EVENT_DATA_SOURCE_NAME,
};

use crate::byte_size::ByteSize;
use crate::chrome_trace_config::{
    ChromeTraceConfig, TraceRecordMode, TracingServices, MEMORY_DUMP_TRACE_CATEGORY,
};
use crate::perfetto_model::{
    BufferConfig, BuiltinDataSource, ChromeConfig, ChromiumHistogramSamplesConfig, DataSource,
    DataSourceConfig, FillPolicy, HistogramSample, IncrementalStateConfig, TraceConfig,
    TrackEventConfig, TRACE_CLOCK_ID,
};
use crate::trace_startup_config;

/// `kMetadataBufferSize`: `base::KiB(256)`.
pub const METADATA_BUFFER_SIZE: ByteSize = ByteSize::kib(256);

/// `kDefaultIncrementalStateClearPeriodMs`: clear the incremental state every
/// 0.5 seconds, so that at most the first 0.5 seconds of a trace are lost when
/// the central buffer wraps.
pub const DEFAULT_INCREMENTAL_STATE_CLEAR_PERIOD_MS: u32 = 500;

/// `IS_CHROMEOS` of the build. This port is for the Linux build of Chromium,
/// where it is false. The ChromeOS branches are kept, so that they can be
/// enabled, but they are not compiled in.
const IS_CHROMEOS: bool = false;

/// `IS_CHROMEOS || IS_CASTOS`. See [`IS_CHROMEOS`].
const IS_CHROMEOS_OR_CASTOS: bool = false;

/// The ChromeOS build flags that `AddDataSourceConfigs` tests with `#if`:
/// `IS_CHROMEOS || IS_CASTOS` and `IS_CHROMEOS`. They are values here, so that
/// the ChromeOS branches can be run with [`add_data_source_configs_for_os`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChromeOsBuild {
    /// `IS_CHROMEOS || IS_CASTOS`: the system trace data source.
    pub chromeos_or_castos: bool,
    /// `IS_CHROMEOS`: the ARC trace data source.
    pub chromeos: bool,
}

impl ChromeOsBuild {
    /// The values of the Linux build, which this port is for.
    pub const LINUX: Self = Self {
        chromeos_or_castos: IS_CHROMEOS_OR_CASTOS,
        chromeos: IS_CHROMEOS,
    };
}

/// The arguments of `AddDataSourceConfig()` and of the functions that call it,
/// which the C++ passes one by one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChromeDataSourceOptions {
    pub privacy_filtering_enabled: bool,
    pub convert_to_legacy_json: bool,
    pub json_agent_label_filter: String,
    pub enable_package_name_filter: bool,
}

/// The C++ `GetDefaultTraceBufferSize()`, with the value of
/// `default_trace_buffer_size_limit_in_kb` passed in (see
/// [`default_trace_buffer_size_from_limit`]).
///
/// # Panics
///
/// Panics if the trace startup config is not initialized, as the C++
/// `TraceStartupConfig::GetInstance()` CHECKs.
pub fn get_default_trace_buffer_size() -> ByteSize {
    let instance = trace_startup_config::get_instance();
    default_trace_buffer_size_from_limit(instance.get_default_trace_buffer_size_limit_in_kb())
}

/// The body of `GetDefaultTraceBufferSize()` for a given
/// `--default-trace-buffer-size-limit-in-kb` value. An empty value, or one that
/// `base::StringToSizeT` rejects, gives the 200 MiB default.
///
/// # Panics
///
/// Panics if the value in kilobytes does not fit in a `ByteSize`, as the
/// C++ `base::KiB()` CHECKs.
pub fn default_trace_buffer_size_from_limit(limit_in_kb: &str) -> ByteSize {
    let switch_kilobytes = if limit_in_kb.is_empty() {
        None
    } else {
        chromium_base::strings::string_to_int::<u64>(limit_in_kb)
    };
    match switch_kilobytes {
        Some(kilobytes) => ByteSize::kib(kilobytes),
        // The C++ plans to reduce this default once benchmarks set what they
        // require, and to reduce the overhead of begin/end pairs further.
        None => ByteSize::mib(200),
    }
}

/// The `buffer_config->set_size_kb(size.InKiB())` of the C++. The C++ narrows
/// the 64-bit value to the 32-bit protobuf field, and so does this.
pub(crate) fn size_kb(size: ByteSize) -> u32 {
    size.in_kib() as u32
}

/// Makes a data source the way `AddDataSourceConfig()` fills it in.
fn new_data_source(
    name: &str,
    chrome_config_string: &str,
    options: &ChromeDataSourceOptions,
) -> DataSource {
    let mut data_source = DataSource::default();
    let source_config = &mut data_source.config;
    source_config.name = name.to_owned();
    source_config.target_buffer = Some(0);

    let chrome_config: &mut ChromeConfig = source_config.chrome_config.get_or_insert_default();
    if !chrome_config_string.is_empty() {
        chrome_config.trace_config = Some(chrome_config_string.to_owned());
    }
    chrome_config.privacy_filtering_enabled = Some(options.privacy_filtering_enabled);
    chrome_config.convert_to_legacy_json = Some(options.convert_to_legacy_json);
    chrome_config.event_package_name_filter_enabled = Some(options.enable_package_name_filter);
    if !options.json_agent_label_filter.is_empty() {
        chrome_config.json_agent_label_filter = Some(options.json_agent_label_filter.clone());
    }
    data_source
}

/// `AddDataSourceConfig()`. Appends a data source to `perfetto_config` and
/// returns its index, where the C++ returns a pointer to it.
pub fn add_data_source_config(
    perfetto_config: &mut TraceConfig,
    name: &str,
    chrome_config_string: &str,
    options: &ChromeDataSourceOptions,
) -> usize {
    perfetto_config
        .data_sources
        .push(new_data_source(name, chrome_config_string, options));
    perfetto_config.data_sources.len() - 1
}

/// `AddDataSourceConfigs()` of the Linux build. See
/// [`add_data_source_configs_for_os`].
pub fn add_data_source_configs(
    perfetto_config: &mut TraceConfig,
    included_process_ids: &[i32],
    stripped_config: &dyn ChromeTraceConfig,
    systrace_enabled: bool,
    options: &ChromeDataSourceOptions,
    services: &dyn TracingServices,
) {
    add_data_source_configs_for_os(
        perfetto_config,
        included_process_ids,
        stripped_config,
        systrace_enabled,
        options,
        services,
        ChromeOsBuild::LINUX,
    );
}

/// `AddDataSourceConfigs()`, with the ChromeOS build flags as a parameter.
/// `included_process_ids` is the process filter of the original config, and
/// `stripped_config` is the config without it and without the buffer size, as
/// the C++ builds them.
pub fn add_data_source_configs_for_os(
    perfetto_config: &mut TraceConfig,
    included_process_ids: &[i32],
    stripped_config: &dyn ChromeTraceConfig,
    systrace_enabled: bool,
    options: &ChromeDataSourceOptions,
    services: &dyn TracingServices,
    os: ChromeOsBuild,
) {
    let chrome_config_string = stripped_config.to_config_string();

    if stripped_config.is_category_group_enabled(MEMORY_DUMP_TRACE_CATEGORY) {
        add_data_source_config(
            perfetto_config,
            MEMORY_INSTRUMENTATION_DATA_SOURCE_NAME,
            &chrome_config_string,
            options,
        );
    }

    let mut trace_event_data_source = new_data_source(TRACE_EVENT_DATA_SOURCE_NAME, "", options);
    let trace_event_source_config = &mut trace_event_data_source.config;
    trace_event_source_config.name = "track_event".to_owned();
    trace_event_source_config.track_event_config_raw =
        stripped_config.to_perfetto_track_event_config_raw(options.privacy_filtering_enabled);
    for enabled_pid in included_process_ids {
        // The C++ converts the process ID to uint32_t.
        trace_event_data_source.producer_name_filter.push(format!(
            "{PERFETTO_PRODUCER_NAME_PREFIX}{}",
            *enabled_pid as u32
        ));
    }
    perfetto_config.data_sources.push(trace_event_data_source);

    // Capture system trace events if supported and enabled. The data sources
    // only emit events if system tracing is enabled in the config.
    if !options.privacy_filtering_enabled && systrace_enabled {
        if os.chromeos_or_castos {
            add_data_source_config(
                perfetto_config,
                SYSTEM_TRACE_DATA_SOURCE_NAME,
                &chrome_config_string,
                options,
            );
        }
        if os.chromeos {
            add_data_source_config(
                perfetto_config,
                ARC_TRACE_DATA_SOURCE_NAME,
                &chrome_config_string,
                options,
            );
        }
    }

    // Also capture global metadata.
    let mut metadata_data_source = new_data_source(META_DATA2_SOURCE_NAME, "", options);
    metadata_data_source.config.target_buffer = Some(1);
    perfetto_config.data_sources.push(metadata_data_source);

    if stripped_config.is_category_group_enabled(&disabled_by_default("histogram_samples")) {
        let mut histogram_config = ChromiumHistogramSamplesConfig {
            filter_histogram_names: options.privacy_filtering_enabled,
            histograms: Vec::new(),
        };
        for histogram_name in stripped_config.histogram_names() {
            histogram_config.histograms.push(HistogramSample {
                histogram_name,
                ..HistogramSample::default()
            });
        }
        let mut data_source = new_data_source(HISTOGRAM_SAMPLE_SOURCE_NAME, "", options);
        data_source.config.chromium_histogram_samples_raw =
            services.serialize_histogram_samples_config(&histogram_config);
        perfetto_config.data_sources.push(data_source);
    }

    if stripped_config.is_category_group_enabled(&disabled_by_default("cpu_profiler")) {
        add_data_source_config(perfetto_config, SAMPLER_PROFILER_SOURCE_NAME, "", options);
    }

    if stripped_config.is_category_group_enabled(&disabled_by_default("system_metrics")) {
        add_data_source_config(perfetto_config, SYSTEM_METRICS_SOURCE_NAME, "", options);
    }
}

/// `TRACE_DISABLED_BY_DEFAULT(name)`.
fn disabled_by_default(name: &str) -> String {
    format!("disabled-by-default-{name}")
}

/// `AdaptBuiltinDataSourcesConfig()`.
pub fn adapt_builtin_data_sources_config(
    config: &mut BuiltinDataSource,
    privacy_filtering_enabled: bool,
) {
    // Sets the primary trace clock only if the config does not set it. Chrome
    // uses CLOCK_MONOTONIC as its trace clock on Posix, so that the trace
    // processor does not convert the event timestamps into CLOCK_BOOTTIME
    // during import (crbug.com/1060400).
    if config.primary_trace_clock.is_none() {
        config.primary_trace_clock = Some(TRACE_CLOCK_ID);
    }

    // Chrome emits system and trace config metadata itself.
    config.disable_trace_config = privacy_filtering_enabled;
    config.disable_system_info = privacy_filtering_enabled;
    config.disable_service_events = privacy_filtering_enabled;
}

/// `AdaptTrackEventConfig()`.
pub fn adapt_track_event_config(config: &mut TrackEventConfig, privacy_filtering_enabled: bool) {
    if config.enable_thread_time_sampling.is_none() {
        config.enable_thread_time_sampling = Some(true);
    }
    if config.timestamp_unit_multiplier.is_none() {
        config.timestamp_unit_multiplier = Some(1000);
    }
    if privacy_filtering_enabled {
        config.filter_dynamic_event_names = Some(true);
        config.filter_debug_annotations = Some(true);
    }
}

/// `AdaptDataSourceConfig()`.
///
/// The C++ ignores a failed parse of the track event config and keeps going
/// with what the parser left in the message. Here a failed parse gives an empty
/// message (see [`TracingServices::parse_track_event_config`]).
pub fn adapt_data_source_config(
    config: &mut DataSourceConfig,
    privacy_filtering_enabled: bool,
    enable_package_name_filter: bool,
    enable_system_backend: bool,
    services: &dyn TracingServices,
) {
    if config.target_buffer.is_none() {
        config.target_buffer = Some(0);
    }

    // Adapt the data source config if the scenario uses the default custom
    // backend, or if it uses the system backend and the data source is a Chrome
    // one. Other data sources are ignored.
    if !enable_system_backend
        || config.name == "track_event"
        || config.name.starts_with("org.chromium.")
    {
        let chrome_config = config.chrome_config.get_or_insert_default();
        chrome_config.privacy_filtering_enabled = Some(privacy_filtering_enabled);
        // There is no use for legacy JSON here, since this adapts the
        // background tracing configs.
        chrome_config.convert_to_legacy_json = Some(false);
        chrome_config.event_package_name_filter_enabled = Some(enable_package_name_filter);
    }

    if config.name == HISTOGRAM_SAMPLE_SOURCE_NAME {
        let mut histogram_config = ChromiumHistogramSamplesConfig::default();
        if !config.chromium_histogram_samples_raw.is_empty() {
            match services.parse_histogram_samples_config(&config.chromium_histogram_samples_raw) {
                Some(parsed) => histogram_config = parsed,
                // DLOG(ERROR) "Failed to parse chromium_histogram_samples".
                None => return,
            }
        }
        histogram_config.filter_histogram_names = privacy_filtering_enabled;
        config.chromium_histogram_samples_raw =
            services.serialize_histogram_samples_config(&histogram_config);
    }

    if !config.track_event_config_raw.is_empty() {
        config.name = "track_event".to_owned();
        let mut track_event_config = services
            .parse_track_event_config(&config.track_event_config_raw)
            .unwrap_or_default();
        adapt_track_event_config(&mut track_event_config, privacy_filtering_enabled);
        config.track_event_config_raw = services.serialize_track_event_config(&track_event_config);
    }
}

/// `GetDefaultPerfettoConfig()`: a perfetto config for a Chrome trace config.
///
/// `default_trace_buffer_size` is the value that the C++ gets from
/// `GetDefaultTraceBufferSize()`. It is a parameter because the C++ reads it
/// from the `TraceStartupConfig` instance, which the constructor of that
/// instance may still be building.
///
/// # Panics
///
/// Panics for `RECORD_MODE` `ECHO_TO_CONSOLE`, as the C++ NOTREACHED does.
pub fn get_default_perfetto_config(
    chrome_config: &dyn ChromeTraceConfig,
    privacy_filtering_enabled: bool,
    convert_to_legacy_json: bool,
    json_agent_label_filter: &str,
    services: &dyn TracingServices,
    default_trace_buffer_size: ByteSize,
) -> TraceConfig {
    get_default_perfetto_config_for_os(
        chrome_config,
        privacy_filtering_enabled,
        convert_to_legacy_json,
        json_agent_label_filter,
        services,
        default_trace_buffer_size,
        ChromeOsBuild::LINUX,
    )
}

/// `GetDefaultPerfettoConfig()`, with the ChromeOS build flags as a parameter.
/// See [`get_default_perfetto_config`].
pub fn get_default_perfetto_config_for_os(
    chrome_config: &dyn ChromeTraceConfig,
    privacy_filtering_enabled: bool,
    convert_to_legacy_json: bool,
    json_agent_label_filter: &str,
    services: &dyn TracingServices,
    default_trace_buffer_size: ByteSize,
    os: ChromeOsBuild,
) -> TraceConfig {
    let mut perfetto_config = TraceConfig::default();

    let mut size_limit = chrome_config.trace_buffer_size_in_bytes();
    if size_limit.is_zero() {
        // If the trace config did not give a buffer size, use the default.
        size_limit = default_trace_buffer_size;
    }
    let fill_policy = match chrome_config.trace_record_mode() {
        TraceRecordMode::RecordUntilFull | TraceRecordMode::RecordAsMuchAsPossible => {
            FillPolicy::Discard
        }
        TraceRecordMode::RecordContinuously => FillPolicy::RingBuffer,
        TraceRecordMode::EchoToConsole => {
            panic!("ECHO_TO_CONSOLE has no perfetto buffer policy (NOTREACHED)")
        }
    };
    perfetto_config.buffers.push(BufferConfig {
        size_kb: Some(size_kb(size_limit)),
        fill_policy: Some(fill_policy),
    });
    perfetto_config.buffers.push(BufferConfig {
        size_kb: Some(size_kb(METADATA_BUFFER_SIZE)),
        fill_policy: Some(FillPolicy::Discard),
    });

    adapt_builtin_data_sources_config(
        &mut perfetto_config.builtin_data_sources,
        privacy_filtering_enabled,
    );

    perfetto_config.incremental_state_config = Some(IncrementalStateConfig {
        clear_period_ms: Some(DEFAULT_INCREMENTAL_STATE_CLEAR_PERIOD_MS),
    });

    // The process filter is stripped from the config string that goes to
    // perfetto, so that perfetto does not reject it from a later
    // ChangeTraceConfig as an unsupported update. The buffer size is stripped
    // too, so that chrome does not reject an update to it after startup
    // tracing (see trace_startup.cc). For perfetto the buffer size is the
    // buffer config above.
    let mut stripped_config = chrome_config.clone_box();
    stripped_config.clear_process_filter_config();
    stripped_config.set_trace_buffer_size_in_bytes(ByteSize::ZERO);
    stripped_config.set_trace_buffer_size_in_events(0);

    let options = ChromeDataSourceOptions {
        privacy_filtering_enabled,
        convert_to_legacy_json,
        json_agent_label_filter: json_agent_label_filter.to_owned(),
        enable_package_name_filter: chrome_config.is_event_package_name_filter_enabled(),
    };
    add_data_source_configs_for_os(
        &mut perfetto_config,
        &chrome_config.included_process_ids(),
        stripped_config.as_ref(),
        chrome_config.is_systrace_enabled(),
        &options,
        services,
        os,
    );

    perfetto_config
}

/// `AdaptPerfettoConfigForChrome()`. Modifies `perfetto_config` so that it can
/// be used for recording from Chrome's internal tracing service. Returns true,
/// as the C++ does on every path.
///
/// `default_trace_buffer_size` is the value of `GetDefaultTraceBufferSize()`,
/// which is a parameter for the reason given at [`get_default_perfetto_config`].
pub fn adapt_perfetto_config_for_chrome(
    perfetto_config: &mut TraceConfig,
    privacy_filtering_enabled: bool,
    enable_package_name_filter: bool,
    enable_system_backend: bool,
    services: &dyn TracingServices,
    default_trace_buffer_size: ByteSize,
) -> bool {
    if perfetto_config.buffers.is_empty() {
        perfetto_config.buffers.push(BufferConfig {
            size_kb: Some(size_kb(default_trace_buffer_size)),
            fill_policy: Some(FillPolicy::RingBuffer),
        });
    }

    adapt_builtin_data_sources_config(
        &mut perfetto_config.builtin_data_sources,
        privacy_filtering_enabled,
    );
    if perfetto_config.incremental_state_config.is_none() {
        perfetto_config.incremental_state_config = Some(IncrementalStateConfig {
            clear_period_ms: Some(DEFAULT_INCREMENTAL_STATE_CLEAR_PERIOD_MS),
        });
    }

    for data_source in &mut perfetto_config.data_sources {
        adapt_data_source_config(
            &mut data_source.config,
            privacy_filtering_enabled,
            enable_package_name_filter,
            enable_system_backend,
            services,
        );
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chrome_trace_config::{MemoryDumpConfig, TraceRecordMode};
    use crate::perfetto_model::{BuiltinClock, ChromiumHistogramSamplesConfig, TrackEventConfig};
    use chromium_base::value::Dict;
    use services_tracing_s1::perfetto_data_source_names::META_DATA2_SOURCE_NAME;

    /// Services for tests that never reach the protobuf calls.
    struct NoProtobuf;

    impl TracingServices for NoProtobuf {
        fn new_trace_config(&self, _: &str, _: &str) -> Box<dyn ChromeTraceConfig> {
            unreachable!("not used by this test")
        }
        fn new_trace_config_from_dict(&self, _: &Dict) -> Box<dyn ChromeTraceConfig> {
            unreachable!("not used by this test")
        }
        fn new_default_trace_config(&self) -> Box<dyn ChromeTraceConfig> {
            unreachable!("not used by this test")
        }
        fn serialize_track_event_config(&self, _: &TrackEventConfig) -> Vec<u8> {
            unreachable!("not used by this test")
        }
        fn parse_track_event_config(&self, _: &[u8]) -> Option<TrackEventConfig> {
            unreachable!("not used by this test")
        }
        fn serialize_histogram_samples_config(
            &self,
            _: &ChromiumHistogramSamplesConfig,
        ) -> Vec<u8> {
            unreachable!("not used by this test")
        }
        fn parse_histogram_samples_config(
            &self,
            _: &[u8],
        ) -> Option<ChromiumHistogramSamplesConfig> {
            unreachable!("not used by this test")
        }
        fn parse_trace_config(&self, _: &[u8]) -> Option<TraceConfig> {
            unreachable!("not used by this test")
        }
        fn snappy_uncompress(&self, _: &[u8]) -> Option<Vec<u8>> {
            unreachable!("not used by this test")
        }
        fn read_trace_config_handle(&self, _: &str) -> Option<Vec<u8>> {
            unreachable!("not used by this test")
        }
    }

    #[test]
    fn default_buffer_size_without_switch_is_200_mib() {
        assert_eq!(
            default_trace_buffer_size_from_limit("").in_bytes(),
            200 * 1024 * 1024
        );
    }

    #[test]
    fn default_buffer_size_reads_kilobytes() {
        assert_eq!(
            default_trace_buffer_size_from_limit("42").in_bytes(),
            42 * 1024
        );
        assert_eq!(
            default_trace_buffer_size_from_limit("+7").in_bytes(),
            7 * 1024
        );
    }

    #[test]
    fn default_buffer_size_ignores_invalid_values() {
        // base::StringToSizeT fails on these, so the default is used.
        let default = 200 * 1024 * 1024;
        assert_eq!(
            default_trace_buffer_size_from_limit("-1").in_bytes(),
            default
        );
        assert_eq!(
            default_trace_buffer_size_from_limit("12x").in_bytes(),
            default
        );
        assert_eq!(
            default_trace_buffer_size_from_limit(" 12").in_bytes(),
            default
        );
    }

    #[test]
    fn add_data_source_config_sets_chrome_fields() {
        let mut config = TraceConfig::default();
        let options = ChromeDataSourceOptions {
            privacy_filtering_enabled: true,
            convert_to_legacy_json: false,
            json_agent_label_filter: "agent".to_owned(),
            enable_package_name_filter: true,
        };
        let index = add_data_source_config(&mut config, META_DATA2_SOURCE_NAME, "{}", &options);
        assert_eq!(index, 0);
        let source = &config.data_sources[0];
        assert_eq!(source.config.name, META_DATA2_SOURCE_NAME);
        assert_eq!(source.config.target_buffer, Some(0));
        let chrome = source.config.chrome_config.as_ref().expect("chrome config");
        assert_eq!(chrome.trace_config.as_deref(), Some("{}"));
        assert_eq!(chrome.privacy_filtering_enabled, Some(true));
        assert_eq!(chrome.convert_to_legacy_json, Some(false));
        assert_eq!(chrome.event_package_name_filter_enabled, Some(true));
        assert_eq!(chrome.json_agent_label_filter.as_deref(), Some("agent"));
    }

    #[test]
    fn add_data_source_config_leaves_empty_strings_unset() {
        let mut config = TraceConfig::default();
        let options = ChromeDataSourceOptions::default();
        assert_eq!(add_data_source_config(&mut config, "a", "", &options), 0);
        assert_eq!(add_data_source_config(&mut config, "b", "", &options), 1);
        let chrome = config.data_sources[1]
            .config
            .chrome_config
            .as_ref()
            .expect("chrome config");
        assert_eq!(chrome.trace_config, None);
        assert_eq!(chrome.json_agent_label_filter, None);
    }

    #[test]
    fn adapt_builtin_keeps_an_existing_clock() {
        let existing = BuiltinClock(7);
        let mut builtin = BuiltinDataSource {
            primary_trace_clock: Some(existing),
            ..Default::default()
        };
        adapt_builtin_data_sources_config(&mut builtin, false);
        assert_eq!(builtin.primary_trace_clock, Some(existing));
        assert!(!builtin.disable_trace_config);
    }

    #[test]
    fn adapt_builtin_sets_clock_and_privacy_flags() {
        let mut builtin = BuiltinDataSource::default();
        adapt_builtin_data_sources_config(&mut builtin, true);
        assert_eq!(builtin.primary_trace_clock, Some(TRACE_CLOCK_ID));
        assert!(builtin.disable_trace_config);
        assert!(builtin.disable_system_info);
        assert!(builtin.disable_service_events);
    }

    #[test]
    fn adapt_track_event_config_sets_defaults_and_privacy() {
        let mut config = TrackEventConfig::default();
        adapt_track_event_config(&mut config, true);
        assert_eq!(config.enable_thread_time_sampling, Some(true));
        assert_eq!(config.timestamp_unit_multiplier, Some(1000));
        assert_eq!(config.filter_dynamic_event_names, Some(true));
        assert_eq!(config.filter_debug_annotations, Some(true));

        let mut kept = TrackEventConfig {
            enable_thread_time_sampling: Some(false),
            timestamp_unit_multiplier: Some(1),
            ..Default::default()
        };
        adapt_track_event_config(&mut kept, false);
        assert_eq!(kept.enable_thread_time_sampling, Some(false));
        assert_eq!(kept.timestamp_unit_multiplier, Some(1));
        assert_eq!(kept.filter_dynamic_event_names, None);
    }

    #[test]
    fn adapt_perfetto_config_adds_buffer_and_clock_without_data_sources() {
        let mut config = TraceConfig::default();
        let services = NoProtobuf;
        assert!(adapt_perfetto_config_for_chrome(
            &mut config,
            false,
            false,
            false,
            &services,
            ByteSize::mib(200),
        ));
        assert_eq!(config.buffers.len(), 1);
        assert_eq!(config.buffers[0].size_kb, Some(200 * 1024));
        assert_eq!(config.buffers[0].fill_policy, Some(FillPolicy::RingBuffer));
        assert_eq!(
            config.builtin_data_sources.primary_trace_clock,
            Some(TRACE_CLOCK_ID)
        );
        assert_eq!(
            config.incremental_state_config,
            Some(IncrementalStateConfig {
                clear_period_ms: Some(500)
            })
        );
    }

    #[test]
    fn metadata_buffer_size_is_256_kib() {
        assert_eq!(METADATA_BUFFER_SIZE.in_kib(), 256);
    }

    /// A config with system tracing enabled and no categories, for the
    /// ChromeOS branches of `AddDataSourceConfigs`.
    struct SystraceConfig;

    impl ChromeTraceConfig for SystraceConfig {
        fn clone_box(&self) -> Box<dyn ChromeTraceConfig> {
            Box::new(SystraceConfig)
        }
        fn trace_record_mode(&self) -> TraceRecordMode {
            TraceRecordMode::RecordUntilFull
        }
        fn trace_buffer_size_in_bytes(&self) -> ByteSize {
            ByteSize::ZERO
        }
        fn set_trace_buffer_size_in_bytes(&mut self, _size: ByteSize) {}
        fn set_trace_buffer_size_in_events(&mut self, _events: u64) {}
        fn is_systrace_enabled(&self) -> bool {
            true
        }
        fn is_event_package_name_filter_enabled(&self) -> bool {
            false
        }
        fn is_category_group_enabled(&self, _category_group_name: &str) -> bool {
            false
        }
        fn included_process_ids(&self) -> Vec<i32> {
            Vec::new()
        }
        fn clear_process_filter_config(&mut self) {}
        fn histogram_names(&self) -> Vec<String> {
            Vec::new()
        }
        fn reset_memory_dump_config(&mut self, _memory_dump_config: &MemoryDumpConfig) {}
        fn to_config_string(&self) -> String {
            String::new()
        }
        fn to_perfetto_track_event_config_raw(&self, _privacy_filtering_enabled: bool) -> Vec<u8> {
            Vec::new()
        }
    }

    fn source_names(config: &TraceConfig) -> Vec<&str> {
        config
            .data_sources
            .iter()
            .map(|source| source.config.name.as_str())
            .collect()
    }

    fn default_options(privacy_filtering_enabled: bool) -> ChromeDataSourceOptions {
        ChromeDataSourceOptions {
            privacy_filtering_enabled,
            convert_to_legacy_json: false,
            json_agent_label_filter: String::new(),
            enable_package_name_filter: false,
        }
    }

    #[test]
    fn linux_build_adds_no_system_or_arc_source() {
        let mut config = TraceConfig::default();
        add_data_source_configs(
            &mut config,
            &[],
            &SystraceConfig,
            true,
            &default_options(false),
            &NoProtobuf,
        );
        assert_eq!(
            source_names(&config),
            vec!["track_event", META_DATA2_SOURCE_NAME]
        );
    }

    #[test]
    fn chromeos_adds_the_system_source_then_the_arc_source() {
        let mut config = TraceConfig::default();
        add_data_source_configs_for_os(
            &mut config,
            &[],
            &SystraceConfig,
            true,
            &default_options(false),
            &NoProtobuf,
            ChromeOsBuild {
                chromeos_or_castos: true,
                chromeos: true,
            },
        );
        assert_eq!(
            source_names(&config),
            vec![
                "track_event",
                SYSTEM_TRACE_DATA_SOURCE_NAME,
                ARC_TRACE_DATA_SOURCE_NAME,
                META_DATA2_SOURCE_NAME,
            ]
        );
        // The system and ARC sources take the config string of the trace.
        assert_eq!(config.data_sources[1].config.target_buffer, Some(0));
        assert_eq!(config.data_sources[3].config.target_buffer, Some(1));
    }

    #[test]
    fn castos_adds_the_system_source_only() {
        let mut config = TraceConfig::default();
        add_data_source_configs_for_os(
            &mut config,
            &[],
            &SystraceConfig,
            true,
            &default_options(false),
            &NoProtobuf,
            ChromeOsBuild {
                chromeos_or_castos: true,
                chromeos: false,
            },
        );
        assert_eq!(
            source_names(&config),
            vec![
                "track_event",
                SYSTEM_TRACE_DATA_SOURCE_NAME,
                META_DATA2_SOURCE_NAME
            ]
        );
    }

    #[test]
    fn chromeos_system_sources_need_systrace_and_no_privacy_filtering() {
        let os = ChromeOsBuild {
            chromeos_or_castos: true,
            chromeos: true,
        };
        let mut private = TraceConfig::default();
        add_data_source_configs_for_os(
            &mut private,
            &[],
            &SystraceConfig,
            true,
            &default_options(true),
            &NoProtobuf,
            os,
        );
        assert_eq!(
            source_names(&private),
            vec!["track_event", META_DATA2_SOURCE_NAME]
        );

        let mut no_systrace = TraceConfig::default();
        add_data_source_configs_for_os(
            &mut no_systrace,
            &[],
            &SystraceConfig,
            false,
            &default_options(false),
            &NoProtobuf,
            os,
        );
        assert_eq!(
            source_names(&no_systrace),
            vec!["track_event", META_DATA2_SOURCE_NAME]
        );
    }

    #[test]
    fn linux_flags_are_the_values_of_the_constants() {
        assert_eq!(
            ChromeOsBuild::LINUX,
            ChromeOsBuild {
                chromeos_or_castos: false,
                chromeos: false,
            }
        );
    }
}
