// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/policy_logger.{h,cc}`.
//!
//! The logger keeps the most recent policy log lines in memory, and can
//! compress the older ones with gzip. Each logger is per thread: the C++
//! `GetInstance()` is one singleton for the process, and the Rust
//! [`get_instance`] is a thread-local one.
//!
//! ## Differences from the C++
//!
//! - Writing to the logging system (`LOG`, `VLOG`, `DLOG`) is not ported. The
//!   `LogHelper` only stores the message. [`LogHelper::output_severity`] says
//!   what the C++ would pass to the logging system.
//! - The timestamp text is in UTC. The C++ uses the local time zone, which the
//!   standard library does not provide. The timestamps of new logs are whole
//!   seconds: `now()` drops the microseconds that the C++ keeps.
//! - gzip is not in any crate, so it is a trait, [`Gzip`], that the caller
//!   gives to [`PolicyLogger::enable_log_compression`].
//! - `version_info::GetLastChange()` is generated at build time and is in no
//!   crate. Its value is set with [`PolicyLogger::set_last_change`], and the
//!   default is the value that local builds have.
//! - Compression runs on the task queue that the caller gives, as in the C++.
//!   The callback of `get_as_list` and `get_as_mojo_list` is a task on that
//!   queue too, so it runs when the queue runs, after the compression tasks
//!   that were posted before it.
//! - `ash::GetChannel()` is a header that no crate has. The ChromeOS rule is
//!   [`is_policy_logging_enabled_on_chromeos`], and the caller passes it the
//!   channel. On Linux, [`is_policy_logging_enabled`] is always true.
//! - `CHECK_IS_TEST()` is not ported. The reset and the second enable are
//!   allowed in every build.
//! - Sequence checks are left out: the logger runs on one thread.
//! - `RecordPerformanceMetrics()` uses the size of the Rust `Log` for
//!   `sizeof(Log)`, which is a different number.
//! - A serialized log whose text is not UTF-8 ends the read, instead of being
//!   kept as bytes. `Log` holds `String`s, and only this port writes the
//!   compressed buffer.
//! - The logger is thread-local. A log that is written while its thread is
//!   tearing the logger down is not kept. The C++ logger lives until the process
//!   exits.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fmt::Display;
use std::rc::{Rc, Weak};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::bytes::Reader;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::Time;
use chromium_base::value::{Dict, List, Value};
use chromium_mojom::components::policy::resources::webui::mojom::policy::Log as MojoLog;
use components_variations_s2::channel::Channel;

/// `kChromiumCSUrlFormat`: the base of the Chromium Code Search URL.
const CHROMIUM_CS_URL_PREFIX: &str = "https://source.chromium.org/chromium/chromium/src/+/main:";

/// `kLastChangeSuffixFormat`: the suffix for a change ID.
const LAST_CHANGE_SUFFIX_PREFIX: &str = ";drc:";

/// `kInvalidLastChange`: the value of `GetLastChange()` for local builds.
pub const INVALID_LAST_CHANGE: &str =
    "0000000000000000000000000000000000000000-0000000000000000000000000000000000000000";

/// `kMaxUncompressedLogCount` of `PolicyLogger`.
pub const MAX_UNCOMPRESSED_LOG_COUNT: usize = 100;
/// `kMaxCompressedLogCount` of `PolicyLogger`.
pub const MAX_COMPRESSED_LOG_COUNT: usize = 2000;

/// `kNoVerboseLog` of `LogHelper`.
pub const NO_VERBOSE_LOG: i32 = -1;

/// `LOGGING_INFO`, `LOGGING_WARNING`, `LOGGING_ERROR` and `LOGGING_VERBOSE` of
/// base/logging.h.
pub const LOGGING_INFO: i32 = 0;
pub const LOGGING_WARNING: i32 = 1;
pub const LOGGING_ERROR: i32 = 2;
pub const LOGGING_VERBOSE: i32 = -1;

