// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/growth/campaigns_logger.h` and `.cc`.
//!
//! The C++ logger is a process-wide singleton. Here the singleton is a
//! per-thread weak reference: [`CampaignsLogger::new`] returns the owning `Rc`,
//! and [`CampaignsLogger::get`] returns another `Rc` to the same logger while
//! the owner is alive. The C++ `g_instance` check is the same as the check that
//! no logger is alive yet in this thread.
//!
//! `LOG(ERROR)`, `SYSLOG(INFO)` and `VLOG(2)` are written by the [`LogSink`]
//! that the logger was created with, since the logging system is not in this
//! crate.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt;
use std::rc::{Rc, Weak};

use ash_constants_s1::ash_features::is_growth_internals_enabled;
use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, Time};

/// `growth::kMaxLogs`: the number of log lines kept in memory.
const MAX_LOGS: usize = 1000;

/// Returns the [`Location`] of the place where the macro is used, as
/// `FROM_HERE` does. The function name is the name of the function that
/// contains the macro call.
#[macro_export]
macro_rules! from_here {
    () => {{
        fn __from_here_fn() {}
        fn __from_here_name<T>(_: T) -> &'static str {
            ::std::any::type_name::<T>()
        }
        $crate::campaigns_logger::Location::new(__from_here_name(__from_here_fn), file!(), line!())
    }};
}

/// `CAMPAIGNS_LOG(level) << message`. The message is formatted with `format!`
/// arguments and written to the logger when the statement ends.
#[macro_export]
macro_rules! campaigns_log {
    ($level:ident, $($arg:tt)*) => {{
        let mut message = $crate::campaigns_logger::LogMessage::new(
            $crate::campaigns_logger::LogLevel::$level,
            $crate::from_here!(),
        );
        ::std::fmt::Write::write_fmt(message.stream(), format_args!($($arg)*))
            .expect("writing to a String does not fail");
    }};
}

/// `growth::LogLevel`: the detail level of a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LogLevel {
    /// `kERROR`: written with `LOG(ERROR)`.
    Error = 0,
    /// `kSYSLOG`: written with `SYSLOG(INFO)`.
    Syslog = 1,
    /// `kVLOG`: written with `VLOG(2)`.
    Vlog = 2,
    /// `kDEBUG`: kept in memory only.
    Debug = 3,
}

/// `ToString(LogLevel)`.
pub fn log_level_to_string(level: LogLevel) -> &'static str {
    match level {
        LogLevel::Error => "ERROR",
        LogLevel::Syslog => "SYSLOG",
        LogLevel::Vlog => "VLOG",
        LogLevel::Debug => "DEBUG",
    }
}

/// `base::Location`, the place in the source where a message was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    /// The name of the function, as `function_name_`.
    pub function_name: &'static str,
    /// The file name, as `file_name_`.
    pub file_name: &'static str,
    /// The line number, as `line_number_`.
    pub line_number: u32,
}

impl Location {
    /// The constructor.
    pub fn new(function_name: &'static str, file_name: &'static str, line_number: u32) -> Self {
        Self {
            function_name,
            file_name,
            line_number,
        }
    }
}

/// `Location::ToString()`: `function@file:line`.
impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}@{}:{}",
            self.function_name, self.file_name, self.line_number
        )
    }
}

/// The logging system that `LOG`, `SYSLOG` and `VLOG` write to.
pub trait LogSink {
    /// `LOG(ERROR) << message`.
    fn log_error(&self, message: &str);
    /// `SYSLOG(INFO) << message`.
    fn syslog_info(&self, message: &str);
    /// `VLOG(2) << message`. The verbose level check is done by the sink.
    fn vlog_2(&self, message: &str);
}

thread_local! {
    /// `g_instance`: the logger of this thread, while its owner is alive.
    static INSTANCE: RefCell<Weak<RefCell<CampaignsLogger>>> = const { RefCell::new(Weak::new()) };
}

/// `growth::CampaignsLogger`: keeps the last 1000 log lines of this thread.
pub struct CampaignsLogger {
    logs: VecDeque<String>,
    features: FeatureList,
    clock: Rc<dyn Clock>,
    sink: Rc<dyn LogSink>,
}

