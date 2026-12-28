// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `services/tracing/public/cpp/trace_startup_config.{h,cc}`.
//!
//! The C++ process-wide instance is a thread-local here: see
//! [`initialize_from_command_line`] and [`get_instance`]. The `base::CommandLine`
//! is passed in, as the C++ takes it. The `TraceConfig` class, perfetto's
//! protobuf messages and snappy are reached through [`TracingServices`].
//!
//! Android-only paths are not ported. On Linux, `SetBackgroundStartupTracingEnabled`
//! does nothing, and `EnableFromBackgroundTracing` does not enable tracing.

use std::cell::RefCell;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::command_line::CommandLine;
use chromium_base::strings::{base64_decode_forgiving, string_to_int};
use chromium_base::value::{JsonOptions, Value};
use components_affiliations_s1::tracing_switches as switches;
use services_tracing_s1::perfetto_data_source_names::META_DATA2_SOURCE_NAME;

use crate::byte_size::ByteSize;
use crate::chrome_trace_config::{
    MemoryDumpConfig, MemoryDumpLevelOfDetail, MemoryDumpTrigger, MemoryDumpType, TracingServices,
    MEMORY_DUMP_TRACE_CATEGORY,
};
use crate::perfetto_config::{
    adapt_perfetto_config_for_chrome, get_default_perfetto_config, size_kb, METADATA_BUFFER_SIZE,
};
use crate::perfetto_model::{
    BufferConfig, DataSource, DataSourceConfig, FillPolicy, TraceConfig, TrackEventConfig,
};

/// `kTraceConfigFileSizeLimit`: the largest trace config file that is loaded.
const TRACE_CONFIG_FILE_SIZE_LIMIT: usize = 64 * 1024;

/// `kTraceConfigParam`.
const TRACE_CONFIG_PARAM: &str = "trace_config";
/// `kStartupDurationParam`.
const STARTUP_DURATION_PARAM: &str = "startup_duration";
/// `kResultFileParam`.
const RESULT_FILE_PARAM: &str = "result_file";
/// `kResultDirectoryParam`.
const RESULT_DIRECTORY_PARAM: &str = "result_directory";

/// `kDefaultStartupCategories`: the Linux and ChromeOS list, which is the
/// `#else` branch, after `__metadata`.
const DEFAULT_STARTUP_CATEGORIES: [&str; 7] = [
    "__metadata",
    "benchmark",
    "toplevel",
    "startup",
    "disabled-by-default-file",
    "toplevel.flow",
    "download_service",
];

/// `kDefaultStartupDurationInSeconds`.
const DEFAULT_STARTUP_DURATION_IN_SECONDS: i32 = 5;

thread_local! {
    /// `g_instance`: the active instance of this thread.
    static INSTANCE: RefCell<Option<Rc<TraceStartupConfig>>> = const { RefCell::new(None) };
}

/// `TraceStartupConfig::SessionOwner`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionOwner {
    TracingController,
    DevToolsTracingHandler,
    /// The background tracing config set in application preferences on the
    /// previous session, for the current session.
    BackgroundTracing,
    /// The system tracing takes over.
    SystemTracing,
}

/// `TraceStartupConfig::OutputFormat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputFormat {
    LegacyJson,
    Proto,
}

/// The services and the default buffer size that the enable functions need.
/// The C++ reads the buffer size from the instance that is being constructed,
/// so it is passed in here.
#[derive(Clone, Copy)]
struct Env<'a> {
    services: &'a dyn TracingServices,
    default_buffer_size: ByteSize,
}

/// `TraceStartupConfig`: an immutable configuration of startup tracing.
#[derive(Debug)]
pub struct TraceStartupConfig {
    is_enabled: bool,
    perfetto_config: TraceConfig,
    result_file: PathBuf,
    session_owner: SessionOwner,
    output_format: OutputFormat,
    process_track_uuid: Option<u64>,
    process_type: String,
    trace_buffer_handle: Option<String>,
    default_trace_buffer_size_limit_in_kb: String,
}

/// `TraceStartupConfig::InitializeFromCommandLine()`: makes the instance for
/// this thread from `command_line`.
///
/// # Panics
///
/// Panics if the instance is already initialized, as the C++ CHECKs.
pub fn initialize_from_command_line(command_line: &CommandLine, services: &dyn TracingServices) {
    let config = Rc::new(TraceStartupConfig::new(command_line, services));
    INSTANCE.with(|instance| {
        assert!(
            instance.borrow().is_none(),
            "TraceStartupConfig already initialized"
        );
        *instance.borrow_mut() = Some(config);
    });
}

/// `TraceStartupConfig::GetInstance()`. The C++ returns a reference; this
/// returns a shared handle to the same instance.
///
/// # Panics
///
/// Panics if the instance is not initialized, as the C++ CHECKs.
pub fn get_instance() -> Rc<TraceStartupConfig> {
    INSTANCE.with(|instance| match instance.borrow().as_ref() {
        Some(config) => Rc::clone(config),
        None => panic!(
            "TraceStartupConfig has not been initialized. \
             Call TraceStartupConfig::InitializeFromCommandLine first."
        ),
    })
}

/// `TraceStartupConfig::GetProcessTrackUuid(const base::CommandLine&)`.
///
/// Returns the value of `--trace-process-track-uuid` if it is a valid unsigned
/// number.
pub fn get_process_track_uuid(command_line: &CommandLine) -> Option<u64> {
    if command_line.has_switch(switches::TRACE_PROCESS_TRACK_UUID) {
        return string_to_int::<u64>(command_line.switch_value(switches::TRACE_PROCESS_TRACK_UUID));
    }
    None
}