/// `POLICY_AUTH` and the other source macros of policy_logger.h.
pub const POLICY_AUTH: Source = Source::Authentication;
pub const POLICY_PROCESSING: Source = Source::PolicyProcessing;
pub const CBCM_ENROLLMENT: Source = Source::CbcmEnrollment;
pub const POLICY_FETCHING: Source = Source::PolicyFetching;
pub const PLATFORM_POLICY: Source = Source::PlatformPolicy;
pub const REMOTE_COMMANDS: Source = Source::RemoteCommands;
pub const DEVICE_TRUST: Source = Source::DeviceTrust;
pub const OIDC_ENROLLMENT: Source = Source::OidcEnrollment;
pub const EXTENSIBLE_SSO: Source = Source::ExtensibleSso;
pub const REPORTING: Source = Source::Reporting;
pub const ENTERPRISE_PROXY: Source = Source::EnterpriseProxy;

/// `PolicyLogger::Log::Severity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Severity {
    Info = 0,
    Warning = 1,
    Error = 2,
    Verbose = 3,
}

impl Severity {
    /// `kMaxValue`.
    pub const MAX_VALUE: Severity = Severity::Verbose;

    /// The severity with this value, if there is one.
    pub fn from_u8(value: u8) -> Option<Severity> {
        match value {
            0 => Some(Severity::Info),
            1 => Some(Severity::Warning),
            2 => Some(Severity::Error),
            3 => Some(Severity::Verbose),
            _ => None,
        }
    }
}

/// `PolicyLogger::Log::Source`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Source {
    PolicyProcessing = 0,
    CbcmEnrollment = 1,
    PolicyFetching = 2,
    PlatformPolicy = 3,
    Authentication = 4,
    RemoteCommands = 5,
    DeviceTrust = 6,
    OidcEnrollment = 7,
    ExtensibleSso = 8,
    Reporting = 9,
    EnterpriseProxy = 10,
}

impl Source {
    /// `kMaxValue`.
    pub const MAX_VALUE: Source = Source::EnterpriseProxy;

    /// The source with this value, if there is one.
    pub fn from_u8(value: u8) -> Option<Source> {
        match value {
            0 => Some(Source::PolicyProcessing),
            1 => Some(Source::CbcmEnrollment),
            2 => Some(Source::PolicyFetching),
            3 => Some(Source::PlatformPolicy),
            4 => Some(Source::Authentication),
            5 => Some(Source::RemoteCommands),
            6 => Some(Source::DeviceTrust),
            7 => Some(Source::OidcEnrollment),
            8 => Some(Source::ExtensibleSso),
            9 => Some(Source::Reporting),
            10 => Some(Source::EnterpriseProxy),
            _ => None,
        }
    }
}

/// `GetLogSourceValue()`: the name of a source, as the UI shows it.
pub fn get_log_source_value(log_source: Source) -> &'static str {
    match log_source {
        Source::PolicyProcessing => "Policy Processing",
        Source::CbcmEnrollment => "CBCM Enrollment",
        Source::PlatformPolicy => "Platform Policy",
        Source::PolicyFetching => "Policy Fetching",
        Source::Authentication => "Authentication",
        Source::RemoteCommands => "Remote Commands",
        Source::DeviceTrust => "Device Trust",
        Source::OidcEnrollment => "OIDC Enrollment",
        Source::ExtensibleSso => "Extensible SSO",
        Source::Reporting => "Reporting",
        Source::EnterpriseProxy => "Enterprise Proxy",
    }
}

/// `GetLogSeverity()`: the name of a severity.
pub fn get_log_severity(log_severity: Severity) -> &'static str {
    match log_severity {
        Severity::Info => "INFO",
        Severity::Warning => "WARNING",
        Severity::Error => "ERROR",
        Severity::Verbose => "VERBOSE",
    }
}