impl CampaignsLogger {
    /// The constructor. `features` is the feature state that the C++
    /// `ash::features::IsGrowthInternalsEnabled()` reads, `clock` is
    /// `base::Time::Now()`, and `sink` is the logging system.
    ///
    /// # Panics
    ///
    /// Panics if another logger of this thread is alive (the C++
    /// `CHECK_EQ(g_instance, nullptr)`).
    #[must_use]
    pub fn new(
        features: FeatureList,
        clock: Rc<dyn Clock>,
        sink: Rc<dyn LogSink>,
    ) -> Rc<RefCell<Self>> {
        INSTANCE.with(|instance| {
            assert!(
                instance.borrow().upgrade().is_none(),
                "CampaignsLogger already exists"
            );
        });
        let logger = Rc::new(RefCell::new(Self {
            logs: VecDeque::new(),
            features,
            clock,
            sink,
        }));
        INSTANCE.with(|instance| *instance.borrow_mut() = Rc::downgrade(&logger));
        logger
    }

    /// `CampaignsLogger::Get()`: the logger of this thread.
    ///
    /// # Panics
    ///
    /// Panics if there is no logger in this thread (the C++
    /// `CHECK(g_instance)`).
    pub fn get() -> Rc<RefCell<Self>> {
        INSTANCE
            .with(|instance| instance.borrow().upgrade())
            .expect("CampaignsLogger::Get() without a CampaignsLogger")
    }

    /// `GetLogs()`: a copy of the stored lines, oldest first.
    pub fn get_logs(&self) -> Vec<String> {
        self.logs.iter().cloned().collect()
    }

    /// `HasLogForTesting()`.
    pub fn has_log_for_testing(&self) -> bool {
        !self.logs.is_empty()
    }

    /// The feature state of this logger.
    pub fn features_mut(&mut self) -> &mut FeatureList {
        &mut self.features
    }

    /// `Log(level, location, log_string)`, on the logger `logger`.
    ///
    /// The sink is called without a borrow of the logger, so a sink that logs
    /// again does not fail on a borrow that is still held.
    pub fn log(logger: &RefCell<Self>, level: LogLevel, location: &Location, log_string: &str) {
        let (sink, log) = {
            let mut this = logger.borrow_mut();
            if this.logs.len() >= MAX_LOGS {
                this.logs.pop_front();
            }
            (Rc::clone(&this.sink), format!("{location}: {log_string}"))
        };
        send_to_log(sink.as_ref(), level, &log);
        let mut this = logger.borrow_mut();
        if !is_growth_internals_enabled(&this.features) {
            return;
        }
        let line = format!(
            "{}: {}: {}",
            format_time(this.clock.now()),
            log_level_to_string(level),
            log
        );
        this.logs.push_back(line);
    }
}

/// `SendToLog(level, log)`, which is in the anonymous namespace in C++.
fn send_to_log(sink: &dyn LogSink, level: LogLevel, log: &str) {
    match level {
        LogLevel::Error => sink.log_error(log),
        LogLevel::Syslog => sink.syslog_info(log),
        LogLevel::Vlog => sink.vlog_2(log),
        LogLevel::Debug => {}
    }
}

/// `ToString(base::Time)`, which is `operator<<` of `base::Time`:
/// `%04d-%02d-%02d %02d:%02d:%02d.%06lld UTC` in UTC.
pub fn format_time(time: Time) -> String {
    let micros = (time - Time::UNIX_EPOCH).in_micros();
    let seconds = micros.div_euclid(1_000_000);
    let micro_part = micros.rem_euclid(1_000_000);
    let days = seconds.div_euclid(86_400);
    let day_seconds = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:06} UTC",
        year,
        month,
        day,
        day_seconds / 3600,
        (day_seconds % 3600) / 60,
        day_seconds % 60,
        micro_part
    )
}

/// Converts days since 1970-01-01 to a proleptic Gregorian (year, month, day).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

/// `growth::LogMessage`: collects a message, and logs it to the
/// [`CampaignsLogger`] of this thread when it is dropped.
pub struct LogMessage {
    level: LogLevel,
    location: Location,
    stream: String,
}

impl LogMessage {
    /// The constructor.
    pub fn new(level: LogLevel, location: Location) -> Self {
        Self {
            level,
            location,
            stream: String::new(),
        }
    }

    /// `stream()`: where the message is written.
    pub fn stream(&mut self) -> &mut String {
        &mut self.stream
    }
}