/// `TraceStartupConfig::SetBackgroundStartupTracingEnabled()`.
///
/// On Linux and ChromeOS the C++ body is empty: the flag is saved only on
/// Android, which is not ported. The argument is ignored here for that reason.
pub fn set_background_startup_tracing_enabled(_enabled: bool) {}

impl TraceStartupConfig {
    /// `TraceStartupConfig(const base::CommandLine&)`, without registering the
    /// instance (see [`initialize_from_command_line`]).
    pub fn new(command_line: &CommandLine, services: &dyn TracingServices) -> Self {
        let mut config = Self {
            is_enabled: false,
            perfetto_config: TraceConfig::default(),
            result_file: PathBuf::new(),
            session_owner: SessionOwner::TracingController,
            output_format: OutputFormat::Proto,
            process_track_uuid: None,
            process_type: String::new(),
            trace_buffer_handle: None,
            default_trace_buffer_size_limit_in_kb: String::new(),
        };

        config.process_track_uuid = get_process_track_uuid(command_line);

        config.process_type = command_line.switch_value("type").to_owned();

        if command_line.has_switch(switches::TRACE_BUFFER_HANDLE) {
            config.trace_buffer_handle = Some(
                command_line
                    .switch_value(switches::TRACE_BUFFER_HANDLE)
                    .to_owned(),
            );
        }

        config.default_trace_buffer_size_limit_in_kb = command_line
            .switch_value(switches::DEFAULT_TRACE_BUFFER_SIZE_LIMIT_IN_KB)
            .to_owned();

        match command_line.switch_value(switches::TRACE_STARTUP_OWNER) {
            "devtools" => config.session_owner = SessionOwner::DevToolsTracingHandler,
            "system" => config.session_owner = SessionOwner::SystemTracing,
            _ => {}
        }

        let env = Env {
            services,
            default_buffer_size: crate::perfetto_config::default_trace_buffer_size_from_limit(
                &config.default_trace_buffer_size_limit_in_kb,
            ),
        };

        // The sources are tried in this order, and the first one that enables
        // tracing wins.
        let enabled_from_source = config.enable_from_command_line(command_line, env)
            || config.enable_from_config_handle(command_line, env)
            || config.enable_from_json_config_file(command_line, env)
            || config.enable_from_perfetto_config(command_line, env);
        if enabled_from_source {
            debug_assert!(config.is_enabled());
        } else if config.enable_from_background_tracing() {
            debug_assert!(config.is_enabled());
            debug_assert_eq!(config.session_owner, SessionOwner::BackgroundTracing);
            assert!(config.get_result_file().as_os_str().is_empty());
        }

        if config.is_enabled()
            && config.session_owner != SessionOwner::BackgroundTracing
            && command_line.has_switch(switches::TRACE_STARTUP_DURATION)
        {
            let startup_duration_str = command_line.switch_value(switches::TRACE_STARTUP_DURATION);
            // A value that does not parse is replaced by the default, as in the
            // C++; an empty value gives zero.
            let startup_duration_in_seconds = if startup_duration_str.is_empty() {
                0
            } else {
                string_to_int::<i32>(startup_duration_str)
                    .unwrap_or(DEFAULT_STARTUP_DURATION_IN_SECONDS)
            };
            if startup_duration_in_seconds > 0 {
                // The product is computed with wrapping arithmetic.
                config.perfetto_config.duration_ms =
                    Some(startup_duration_in_seconds.wrapping_mul(1000) as u32);
            }
        }

        config
    }

    /// `TraceStartupConfig()`: a config for an empty command line.
    pub fn new_without_command_line(services: &dyn TracingServices) -> Self {
        Self::new(
            &CommandLine::from_argv(std::iter::empty::<&str>()),
            services,
        )
    }

    /// `TraceStartupConfig::GetDefaultBackgroundStartupConfig()`: the minimum
    /// startup config, with enough events to debug issues.
    pub fn get_default_background_startup_config(
        services: &dyn TracingServices,
        default_trace_buffer_size: ByteSize,
    ) -> TraceConfig {
        let mut config = TraceConfig::default();

        config.buffers.push(BufferConfig {
            size_kb: Some(size_kb(default_trace_buffer_size)),
            fill_policy: Some(FillPolicy::RingBuffer),
        });
        config.buffers.push(BufferConfig {
            size_kb: Some(size_kb(METADATA_BUFFER_SIZE)),
            fill_policy: Some(FillPolicy::Discard),
        });

        let mut track_event_config = TrackEventConfig::default();
        for category in DEFAULT_STARTUP_CATEGORIES {
            track_event_config
                .enabled_categories
                .push(category.to_owned());
        }
        config.data_sources.push(DataSource {
            config: DataSourceConfig {
                name: "track_event".to_owned(),
                track_event_config_raw: services.serialize_track_event_config(&track_event_config),
                ..Default::default()
            },
            producer_name_filter: Vec::new(),
        });

        config.data_sources.push(DataSource {
            config: DataSourceConfig {
                name: META_DATA2_SOURCE_NAME.to_owned(),
                target_buffer: Some(1),
                ..Default::default()
            },
            producer_name_filter: Vec::new(),
        });

        adapt_perfetto_config_for_chrome(
            &mut config,
            true,
            true,
            false,
            services,
            default_trace_buffer_size,
        );
        config
    }