/// `GetLogSeverityInt()`: the level that the logging system takes for a
/// severity. Used by [`LogHelper::output_severity`].
pub fn get_log_severity_int(log_severity: Severity) -> i32 {
    match log_severity {
        Severity::Info => LOGGING_INFO,
        Severity::Warning => LOGGING_WARNING,
        Severity::Error => LOGGING_ERROR,
        Severity::Verbose => LOGGING_VERBOSE,
    }
}

/// `StripParentPrefix()`: removes the `../../` (or `..\..\`) that the build
/// directory adds to `__FILE__`. Removes at most six bytes.
pub fn strip_parent_prefix(file: &str) -> &str {
    if file.starts_with('.') {
        file.get(6.min(file.len())..).unwrap_or(file)
    } else {
        file
    }
}

/// `GetLineURL()`: the Chromium Code Search URL of a line, with the change ID
/// when `last_change` is not the value of local builds.
pub fn get_line_url(file: &str, line: i32, last_change: &str) -> String {
    let mut url = format!(
        "{}{}{}{}",
        CHROMIUM_CS_URL_PREFIX,
        strip_parent_prefix(file),
        ";l=",
        line
    );
    if last_change != INVALID_LAST_CHANGE {
        // The part before the '-' is the commit hash. Without a '-' it is all of
        // `last_change`, as in `std::string::substr(0, npos)`.
        let hash = last_change
            .find('-')
            .map_or(last_change, |pos| &last_change[..pos]);
        url.push_str(LAST_CHANGE_SUFFIX_PREFIX);
        url.push_str(hash);
    }
    url
}

/// `GetFileBasename()`: the part after the last `/` or `\`.
pub fn get_file_basename(file: &str) -> &str {
    match file.rfind(['/', '\\']) {
        Some(pos) => file.get(pos + 1..).unwrap_or(file),
        None => file,
    }
}

/// `GetFileAndLine()`: the base name of the file, and the line.
pub fn get_file_and_line(file: &str, line: i32) -> String {
    format!("{}:{}", get_file_basename(file), line)
}

/// Splits Unix seconds into (year, month, day, hour, minute, second), in UTC.
fn civil_from_unix_seconds(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    // Howard Hinnant's `civil_from_days`, for days since 1970-01-01.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (
        year,
        month,
        day,
        (secs_of_day / 3600) as u32,
        (secs_of_day % 3600 / 60) as u32,
        (secs_of_day % 60) as u32,
    )
}

/// `GetTimestampString()`: "YYYY-MM-DD hh:mm:ss AM", in UTC here.
pub fn get_timestamp_string(timestamp: Time) -> String {
    let (year, month, day, hour, minute, second) = civil_from_unix_seconds(timestamp.to_time_t());
    let hour12 = if hour % 12 == 0 { 12 } else { hour % 12 };
    let ampm = if hour >= 12 { "PM" } else { "AM" };
    format!("{year}-{month:02}-{day:02} {hour12:02}:{minute:02}:{second:02} {ampm}")
}

/// The current time, with a precision of one second. The C++ `Time::Now()` keeps
/// microseconds.
fn now() -> Time {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    Time::from_time_t(i64::try_from(secs).unwrap_or(i64::MAX))
}

/// `IsPolicyLoggingEnabled()` on Linux, where it is always true.
pub fn is_policy_logging_enabled() -> bool {
    true
}

/// The ChromeOS side of `IsPolicyLoggingEnabled()`: policy logging is off on the
/// stable channel. The caller passes the channel, from `ash::GetChannel()`.
pub fn is_policy_logging_enabled_on_chromeos(channel: Channel) -> bool {
    // All choices are explicit, so that a new channel is handled here.
    match channel {
        Channel::Stable => false,
        Channel::Beta | Channel::Dev | Channel::Canary | Channel::Unknown => true,
    }
}

/// `PolicyLogger::Log`: one line of the policy log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Log {
    log_severity: Severity,
    log_source: Source,
    message: String,
    file: String,
    line: i32,
    timestamp: Time,
}