impl Drop for LogMessage {
    /// The destructor. Logs the message.
    ///
    /// # Panics
    ///
    /// Panics if there is no logger in this thread, as `Get()` does.
    fn drop(&mut self) {
        let logger = CampaignsLogger::get();
        CampaignsLogger::log(&logger, self.level, &self.location, &self.stream);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    struct RecordingSink(RefCell<Vec<String>>);

    impl LogSink for RecordingSink {
        fn log_error(&self, message: &str) {
            self.0.borrow_mut().push(format!("ERROR {message}"));
        }
        fn syslog_info(&self, message: &str) {
            self.0.borrow_mut().push(format!("SYSLOG {message}"));
        }
        fn vlog_2(&self, message: &str) {
            self.0.borrow_mut().push(format!("VLOG {message}"));
        }
    }

    #[test]
    fn formats_time_in_utc() {
        assert_eq!(
            format_time(Time::UNIX_EPOCH),
            "1970-01-01 00:00:00.000000 UTC"
        );
        let t =
            Time::UNIX_EPOCH + chromium_base::time::TimeDelta::from_micros(1_000_000_000_500_000);
        assert_eq!(format_time(t), "2001-09-09 01:46:40.500000 UTC");
    }

    #[test]
    fn keeps_logs_only_when_growth_internals_is_enabled() {
        let sink = Rc::new(RecordingSink(RefCell::new(Vec::new())));
        let clock = Rc::new(TestClock::default());
        let logger = CampaignsLogger::new(FeatureList::default(), clock, sink.clone());
        let location = Location::new("f", "file.cc", 7);
        CampaignsLogger::log(&logger, LogLevel::Error, &location, "disabled");
        assert!(!logger.borrow().has_log_for_testing());
        assert_eq!(
            sink.0.borrow().last().map(String::as_str),
            Some("ERROR f@file.cc:7: disabled")
        );

        let feature = ash_constants_s1::ash_features::GROWTH_INTERNALS;
        logger
            .borrow_mut()
            .features_mut()
            .set_enabled(&feature, true);
        CampaignsLogger::log(&logger, LogLevel::Debug, &location, "kept");
        let logs = logger.borrow().get_logs();
        assert_eq!(logs.len(), 1);
        assert!(logs[0].ends_with(": DEBUG: f@file.cc:7: kept"));
        assert!(!sink.0.borrow().iter().any(|line| line.contains("kept")));
    }

    #[test]
    fn log_message_writes_on_drop() {
        let sink = Rc::new(RecordingSink(RefCell::new(Vec::new())));
        let clock = Rc::new(TestClock::default());
        let logger = CampaignsLogger::new(FeatureList::default(), clock, sink.clone());
        {
            let mut message = LogMessage::new(LogLevel::Syslog, from_here!());
            message.stream().push_str("hello");
        }
        assert!(sink.0.borrow()[0].starts_with("SYSLOG "));
        assert!(sink.0.borrow()[0].ends_with(": hello"));
        assert!(!logger.borrow().has_log_for_testing());
    }

    /// A sink that logs once more, from inside the first call.
    struct ReentrantSink {
        logger: RefCell<Weak<RefCell<CampaignsLogger>>>,
        lines: RefCell<Vec<String>>,
    }

    impl LogSink for ReentrantSink {
        fn log_error(&self, message: &str) {
            self.lines.borrow_mut().push(format!("ERROR {message}"));
            if self.lines.borrow().len() == 1 {
                let logger = self.logger.borrow().upgrade();
                if let Some(logger) = logger {
                    let location = Location::new("g", "g.cc", 1);
                    CampaignsLogger::log(&logger, LogLevel::Error, &location, "inner");
                }
            }
        }
        fn syslog_info(&self, _message: &str) {}
        fn vlog_2(&self, _message: &str) {}
    }

    #[test]
    fn sink_may_log_again() {
        let sink = Rc::new(ReentrantSink {
            logger: RefCell::new(Weak::new()),
            lines: RefCell::new(Vec::new()),
        });
        let logger = CampaignsLogger::new(
            FeatureList::default(),
            Rc::new(TestClock::default()),
            sink.clone(),
        );
        *sink.logger.borrow_mut() = Rc::downgrade(&logger);
        let location = Location::new("f", "file.cc", 7);
        CampaignsLogger::log(&logger, LogLevel::Error, &location, "outer");
        let lines = sink.lines.borrow();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("outer"));
        assert!(lines[1].ends_with("inner"));
    }
}