    /// `IsEnabled()`.
    pub fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    /// `ShouldAdoptBySessionOwner()`.
    pub fn should_adopt_by_session_owner(&self, owner: SessionOwner) -> bool {
        self.is_enabled && self.session_owner == owner
    }

    /// `GetPerfettoConfig()`.
    ///
    /// # Panics
    ///
    /// Only in debug builds, if the config is not enabled (DCHECK).
    pub fn get_perfetto_config(&self) -> TraceConfig {
        debug_assert!(self.is_enabled());
        self.perfetto_config.clone()
    }

    /// `GetOutputFormat()`.
    pub fn get_output_format(&self) -> OutputFormat {
        debug_assert!(self.is_enabled());
        self.output_format
    }

    /// `GetResultFile()`: the file to write the trace into.
    pub fn get_result_file(&self) -> &Path {
        debug_assert!(self.is_enabled());
        &self.result_file
    }

    /// `GetSessionOwner()`.
    pub fn get_session_owner(&self) -> SessionOwner {
        debug_assert!(self.is_enabled());
        self.session_owner
    }

    /// `GetProcessTrackUuid()`.
    pub fn get_process_track_uuid(&self) -> Option<u64> {
        self.process_track_uuid
    }

    /// `GetProcessType()`.
    pub fn get_process_type(&self) -> &str {
        &self.process_type
    }

    /// `GetTraceBufferHandle()`.
    pub fn get_trace_buffer_handle(&self) -> Option<&str> {
        self.trace_buffer_handle.as_deref()
    }

    /// `GetDefaultTraceBufferSizeLimitInKb()`.
    pub fn get_default_trace_buffer_size_limit_in_kb(&self) -> &str {
        &self.default_trace_buffer_size_limit_in_kb
    }

    /// `EnableFromCommandLine()`.
    fn enable_from_command_line(&mut self, command_line: &CommandLine, env: Env<'_>) -> bool {
        let tracing_enabled_from_command_line = command_line.has_switch(switches::TRACE_STARTUP)
            || command_line.has_switch(switches::ENABLE_TRACING);

        if command_line.has_switch(switches::TRACE_STARTUP_FORMAT) {
            if command_line.switch_value(switches::TRACE_STARTUP_FORMAT) == "json" {
                // The default is "proto", so switch to JSON only if "json" is
                // given.
                self.output_format = OutputFormat::LegacyJson;
            }
        } else if command_line.has_switch(switches::ENABLE_TRACING_FORMAT)
            && command_line.switch_value(switches::ENABLE_TRACING_FORMAT) == "json"
        {
            self.output_format = OutputFormat::LegacyJson;
        }

        // This check comes after the duration and output format, so that they
        // also apply to tracing from a config file.
        if !tracing_enabled_from_command_line {
            return false;
        }

        let categories = if command_line.has_switch(switches::TRACE_STARTUP) {
            command_line.switch_value(switches::TRACE_STARTUP)
        } else {
            command_line.switch_value(switches::ENABLE_TRACING)
        };

        let mut chrome_config = env.services.new_trace_config(
            categories,
            command_line.switch_value(switches::TRACE_STARTUP_RECORD_MODE),
        );

        if chrome_config.is_category_group_enabled(MEMORY_DUMP_TRACE_CATEGORY) {
            chrome_config.reset_memory_dump_config(&startup_memory_dump_config());
        }

        self.perfetto_config = get_default_perfetto_config(
            chrome_config.as_ref(),
            false,
            self.output_format != OutputFormat::Proto,
            "",
            env.services,
            env.default_buffer_size,
        );

        self.result_file = PathBuf::from(command_line.switch_value(switches::TRACE_STARTUP_FILE));

        self.is_enabled = true;
        true
    }

    /// `EnableFromConfigHandle()`. The C++ is compiled with Blink on Linux, so
    /// that branch is ported.
    ///
    /// # Panics
    ///
    /// Panics if the handle does not name a valid memory region, as the C++
    /// CHECKs.
    fn enable_from_config_handle(&mut self, command_line: &CommandLine, env: Env<'_>) -> bool {
        if !command_line.has_switch(switches::TRACE_CONFIG_HANDLE) {
            return false;
        }
        let handle = command_line.switch_value(switches::TRACE_CONFIG_HANDLE);
        let bytes = match env.services.read_trace_config_handle(handle) {
            Some(bytes) => bytes,
            None => panic!("Invald memory region passed on command line."),
        };

        let Some(config) = env.services.parse_trace_config(&bytes) else {
            // DLOG(WARNING) "Could not parse --trace-config-handle".
            return false;
        };
        self.perfetto_config = config;

        self.output_format = OutputFormat::Proto;
        for data_source in &self.perfetto_config.data_sources {
            let converts_to_legacy_json = data_source
                .config
                .chrome_config
                .as_ref()
                .is_some_and(|chrome| chrome.convert_to_legacy_json == Some(true));
            if converts_to_legacy_json {
                self.output_format = OutputFormat::LegacyJson;
                break;
            }
        }
        self.is_enabled = true;
        true
    }