impl Log {
    /// The constructor, with the timestamp given.
    pub fn new(
        log_severity: Severity,
        log_source: Source,
        message: String,
        file: &str,
        line: i32,
        timestamp: Time,
    ) -> Self {
        Log {
            log_severity,
            log_source,
            message,
            file: file.to_string(),
            line,
            timestamp,
        }
    }

    /// The constructor with the current time as the timestamp.
    pub fn now(
        log_severity: Severity,
        log_source: Source,
        message: String,
        file: &str,
        line: i32,
    ) -> Self {
        Log::new(log_severity, log_source, message, file, line, now())
    }

    pub fn log_severity(&self) -> Severity {
        self.log_severity
    }

    pub fn log_source(&self) -> Source {
        self.log_source
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn file(&self) -> &str {
        &self.file
    }

    pub fn line(&self) -> i32 {
        self.line
    }

    pub fn timestamp(&self) -> Time {
        self.timestamp
    }

    /// `GetAsDict()`. `last_change` is `version_info::GetLastChange()`.
    pub fn get_as_dict(&self, last_change: &str) -> Dict {
        let mut dict = Dict::new();
        dict.insert("message".to_string(), Value::String(self.message.clone()));
        dict.insert(
            "logSeverity".to_string(),
            Value::String(get_log_severity(self.log_severity).to_string()),
        );
        dict.insert(
            "logSource".to_string(),
            Value::String(get_log_source_value(self.log_source).to_string()),
        );
        dict.insert(
            "fileAndLine".to_string(),
            Value::String(get_file_and_line(&self.file, self.line)),
        );
        dict.insert(
            "location".to_string(),
            Value::String(get_line_url(&self.file, self.line, last_change)),
        );
        dict.insert(
            "timestamp".to_string(),
            Value::String(get_timestamp_string(self.timestamp)),
        );
        dict
    }

    /// `GetAsMojoLog()`. `last_change` is `version_info::GetLastChange()`.
    pub fn get_as_mojo_log(&self, last_change: &str) -> MojoLog {
        MojoLog {
            message: self.message.clone(),
            log_severity: get_log_severity(self.log_severity).to_string(),
            log_source: get_log_source_value(self.log_source).to_string(),
            file_and_line: get_file_and_line(&self.file, self.line),
            location: get_line_url(&self.file, self.line, last_change),
            timestamp: get_timestamp_string(self.timestamp),
        }
    }
}

/// The type of a `LogHelper`: `LOG_POLICY`, `DLOG_POLICY` or `VLOG_POLICY`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogType {
    Log,
    DLog,
    VLog,
}

/// `PolicyLogger::LogHelper`: collects a message with `stream()`, and adds it to
/// the logger when it is dropped. Use the macros `log_policy!`,
/// `dlog_policy!`, `vlog_policy!` and `dvlog_policy!`.
#[derive(Debug)]
pub struct LogHelper {
    log_type: LogType,
    log_severity: Severity,
    log_verbosity: i32,
    log_source: Source,
    message: String,
    file: &'static str,
    line: i32,
}

impl LogHelper {
    /// The constructor. `file` and `line` are the `__FILE__` and `__LINE__` of
    /// the call.
    pub fn new(
        log_type: LogType,
        log_severity: Severity,
        log_verbosity: i32,
        log_source: Source,
        file: &'static str,
        line: i32,
    ) -> Self {
        LogHelper {
            log_type,
            log_severity,
            log_verbosity,
            log_source,
            message: String::new(),
            file,
            line,
        }
    }

    /// The C++ `operator<<`: appends `message` to the text.
    pub fn stream<T: Display>(mut self, message: T) -> Self {
        use std::fmt::Write;
        let _ = write!(self.message, "{message}");
        self
    }

    /// What the C++ `StreamLog()` passes to the logging system: `None` if it
    /// writes nothing, otherwise the level. A verbose line has the negated
    /// verbosity as its level.
    pub fn output_severity(&self) -> Option<i32> {
        // A `DLOG` is written only in builds with `DCHECK`s on.
        if self.log_type == LogType::DLog && !cfg!(debug_assertions) {
            return None;
        }
        if self.log_verbosity != NO_VERBOSE_LOG {
            return Some(-self.log_verbosity);
        }
        Some(get_log_severity_int(self.log_severity))
    }

    /// `StreamLog()`: writes the message to standard error, as the logging
    /// system does. The logging system's own settings are not ported: a verbose
    /// line is written only at the default verbosity level, 0.
    pub fn stream_log(&self) {
        let Some(level) = self.output_severity() else {
            return;
        };
        if level < 0 && self.log_verbosity > 0 {
            return;
        }
        eprintln!(
            "[{level}] {}:{}] {}",
            get_file_basename(self.file),
            self.line,
            self.message
        );
    }
}

impl Drop for LogHelper {
    fn drop(&mut self) {
        if is_policy_logging_enabled() {
            // The logger is thread-local. Once the thread has torn it down, the
            // log is not kept, and the message is still written below.
            if let Ok(logger) = INSTANCE.try_with(Rc::clone) {
                logger.add_log(Log::now(
                    self.log_severity,
                    self.log_source,
                    self.message.clone(),
                    self.file,
                    self.line,
                ));
            }
        }
        self.stream_log();
    }
}

/// `LOG_POLICY(severity, source)`, with `INFO`, `WARNING` or `ERROR`.
#[macro_export]
macro_rules! log_policy {
    (INFO, $source:expr) => {
        $crate::policy_logger::LogHelper::new(
            $crate::policy_logger::LogType::Log,
            $crate::policy_logger::Severity::Info,
            $crate::policy_logger::NO_VERBOSE_LOG,
            $source,
            file!(),
            line!() as i32,
        )
    };
    (WARNING, $source:expr) => {
        $crate::policy_logger::LogHelper::new(
            $crate::policy_logger::LogType::Log,
            $crate::policy_logger::Severity::Warning,
            $crate::policy_logger::NO_VERBOSE_LOG,
            $source,
            file!(),
            line!() as i32,
        )
    };
    (ERROR, $source:expr) => {
        $crate::policy_logger::LogHelper::new(
            $crate::policy_logger::LogType::Log,
            $crate::policy_logger::Severity::Error,
            $crate::policy_logger::NO_VERBOSE_LOG,
            $source,
            file!(),
            line!() as i32,
        )
    };
}

/// `DLOG_POLICY(severity, source)`, with `INFO`, `WARNING` or `ERROR`.
#[macro_export]
macro_rules! dlog_policy {
    (INFO, $source:expr) => {
        $crate::policy_logger::LogHelper::new(
            $crate::policy_logger::LogType::DLog,
            $crate::policy_logger::Severity::Info,
            $crate::policy_logger::NO_VERBOSE_LOG,
            $source,
            file!(),
            line!() as i32,
        )
    };
    (WARNING, $source:expr) => {
        $crate::policy_logger::LogHelper::new(
            $crate::policy_logger::LogType::DLog,
            $crate::policy_logger::Severity::Warning,
            $crate::policy_logger::NO_VERBOSE_LOG,
            $source,
            file!(),
            line!() as i32,
        )
    };
    (ERROR, $source:expr) => {
        $crate::policy_logger::LogHelper::new(
            $crate::policy_logger::LogType::DLog,
            $crate::policy_logger::Severity::Error,
            $crate::policy_logger::NO_VERBOSE_LOG,
            $source,
            file!(),
            line!() as i32,
        )
    };
}

/// `VLOG_POLICY(verbosity, source)`.
#[macro_export]
macro_rules! vlog_policy {
    ($verbosity:expr, $source:expr) => {
        $crate::policy_logger::LogHelper::new(
            $crate::policy_logger::LogType::VLog,
            $crate::policy_logger::Severity::Verbose,
            $verbosity,
            $source,
            file!(),
            line!() as i32,
        )
    };
}