    /// `EnableFromJsonConfigFile()`. On Linux the file comes from
    /// `--trace-config-file`.
    fn enable_from_json_config_file(&mut self, command_line: &CommandLine, env: Env<'_>) -> bool {
        if !command_line.has_switch(switches::TRACE_CONFIG_FILE) {
            return false;
        }
        let trace_config_file =
            PathBuf::from(command_line.switch_value(switches::TRACE_CONFIG_FILE));

        if trace_config_file.as_os_str().is_empty() {
            self.is_enabled = true;
            // DLOG(WARNING) "Use default trace config."
            let default_config = env.services.new_default_trace_config();
            self.perfetto_config = get_default_perfetto_config(
                default_config.as_ref(),
                false,
                self.output_format != OutputFormat::Proto,
                "",
                env.services,
                env.default_buffer_size,
            );
            self.perfetto_config.duration_ms =
                Some(DEFAULT_STARTUP_DURATION_IN_SECONDS.wrapping_mul(1000) as u32);
            return true;
        }

        if !trace_config_file.exists() {
            // DLOG(WARNING) "The trace config file does not exist."
            return false;
        }

        let Some(content) =
            read_file_with_max_size(&trace_config_file, TRACE_CONFIG_FILE_SIZE_LIMIT)
        else {
            // DLOG(WARNING) "Cannot read the trace config file correctly."
            return false;
        };
        // Content that is not UTF-8 is not JSON, so the parse below fails too.
        let Ok(content) = String::from_utf8(content) else {
            return false;
        };
        let Some(config) = self.parse_trace_json_config_file_content(&content, env) else {
            // DLOG(WARNING) "Cannot parse the trace config file correctly."
            return false;
        };
        self.perfetto_config = config;
        self.is_enabled = true;
        true
    }

    /// `EnableFromPerfettoConfig()`: the config comes from
    /// `--trace-perfetto-config` or `--trace-perfetto-config-file`.
    fn enable_from_perfetto_config(&mut self, command_line: &CommandLine, env: Env<'_>) -> bool {
        let config = if command_line.has_switch(switches::TRACE_PERFETTO_CONFIG) {
            let config_text = command_line.switch_value(switches::TRACE_PERFETTO_CONFIG);
            if config_text.is_empty() {
                // DLOG(WARNING) "--trace-perfetto-config needs a config string."
                return false;
            }
            match self.parse_encoded_perfetto_config(config_text, env) {
                Some(config) => config,
                None => {
                    // DLOG(WARNING) "Failed to parse perfetto config."
                    return false;
                }
            }
        } else if command_line.has_switch(switches::TRACE_PERFETTO_CONFIG_FILE) {
            let config_file =
                PathBuf::from(command_line.switch_value(switches::TRACE_PERFETTO_CONFIG_FILE));
            if config_file.as_os_str().is_empty() {
                // DLOG(WARNING) "--trace-perfetto-config-file needs a config file path."
                return false;
            }
            if !config_file.exists() {
                // DLOG(WARNING) "The perfetto config file does not exist."
                return false;
            }
            let Some(bytes) = read_file_with_max_size(&config_file, usize::MAX) else {
                // DLOG(WARNING) "Cannot read the trace config file correctly."
                return false;
            };
            let parsed = if has_pb_extension(&config_file) {
                self.parse_serialized_perfetto_config(&bytes, env)
            } else {
                let Ok(text) = String::from_utf8(bytes) else {
                    return false;
                };
                self.parse_encoded_perfetto_config(&text, env)
            };
            match parsed {
                Some(config) => config,
                None => {
                    // DLOG(WARNING) "Failed to parse perfetto config file."
                    return false;
                }
            }
        } else {
            return false;
        };

        let mut config = config;
        if !adapt_perfetto_config_for_chrome(
            &mut config,
            false,
            false,
            false,
            env.services,
            env.default_buffer_size,
        ) {
            // DLOG(WARNING) "Failed to adapt perfetto config."
            return false;
        }
        self.perfetto_config = config;
        self.is_enabled = true;
        true
    }

    /// `EnableFromBackgroundTracing()`. On Linux the C++ sets no flag, so
    /// nothing is enabled.
    fn enable_from_background_tracing(&mut self) -> bool {
        // The C++ plans to save the setting to a preference for the next
        // startup, but does not do so yet.
        false
    }

    /// `ParseTraceJsonConfigFileContent()`. Also sets the result file, as the
    /// C++ does.
    fn parse_trace_json_config_file_content(
        &mut self,
        content: &str,
        env: Env<'_>,
    ) -> Option<TraceConfig> {
        let value = Value::from_json_with(content, JsonOptions::CHROMIUM_EXTENSIONS)?;
        let dict = value.as_dict()?;

        let Some(Value::Dict(trace_config_dict)) = dict.get(TRACE_CONFIG_PARAM) else {
            return None;
        };
        let chrome_config = env.services.new_trace_config_from_dict(trace_config_dict);
        let mut perfetto_config = get_default_perfetto_config(
            chrome_config.as_ref(),
            false,
            self.output_format != OutputFormat::Proto,
            "",
            env.services,
            env.default_buffer_size,
        );

        // FindInt() accepts only integers, not doubles.
        let startup_duration_in_seconds = match dict.get(STARTUP_DURATION_PARAM) {
            Some(Value::Int(seconds)) => *seconds,
            _ => 0,
        };
        if startup_duration_in_seconds > 0 {
            perfetto_config.duration_ms =
                Some(startup_duration_in_seconds.wrapping_mul(1000) as u32);
        }

        if let Some(Value::String(result_file)) = dict.get(RESULT_FILE_PARAM) {
            self.result_file = PathBuf::from(result_file);
        } else if let Some(Value::String(result_dir)) = dict.get(RESULT_DIRECTORY_PARAM) {
            // The C++ uses the time in milliseconds since the Unix epoch.
            self.result_file =
                PathBuf::from(result_dir).join(format!("{}_chrome.pftrace", unix_millis_now()));
        }

        Some(perfetto_config)
    }