/// `DVLOG_POLICY(verbosity, source)`.
#[macro_export]
macro_rules! dvlog_policy {
    ($verbosity:expr, $source:expr) => {
        $crate::policy_logger::LogHelper::new(
            $crate::policy_logger::LogType::DLog,
            $crate::policy_logger::Severity::Verbose,
            $verbosity,
            $source,
            file!(),
            line!() as i32,
        )
    };
}

/// The gzip functions that the compressed logs use. gzip is not in any crate.
pub trait Gzip {
    /// `GzipCompress()`. `None` if compression fails.
    fn compress(&self, data: &[u8]) -> Option<Vec<u8>>;
    /// `GzipUncompress()`. `None` if the data is not valid gzip.
    fn uncompress(&self, data: &[u8]) -> Option<Vec<u8>>;
}

// The compression settings. Set once by `enable_log_compression()`.
struct Compression {
    task_runner: TaskQueue,
}

/// `PolicyLogger`: keeps the policy log lines, and compresses the older ones
/// when a compression task runner is set.
pub struct PolicyLogger {
    weak_self: Weak<PolicyLogger>,
    logs: RefCell<VecDeque<Log>>,
    compression: RefCell<Option<Compression>>,
    gzip: RefCell<Option<Rc<dyn Gzip>>>,
    compressed_buffer: RefCell<Vec<u8>>,
    compressed_buffer_size: Cell<usize>,
    compressed_log_count: Cell<usize>,
    last_change: RefCell<String>,
    histograms: Histograms,
}

thread_local! {
    // `GetInstance()`: one logger per thread.
    static INSTANCE: Rc<PolicyLogger> = PolicyLogger::new();
}

/// `PolicyLogger::GetInstance()`.
pub fn get_instance() -> Rc<PolicyLogger> {
    INSTANCE.with(Rc::clone)
}

impl PolicyLogger {
    /// Creates a logger. It is shared through the `Rc`, which the compression
    /// tasks hold weakly.
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|weak| PolicyLogger {
            weak_self: weak.clone(),
            logs: RefCell::new(VecDeque::new()),
            compression: RefCell::new(None),
            gzip: RefCell::new(None),
            compressed_buffer: RefCell::new(Vec::new()),
            compressed_buffer_size: Cell::new(0),
            compressed_log_count: Cell::new(0),
            last_change: RefCell::new(INVALID_LAST_CHANGE.to_string()),
            histograms: Histograms::default(),
        })
    }

    /// The histograms that this logger records to.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    /// Sets the value of `version_info::GetLastChange()` for the locations.
    pub fn set_last_change(&self, last_change: &str) {
        *self.last_change.borrow_mut() = last_change.to_string();
    }

    /// `EnableLogCompression()`: from now on, logs beyond the in-memory limit are
    /// compressed with `task_runner`, using `gzip`. Only the first call has an
    /// effect.
    pub fn enable_log_compression(&self, task_runner: TaskQueue, gzip: Rc<dyn Gzip>) {
        if self.compression.borrow().is_some() {
            return;
        }
        *self.gzip.borrow_mut() = Some(gzip);
        *self.compression.borrow_mut() = Some(Compression { task_runner });
    }

    /// `GetAsList()`: calls `callback` with the logs as dictionaries, oldest
    /// first.
    pub fn get_as_list(&self, callback: impl FnOnce(List) + 'static) {
        let last_change = self.last_change.borrow().clone();
        self.get_logs(move |logs| {
            let list: List = logs
                .iter()
                .map(|log| Value::Dict(log.get_as_dict(&last_change)))
                .collect();
            callback(list);
        });
    }

    /// `GetAsMojoList()`: calls `callback` with the logs as Mojo values.
    pub fn get_as_mojo_list(&self, callback: impl FnOnce(Vec<MojoLog>) + 'static) {
        let last_change = self.last_change.borrow().clone();
        self.get_logs(move |logs| {
            let list: Vec<MojoLog> = logs
                .iter()
                .map(|log| log.get_as_mojo_log(&last_change))
                .collect();
            callback(list);
        });
    }

    /// `RecordPerformanceMetrics()`.
    pub fn record_performance_metrics(&self) {
        let mut memory_usage: usize = 0;
        let log_count;
        {
            let logs = self.logs.borrow();
            for log in logs.iter() {
                memory_usage += std::mem::size_of::<Log>() + log.message.len() + log.file.len();
            }
            log_count = logs.len();
        }
        let record = |name: &str, sample: usize| {
            self.histograms
                .record(name, i64::try_from(sample).unwrap_or(i64::MAX));
        };
        record(
            "Enterprise.PolicyLogger.MemoryUsage.Uncompressed",
            memory_usage,
        );
        record("Enterprise.PolicyLogger.LogCount.Uncompressed", log_count);
        record(
            "Enterprise.PolicyLogger.MemoryUsage.Compressed",
            self.compressed_buffer_size.get(),
        );
        record(
            "Enterprise.PolicyLogger.LogCount.Compressed",
            self.compressed_log_count.get(),
        );
    }

    /// `ResetLoggerForTesting()`: forgets all logs and stops compression.
    pub fn reset_logger_for_testing(&self) {
        self.logs.borrow_mut().clear();
        self.compressed_buffer.borrow_mut().clear();
        self.compressed_buffer_size.set(0);
        self.compressed_log_count.set(0);
        *self.compression.borrow_mut() = None;
    }

    // `AddLog()`.
    fn add_log(&self, new_log: Log) {
        let mut logs = self.logs.borrow_mut();
        logs.push_back(new_log);
        let compression = self.compression.borrow();
        if let Some(compression) = compression.as_ref() {
            if logs.len() >= MAX_UNCOMPRESSED_LOG_COUNT {
                let logs_to_flush: Vec<Log> = logs.drain(..).collect();
                let weak = self.weak_self.clone();
                compression.task_runner.post(move || {
                    if let Some(logger) = weak.upgrade() {
                        logger.compress_and_append_logs(logs_to_flush);
                    }
                });
            }
        } else if logs.len() > MAX_UNCOMPRESSED_LOG_COUNT {
            logs.pop_front();
        }
    }

    // `GetLogs()`: the compressed logs first, then the logs in memory. With
    // compression, the read is a task on the compression task runner, after the
    // compression tasks that were already posted. The C++ reply runs on the
    // sequence that asked; here the callback runs when that task runs.
    fn get_logs(&self, callback: impl FnOnce(Vec<Log>) + 'static) {
        let in_memory_logs: Vec<Log> = self.logs.borrow().iter().cloned().collect();
        let task_runner = self
            .compression
            .borrow()
            .as_ref()
            .map(|compression| compression.task_runner.clone());
        match task_runner {
            Some(task_runner) => {
                let weak = self.weak_self.clone();
                task_runner.post(move || {
                    let mut logs = weak
                        .upgrade()
                        .map(|logger| logger.decompress_and_read_logs())
                        .unwrap_or_default();
                    logs.extend(in_memory_logs);
                    callback(logs);
                });
            }
            None => callback(in_memory_logs),
        }
    }

    // `CompressAndAppendLogs()`.
    fn compress_and_append_logs(&self, logs: Vec<Log>) {
        if logs.is_empty() {
            return;
        }
        let Some(gzip) = self.gzip.borrow().clone() else {
            return;
        };
        let mut all_logs = self.decompress_and_read_logs();
        all_logs.extend(logs);
        if all_logs.len() > MAX_COMPRESSED_LOG_COUNT {
            let excess = all_logs.len() - MAX_COMPRESSED_LOG_COUNT;
            all_logs.drain(..excess);
        }
        let timer = Instant::now();
        let mut uncompressed_buffer = Vec::new();
        for log in &all_logs {
            serialize_log(log, &mut uncompressed_buffer);
        }
        let Some(new_compressed_buffer) = gzip.compress(&uncompressed_buffer) else {
            return;
        };
        self.histograms.record(
            "Enterprise.PolicyLogger.CompressionTime",
            i64::try_from(timer.elapsed().as_micros()).unwrap_or(i64::MAX),
        );
        self.compressed_buffer_size.set(new_compressed_buffer.len());
        self.compressed_log_count.set(all_logs.len());
        *self.compressed_buffer.borrow_mut() = new_compressed_buffer;
    }

    // `DecompressAndReadLogs()`.
    fn decompress_and_read_logs(&self) -> Vec<Log> {
        let mut logs = Vec::new();
        if self.compressed_buffer.borrow().is_empty() {
            return logs;
        }
        let Some(gzip) = self.gzip.borrow().clone() else {
            return logs;
        };
        let timer = Instant::now();
        let uncompressed_buffer = {
            let compressed = self.compressed_buffer.borrow();
            match gzip.uncompress(&compressed) {
                Some(buffer) => buffer,
                None => return logs,
            }
        };
        let mut reader = Reader::new(&uncompressed_buffer);
        while let Some(log) = deserialize_log(&mut reader) {
            logs.push(log);
        }
        self.histograms.record(
            "Enterprise.PolicyLogger.DecompressionTime",
            i64::try_from(timer.elapsed().as_micros()).unwrap_or(i64::MAX),
        );
        logs
    }
}