    /// `ParseSerializedPerfettoConfig()`.
    fn parse_serialized_perfetto_config(
        &self,
        config_bytes: &[u8],
        env: Env<'_>,
    ) -> Option<TraceConfig> {
        if config_bytes.is_empty() {
            return None;
        }
        env.services.parse_trace_config(config_bytes)
    }

    /// `ParseEncodedPerfettoConfig()`: base64, optionally snappy-compressed.
    fn parse_encoded_perfetto_config(
        &self,
        config_string: &str,
        env: Env<'_>,
    ) -> Option<TraceConfig> {
        let serialized_config = base64_decode_forgiving(config_string)?;

        // The serialized config may optionally be compressed.
        match env.services.snappy_uncompress(&serialized_config) {
            Some(decompressed_config) => {
                self.parse_serialized_perfetto_config(&decompressed_config, env)
            }
            None => self.parse_serialized_perfetto_config(&serialized_config, env),
        }
    }
}

/// `MemoryDumpConfig` of the detailed periodic dump that the startup config
/// sets when the memory-infra category is on.
fn startup_memory_dump_config() -> MemoryDumpConfig {
    let mut memory_config = MemoryDumpConfig::default();
    memory_config.triggers.push(MemoryDumpTrigger {
        min_time_between_dumps_ms: 10000,
        level_of_detail: MemoryDumpLevelOfDetail::Detailed,
        trigger_type: MemoryDumpType::PeriodicInterval,
    });
    memory_config
        .allowed_dump_modes
        .insert(MemoryDumpLevelOfDetail::Detailed);
    memory_config
}