// `WriteU8()`.
fn write_u8(value: u8, buffer: &mut Vec<u8>) {
    buffer.push(value);
}

// `WriteU32()`: in native byte order, as the C++ does.
fn write_u32(value: u32, buffer: &mut Vec<u8>) {
    buffer.extend_from_slice(&value.to_ne_bytes());
}

// `WriteString()`: a native `u32` length, then the bytes.
fn write_string(text: &str, buffer: &mut Vec<u8>) {
    write_u32(u32::try_from(text.len()).unwrap_or(u32::MAX), buffer);
    buffer.extend_from_slice(text.as_bytes());
}

// `ReadString()`: a native `u32` length, then that many bytes. Returns `None`
// if the input is too short. The length does not set any allocation.
fn read_string<'a>(reader: &mut Reader<'a>) -> Option<&'a str> {
    let size = read_u32_ne(reader)?;
    let bytes = reader.read(usize::try_from(size).ok()?)?;
    std::str::from_utf8(bytes).ok()
}

fn read_u32_ne(reader: &mut Reader<'_>) -> Option<u32> {
    let bytes: [u8; 4] = reader.array()?;
    Some(u32::from_ne_bytes(bytes))
}

// `SerializeLog()`.
fn serialize_log(log: &Log, buffer: &mut Vec<u8>) {
    write_u8(log.log_severity as u8, buffer);
    write_u8(log.log_source as u8, buffer);
    // The timestamp is unsigned, so it lasts until February 2106.
    let timestamp_secs = u32::try_from(log.timestamp.to_time_t().max(0)).unwrap_or(u32::MAX);
    write_u32(timestamp_secs, buffer);
    // A line from `__LINE__` is never negative; a negative one is written as 0.
    write_u32(u32::try_from(log.line).unwrap_or(0), buffer);
    write_string(&log.file, buffer);
    write_string(&log.message, buffer);
}

// `DeserializeLog()`. Returns `None` at the end of the input, or if a record
// is not valid.
fn deserialize_log(reader: &mut Reader<'_>) -> Option<Log> {
    let severity_val = reader.u8()?;
    let source_val = reader.u8()?;
    let timestamp_sec = read_u32_ne(reader)?;
    let line_val = read_u32_ne(reader)?;
    let file = read_string(reader)?;
    let message = read_string(reader)?;
    let severity = Severity::from_u8(severity_val)?;
    let source = Source::from_u8(source_val)?;
    let line = i32::try_from(line_val).ok()?;
    Some(Log::new(
        severity,
        source,
        message.to_string(),
        file,
        line,
        Time::from_time_t(i64::from(timestamp_sec)),
    ))
}

#[cfg(test)]
mod tests;