/// `base::ReadFileToStringWithMaxSize()`: `None` if the path refers to a parent
/// directory, if the file cannot be opened or read, or if it is larger than
/// `max_size`. At most `max_size + 1` bytes are read, so a larger file is not
/// loaded into memory.
fn read_file_with_max_size(path: &Path, max_size: usize) -> Option<Vec<u8>> {
    if path
        .components()
        .any(|component| component == Component::ParentDir)
    {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let limit = u64::try_from(max_size)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    let mut contents = Vec::new();
    file.take(limit).read_to_end(&mut contents).ok()?;
    if contents.len() > max_size {
        return None;
    }
    Some(contents)
}

/// `base::FilePath::CompareEqualIgnoreCase(path.Extension(), ".pb")`.
///
/// `FilePath::Extension()` of a base name that is exactly `.pb` is `.pb`, so
/// the name only has to end with `.pb`, ignoring ASCII case. `Path::extension`
/// would not count that name, so the name is compared directly.
fn has_pb_extension(path: &Path) -> bool {
    let Some(name) = path.file_name() else {
        return false;
    };
    let bytes = name.as_encoded_bytes();
    bytes.len() >= 3
        && bytes
            .get(bytes.len() - 3..)
            .is_some_and(|tail| tail.eq_ignore_ascii_case(b".pb"))
}

/// The time in milliseconds since the Unix epoch, as `Time::Now()`.
fn unix_millis_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chrome_trace_config::{
        ChromeTraceConfig, MemoryDumpConfig, TraceRecordMode, TracingServices,
    };
    use crate::perfetto_model::{ChromiumHistogramSamplesConfig, TrackEventConfig};
    use chromium_base::value::Dict;

    /// Services for the tests that do not enable tracing, so that no protobuf
    /// or TraceConfig call is made.
    struct NoTracing;

    impl TracingServices for NoTracing {
        fn new_trace_config(&self, _: &str, _: &str) -> Box<dyn ChromeTraceConfig> {
            unreachable!("tracing is not enabled in this test")
        }
        fn new_trace_config_from_dict(&self, _: &Dict) -> Box<dyn ChromeTraceConfig> {
            unreachable!("tracing is not enabled in this test")
        }
        fn new_default_trace_config(&self) -> Box<dyn ChromeTraceConfig> {
            unreachable!("tracing is not enabled in this test")
        }
        fn serialize_track_event_config(&self, _: &TrackEventConfig) -> Vec<u8> {
            unreachable!("tracing is not enabled in this test")
        }
        fn parse_track_event_config(&self, _: &[u8]) -> Option<TrackEventConfig> {
            unreachable!("tracing is not enabled in this test")
        }
        fn serialize_histogram_samples_config(
            &self,
            _: &ChromiumHistogramSamplesConfig,
        ) -> Vec<u8> {
            unreachable!("tracing is not enabled in this test")
        }
        fn parse_histogram_samples_config(
            &self,
            _: &[u8],
        ) -> Option<ChromiumHistogramSamplesConfig> {
            unreachable!("tracing is not enabled in this test")
        }
        fn parse_trace_config(&self, _: &[u8]) -> Option<TraceConfig> {
            unreachable!("tracing is not enabled in this test")
        }
        fn snappy_uncompress(&self, _: &[u8]) -> Option<Vec<u8>> {
            unreachable!("tracing is not enabled in this test")
        }
        fn read_trace_config_handle(&self, _: &str) -> Option<Vec<u8>> {
            unreachable!("tracing is not enabled in this test")
        }
    }

    #[test]
    fn process_track_uuid_is_parsed_from_the_switch() {
        let line = CommandLine::from_argv(["chrome", "--trace-process-track-uuid=123"]);
        assert_eq!(get_process_track_uuid(&line), Some(123));
    }

    #[test]
    fn process_track_uuid_is_none_when_missing_or_invalid() {
        let missing = CommandLine::from_argv(["chrome"]);
        assert_eq!(get_process_track_uuid(&missing), None);
        let invalid = CommandLine::from_argv(["chrome", "--trace-process-track-uuid=-5"]);
        assert_eq!(get_process_track_uuid(&invalid), None);
    }

    #[test]
    fn set_background_startup_tracing_enabled_does_nothing_on_linux() {
        set_background_startup_tracing_enabled(true);
        set_background_startup_tracing_enabled(false);
    }

    #[test]
    fn trace_startup_config_not_enabled() {
        let config = TraceStartupConfig::new(&CommandLine::from_argv(["chrome"]), &NoTracing);
        assert!(!config.is_enabled());
        assert!(!config.should_adopt_by_session_owner(SessionOwner::TracingController));
    }

    #[test]
    fn trace_startup_disabled_system_owner() {
        // Setting the owner to 'system' is not enough to start tracing.
        let line = CommandLine::from_argv(["chrome", "--trace-startup-owner=system"]);
        let config = TraceStartupConfig::new(&line, &NoTracing);
        assert!(!config.is_enabled());
    }

    #[test]
    fn trace_startup_config_enabled_with_invalid_path() {
        // The file does not exist, so no config is read and nothing is enabled.
        let line = CommandLine::from_argv([
            "chrome",
            "--trace-config-file=invalid-trace-config-file-path",
        ]);
        let config = TraceStartupConfig::new(&line, &NoTracing);
        assert!(!config.is_enabled());
    }

    /// A file in the temporary directory that is removed when dropped.
    struct TempConfigFile(PathBuf);

    impl TempConfigFile {
        fn new(name: &str, content: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("services-tracing-s2-{}-{name}", std::process::id()));
            std::fs::write(&path, content).expect("write the test config file");
            Self(path)
        }

        fn switch(&self, name: &str) -> String {
            format!("--{name}={}", self.0.display())
        }
    }

    impl Drop for TempConfigFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn empty_inline_perfetto_config() {
        let line = CommandLine::from_argv(["chrome", "--trace-perfetto-config="]);
        let config = TraceStartupConfig::new(&line, &NoTracing);
        assert!(!config.is_enabled());
    }

    #[test]
    fn content_without_trace_config() {
        let file = TempConfigFile::new(
            "content_without_trace_config",
            r#"{"startup_duration":10,"result_file":"trace_result_file.log"}"#,
        );
        let switch = file.switch("trace-config-file");
        let line = CommandLine::from_argv(["chrome", switch.as_str()]);
        let config = TraceStartupConfig::new(&line, &NoTracing);
        assert!(!config.is_enabled());
    }

    #[test]
    fn invalid_json_content() {
        let file = TempConfigFile::new("invalid_json_content", "invalid trace config file content");
        let switch = file.switch("trace-config-file");
        let line = CommandLine::from_argv(["chrome", switch.as_str()]);
        let config = TraceStartupConfig::new(&line, &NoTracing);
        assert!(!config.is_enabled());
    }

    #[test]
    fn empty_content() {
        let file = TempConfigFile::new("empty_content", "");
        let switch = file.switch("trace-config-file");
        let line = CommandLine::from_argv(["chrome", switch.as_str()]);
        let config = TraceStartupConfig::new(&line, &NoTracing);
        assert!(!config.is_enabled());
    }

    #[test]
    fn pb_extension_is_recognized_like_file_path_extension() {
        assert!(has_pb_extension(Path::new("config.pb")));
        assert!(has_pb_extension(Path::new("dir/config.PB")));
        // FilePath::Extension() of a name that is exactly ".pb" is ".pb".
        assert!(has_pb_extension(Path::new("dir/.pb")));
        assert!(!has_pb_extension(Path::new("config.pbx")));
        assert!(!has_pb_extension(Path::new("pb")));
        assert!(!has_pb_extension(Path::new("config.txt")));
    }

    #[test]
    fn file_larger_than_the_limit_is_not_read() {
        let file = TempConfigFile::new("max_size_limit", "0123456789");
        assert_eq!(
            read_file_with_max_size(&file.0, 10),
            Some(b"0123456789".to_vec())
        );
        assert_eq!(read_file_with_max_size(&file.0, 9), None);
        assert_eq!(
            read_file_with_max_size(Path::new("../etc/passwd"), 10),
            None
        );
    }

    #[test]
    fn command_line_accessors() {
        let line = CommandLine::from_argv([
            "chrome",
            "--type=renderer",
            "--trace-process-track-uuid=12345",
            "--trace-buffer-handle=handle_test",
            "--default-trace-buffer-size-limit-in-kb=1024",
        ]);
        let config = TraceStartupConfig::new(&line, &NoTracing);
        assert_eq!(config.get_process_type(), "renderer");
        assert_eq!(config.get_process_track_uuid(), Some(12345));
        assert_eq!(config.get_trace_buffer_handle(), Some("handle_test"));
        assert_eq!(config.get_default_trace_buffer_size_limit_in_kb(), "1024");
    }

    #[test]
    fn default_background_startup_config_sources() {
        struct Recording;
        impl TracingServices for Recording {
            fn new_trace_config(&self, _: &str, _: &str) -> Box<dyn ChromeTraceConfig> {
                unreachable!()
            }
            fn new_trace_config_from_dict(&self, _: &Dict) -> Box<dyn ChromeTraceConfig> {
                unreachable!()
            }
            fn new_default_trace_config(&self) -> Box<dyn ChromeTraceConfig> {
                unreachable!()
            }
            fn serialize_track_event_config(&self, config: &TrackEventConfig) -> Vec<u8> {
                // Records the categories in the bytes, so that the test can
                // read them back.
                config.enabled_categories.join(",").into_bytes()
            }
            fn parse_track_event_config(&self, bytes: &[u8]) -> Option<TrackEventConfig> {
                let text = std::str::from_utf8(bytes).ok()?;
                let enabled_categories = if text.is_empty() {
                    Vec::new()
                } else {
                    text.split(',').map(str::to_owned).collect()
                };
                Some(TrackEventConfig {
                    enabled_categories,
                    ..Default::default()
                })
            }
            fn serialize_histogram_samples_config(
                &self,
                _: &ChromiumHistogramSamplesConfig,
            ) -> Vec<u8> {
                unreachable!()
            }
            fn parse_histogram_samples_config(
                &self,
                _: &[u8],
            ) -> Option<ChromiumHistogramSamplesConfig> {
                unreachable!()
            }
            fn parse_trace_config(&self, _: &[u8]) -> Option<TraceConfig> {
                unreachable!()
            }
            fn snappy_uncompress(&self, _: &[u8]) -> Option<Vec<u8>> {
                unreachable!()
            }
            fn read_trace_config_handle(&self, _: &str) -> Option<Vec<u8>> {
                unreachable!()
            }
        }

        let config = TraceStartupConfig::get_default_background_startup_config(
            &Recording,
            ByteSize::mib(200),
        );
        assert_eq!(config.buffers.len(), 2);
        assert_eq!(config.buffers[1].size_kb, Some(256));
        assert_eq!(config.data_sources[0].config.name, "track_event");
        assert_eq!(
            config.data_sources[0].config.track_event_config_raw,
            b"__metadata,benchmark,toplevel,startup,disabled-by-default-file,toplevel.flow,download_service"
        );
        assert_eq!(config.data_sources[1].config.name, META_DATA2_SOURCE_NAME);
        assert_eq!(config.data_sources[1].config.target_buffer, Some(1));
    }

    /// A `TraceConfig` stand-in for the tests that enable tracing. Its track
    /// event bytes name its categories, so that the test can check which
    /// config was used.
    #[derive(Clone)]
    struct FakeChromeConfig {
        categories: String,
    }

    impl ChromeTraceConfig for FakeChromeConfig {
        fn clone_box(&self) -> Box<dyn ChromeTraceConfig> {
            Box::new(self.clone())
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
            false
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
            self.categories.clone()
        }
        fn to_perfetto_track_event_config_raw(&self, privacy_filtering_enabled: bool) -> Vec<u8> {
            format!("{}|{privacy_filtering_enabled}", self.categories).into_bytes()
        }
    }

    /// Services for the tests that enable tracing from a command line or from
    /// the default config. Only the calls that those paths make are answered.
    struct FakeServices;

    impl TracingServices for FakeServices {
        fn new_trace_config(
            &self,
            categories: &str,
            _trace_options: &str,
        ) -> Box<dyn ChromeTraceConfig> {
            Box::new(FakeChromeConfig {
                categories: categories.to_owned(),
            })
        }
        fn new_trace_config_from_dict(&self, _dict: &Dict) -> Box<dyn ChromeTraceConfig> {
            Box::new(FakeChromeConfig {
                categories: "from-dict".to_owned(),
            })
        }
        fn new_default_trace_config(&self) -> Box<dyn ChromeTraceConfig> {
            Box::new(FakeChromeConfig {
                categories: String::new(),
            })
        }
        fn serialize_track_event_config(&self, _config: &TrackEventConfig) -> Vec<u8> {
            unreachable!("the tests do not serialize a track event config")
        }
        fn parse_track_event_config(&self, _bytes: &[u8]) -> Option<TrackEventConfig> {
            unreachable!("the tests do not parse a track event config")
        }
        fn serialize_histogram_samples_config(
            &self,
            _config: &ChromiumHistogramSamplesConfig,
        ) -> Vec<u8> {
            unreachable!("the tests do not serialize a histogram config")
        }
        fn parse_histogram_samples_config(
            &self,
            _bytes: &[u8],
        ) -> Option<ChromiumHistogramSamplesConfig> {
            unreachable!("the tests do not parse a histogram config")
        }
        fn parse_trace_config(&self, _bytes: &[u8]) -> Option<TraceConfig> {
            unreachable!("the tests do not parse a perfetto config")
        }
        fn snappy_uncompress(&self, _compressed: &[u8]) -> Option<Vec<u8>> {
            unreachable!("the tests do not uncompress")
        }
        fn read_trace_config_handle(&self, _handle: &str) -> Option<Vec<u8>> {
            unreachable!("the tests do not map a handle")
        }
    }

    #[test]
    fn trace_startup_enabled() {
        let line = CommandLine::from_argv(["chrome", "--trace-startup"]);
        let config = TraceStartupConfig::new(&line, &FakeServices);
        assert!(config.is_enabled());
    }

    #[test]
    fn trace_startup_enabled_system_owner() {
        // With owner and --trace-startup TraceStartupConfig should be enabled with
        // the owner being the system.
        let line =
            CommandLine::from_argv(["chrome", "--trace-startup-owner=system", "--trace-startup"]);
        let config = TraceStartupConfig::new(&line, &FakeServices);
        assert!(config.is_enabled());
        assert_eq!(config.get_session_owner(), SessionOwner::SystemTracing);
        assert!(config.should_adopt_by_session_owner(SessionOwner::SystemTracing));
        assert!(!config.should_adopt_by_session_owner(SessionOwner::TracingController));
    }

    #[test]
    fn trace_startup_config_enabled_without_path() {
        // The config file switch with no path uses the default config, which
        // has a track event source with the default config's bytes.
        let line = CommandLine::from_argv(["chrome", "--trace-config-file"]);
        let config = TraceStartupConfig::new(&line, &FakeServices);
        assert!(config.is_enabled());
        let perfetto_config = config.get_perfetto_config();
        assert!(perfetto_config.data_sources.len() >= 2);
        assert_eq!(perfetto_config.data_sources[0].config.name, "track_event");
        assert_eq!(
            perfetto_config.data_sources[0]
                .config
                .track_event_config_raw,
            FakeServices
                .new_default_trace_config()
                .to_perfetto_track_event_config_raw(false)
        );
        assert_eq!(perfetto_config.duration_ms, Some(5000));
        assert!(config.get_result_file().as_os_str().is_empty());
    }

    /// `kTraceConfig` of the C++ test: a Chrome trace config, as JSON.
    const TRACE_CONFIG_JSON: &str = r#"{"enable_argument_filter":true,"enable_package_name_filter":false,"enable_systrace":true,"excluded_categories":["excluded","exc_pattern*"],"included_categories":["included","inc_pattern*","disabled-by-default-cc"],"record_mode":"record-continuously"}"#;

    /// `GetTraceConfigFileContent(trace_config, startup_duration, result_file)` of
    /// the C++ test. The first two arguments are JSON texts; empty ones are left
    /// out.
    fn trace_config_file_content(
        trace_config: &str,
        startup_duration: &str,
        result_file: &str,
    ) -> String {
        let mut members = Vec::new();
        if !trace_config.is_empty() {
            members.push(format!("\"trace_config\":{trace_config}"));
        }
        if !startup_duration.is_empty() {
            members.push(format!("\"startup_duration\":{startup_duration}"));
        }
        if !result_file.is_empty() {
            members.push(format!("\"result_file\":\"{result_file}\""));
        }
        format!("{{{}}}", members.join(","))
    }

    /// Makes a config file with `content` and enables tracing from it, as the
    /// C++ tests do with `--trace-config-file`.
    fn enable_from_config_file(name: &str, content: &str) -> (TempConfigFile, TraceStartupConfig) {
        let file = TempConfigFile::new(name, content);
        let switch = file.switch("trace-config-file");
        let line = CommandLine::from_argv(["chrome", switch.as_str()]);
        let config = TraceStartupConfig::new(&line, &FakeServices);
        (file, config)
    }

    // The C++ tests of the JSON config file that check the bytes of the track
    // event config below expect the bytes of `base::trace_event::TraceConfig`,
    // whose implementation is in no crate. Those checks are not made here; the
    // rest of each test is.

    #[test]
    fn valid_json_content() {
        let content = trace_config_file_content(TRACE_CONFIG_JSON, "10", "trace_result_file.log");
        let (_file, config) = enable_from_config_file("valid_json_content", &content);
        assert!(config.is_enabled());
        let perfetto_config = config.get_perfetto_config();
        assert!(perfetto_config.data_sources.len() >= 2);
        assert_eq!(perfetto_config.data_sources[0].config.name, "track_event");
        assert_eq!(perfetto_config.duration_ms, Some(10_000));
        assert_eq!(config.get_result_file(), Path::new("trace_result_file.log"));
    }

    #[test]
    fn valid_content_with_only_trace_config() {
        let content = trace_config_file_content(TRACE_CONFIG_JSON, "", "");
        let (_file, config) =
            enable_from_config_file("valid_content_with_only_trace_config", &content);
        assert!(config.is_enabled());
        let perfetto_config = config.get_perfetto_config();
        assert!(perfetto_config.data_sources.len() >= 2);
        assert_eq!(perfetto_config.data_sources[0].config.name, "track_event");
        assert_eq!(perfetto_config.duration_ms, None);
        assert!(config.get_result_file().as_os_str().is_empty());
    }

    #[test]
    fn content_with_absolute_result_file_path() {
        let result_file_path = std::env::temp_dir().join(format!(
            "services-tracing-s2-{}-trace_result_file.log",
            std::process::id()
        ));
        assert!(result_file_path.is_absolute());
        let content = trace_config_file_content(
            TRACE_CONFIG_JSON,
            "10",
            &result_file_path.display().to_string(),
        );
        let (_file, config) =
            enable_from_config_file("content_with_absolute_result_file_path", &content);
        assert!(config.is_enabled());
        assert_eq!(config.get_result_file(), result_file_path.as_path());
    }

    #[test]
    fn content_with_negative_duration() {
        let content = trace_config_file_content(TRACE_CONFIG_JSON, "-1", "");
        let (_file, config) = enable_from_config_file("content_with_negative_duration", &content);
        assert!(config.is_enabled());
        let perfetto_config = config.get_perfetto_config();
        assert!(perfetto_config.data_sources.len() >= 2);
        assert_eq!(perfetto_config.data_sources[0].config.name, "track_event");
        // A duration that is not positive is not set.
        assert_eq!(perfetto_config.duration_ms, None);
        assert!(config.get_result_file().as_os_str().is_empty());
    }
}
