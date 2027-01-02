// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/device_event_log/device_event_log_impl.{h,cc}`: the
//! log that the device event macros write to. It keeps the most recent
//! entries, merges repeated entries into one with a count, removes the oldest
//! non-error entries first when full, and formats the entries as text or JSON.
//!
//! The C++ class posts to its task runner when it is called from another
//! thread. A [`DeviceEventLogImpl`] here is not `Send`, and the global log
//! calls it only from its own thread, so nothing is posted.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::process;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, List, Value};
use components_lens_s1::device_event_log::{DeviceEventLogBackend, LogLevel, LogType, StringOrder};
use google_apis_common_s1::time_util::{explode, Exploded, LocalTimeZone, UtcLocalTimeZone};

/// `LogLevel` names in the JSON output, indexed by the level.
const LOG_LEVEL_JSON_NAMES: [&str; 4] = ["Error", "User", "Event", "Debug"];

/// `LogLevel` names in the text output, indexed by the level.
const LOG_LEVEL_TEXT_NAMES: [&str; 4] = ["ERROR", "USER", "EVENT", "DEBUG"];

/// The names of the log types, as `GetLogTypeString()` gives them, in the
/// order of the enum. `LOG_TYPE_UNKNOWN` has no name.
const LOG_TYPE_NAMES: [(LogType, &str); 15] = [
    (LogType::Network, "Network"),
    (LogType::Power, "Power"),
    (LogType::Login, "Login"),
    (LogType::Bluetooth, "Bluetooth"),
    (LogType::Usb, "USB"),
    (LogType::Hid, "HID"),
    (LogType::Memory, "Memory"),
    (LogType::Printer, "Printer"),
    (LogType::Fido, "FIDO"),
    (LogType::Serial, "Serial"),
    (LogType::Camera, "Camera"),
    (LogType::Geolocation, "Geolocation"),
    (LogType::Extensions, "Extensions"),
    (LogType::Display, "Display"),
    (LogType::Firmware, "Firmware"),
];

/// `LOG_TYPE_UNKNOWN`: it is not a type that a name can select.
const LOG_TYPE_UNKNOWN: LogType = LogType::Unknown;

/// `VLOG_IS_ON(1)`. The process has no `--v` switch in this port, so VLOG(1)
/// output is off until [`set_vlog_on_for_test`] turns it on.
static VLOG_1_ON: AtomicBool = AtomicBool::new(false);

/// `base::Time::LocalExplode` and `base::TimeFormatUnix` use the local zone.
/// The port has no time zone database, so the local zone is UTC.
fn local_zone() -> UtcLocalTimeZone {
    UtcLocalTimeZone
}

/// `ShowTime` in the C++ file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShowTime {
    None,
    TimeWithMs,
    Unix,
}

/// The output format that `GetFormat()` reads from the format string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Format {
    show_time: ShowTime,
    show_file: bool,
    show_type: bool,
    show_level: bool,
    format_json: bool,
}

/// `GetFormat()`: the comma-separated words of the format string. Empty words
/// are skipped, as `base::StringTokenizer` skips them.
fn get_format(format_string: &str) -> Format {
    let mut format = Format {
        show_time: ShowTime::None,
        show_file: false,
        show_type: false,
        show_level: false,
        format_json: false,
    };
    for tok in format_string.split(',').filter(|tok| !tok.is_empty()) {
        match tok {
            "time" => format.show_time = ShowTime::TimeWithMs,
            // POSIX: the Unix form.
            "unixtime" => format.show_time = ShowTime::Unix,
            "file" => format.show_file = true,
            "type" => format.show_type = true,
            "level" => format.show_level = true,
            "json" => format.format_json = true,
            _ => {}
        }
    }
    format
}

/// `GetLogTypeString()`: the name of a log type. `LOG_TYPE_UNKNOWN` has no
/// name, so the result is `None`.
fn get_log_type_string(log_type: LogType) -> Option<&'static str> {
    LOG_TYPE_NAMES
        .iter()
        .find(|(candidate, _)| *candidate == log_type)
        .map(|(_, name)| *name)
}

/// `GetLogTypeFromString()`: the type whose name equals `desc`, ignoring ASCII
/// case. `None` when no name matches.
fn get_log_type_from_string(desc: &str) -> Option<LogType> {
    let desc_lc = desc.to_ascii_lowercase();
    LOG_TYPE_NAMES
        .iter()
        .find(|(_, name)| name.to_ascii_lowercase() == desc_lc)
        .map(|(log_type, _)| *log_type)
}

/// `DateAndTimeWithMicroseconds()`.
fn date_and_time_with_microseconds(time: Time) -> String {
    let zone = local_zone();
    let exploded: Exploded = explode(time, Some(&zone));
    let micros = time.since_origin().in_micros() % 1_000_000;
    format!(
        "{:04}/{:02}/{:02} {:02}:{:02}:{:02}.{:06}",
        exploded.year,
        exploded.month,
        exploded.day_of_month,
        exploded.hour,
        exploded.minute,
        exploded.second,
        micros
    )
}

/// `TimeWithSeconds()`.
fn time_with_seconds(time: Time) -> String {
    let zone = local_zone();
    let exploded = explode(time, Some(&zone));
    format!(
        "{:02}:{:02}:{:02}",
        exploded.hour, exploded.minute, exploded.second
    )
}

/// `TimeWithMillieconds()`.
fn time_with_milliseconds(time: Time) -> String {
    let zone = local_zone();
    let exploded = explode(time, Some(&zone));
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        exploded.hour, exploded.minute, exploded.second, exploded.millisecond
    )
}

/// `base::TimeFormatUnix()` (`base/i18n/time_formatting.cc`), for the local
/// zone: `YYYY-MM-DDTHH:MM:SS.ffffff+HH:MM`.
fn time_format_unix(time: Time) -> String {
    let zone = local_zone();
    let exploded = explode(time, Some(&zone));
    let total_offset = zone.offset_at_utc(time);
    let total_minutes = total_offset.in_minutes();
    let sign = if total_minutes >= 0 { '+' } else { '-' };
    let total_minutes = total_minutes.abs();
    let hours = total_minutes / 60;
    let minutes = total_minutes % 60;
    let micros = time.since_origin().in_micros() % 1_000_000;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:06}{}{:02}:{:02}",
        exploded.year,
        exploded.month,
        exploded.day_of_month,
        exploded.hour,
        exploded.minute,
        exploded.second,
        micros,
        sign,
        hours,
        minutes
    )
}

/// `LogEntry` in the C++ class: one event, with its count of repeats.
#[derive(Clone, Debug, PartialEq)]
pub struct LogEntry {
    /// The base name of the file: the text after the last `/` or `\`.
    pub file: String,
    pub file_line: i32,
    pub log_type: LogType,
    pub log_level: LogLevel,
    /// The event, with the whitespace at both ends removed.
    pub event: String,
    pub time: Time,
    pub count: i32,
}

impl LogEntry {
    /// The constructor: `filedesc` is the path of the source file, and `time`
    /// is the time of the event, which the C++ constructor reads from
    /// `base::Time::Now()`.
    pub fn new(
        filedesc: &str,
        file_line: i32,
        log_type: LogType,
        log_level: LogLevel,
        event: &str,
        time: Time,
    ) -> Self {
        let file = match filedesc.rfind(['/', '\\']) {
            Some(last_slash_pos) => filedesc[last_slash_pos + 1..].to_string(),
            None => filedesc.to_string(),
        };
        Self {
            file,
            file_line,
            log_type,
            log_level,
            event: trim_ascii_whitespace(event).to_string(),
            time,
            count: 1,
        }
    }
}

/// `LogEntryToString()` for the given format. The Unix form uses the process id
/// in the level, as `/var/log/messages` does.
fn log_entry_to_string(log_entry: &LogEntry, format: &Format) -> String {
    let mut line = String::new();
    match format.show_time {
        ShowTime::TimeWithMs => {
            line += &format!("[{}] ", time_with_milliseconds(log_entry.time));
        }
        ShowTime::Unix => {
            line += &format!("{} ", time_format_unix(log_entry.time));
        }
        ShowTime::None => {}
    }
    if format.show_type {
        line += get_log_type_string(log_entry.log_type).unwrap_or("");
        line += ": ";
    }
    if format.show_level {
        line += LOG_LEVEL_TEXT_NAMES[log_entry.log_level as usize];
        if format.show_time == ShowTime::Unix {
            line += &format!(" chrome[{}]", process::id());
        }
        line += ": ";
    }
    if format.show_file {
        line += &format!("{}:{} ", log_entry.file, log_entry.file_line);
    }
    line += &log_entry.event;
    if log_entry.count > 1 {
        line += &format!(" ({})", log_entry.count);
    }
    line
}

/// `LogEntryToDictionary()`.
fn log_entry_to_dictionary(log_entry: &LogEntry) -> Dict {
    let mut entry_dict = Dict::new();
    entry_dict.insert(
        "timestamp".to_string(),
        Value::from(date_and_time_with_microseconds(log_entry.time)),
    );
    entry_dict.insert(
        "timestampshort".to_string(),
        Value::from(time_with_seconds(log_entry.time)),
    );
    entry_dict.insert(
        "level".to_string(),
        Value::from(LOG_LEVEL_JSON_NAMES[log_entry.log_level as usize]),
    );
    entry_dict.insert(
        "type".to_string(),
        Value::from(get_log_type_string(log_entry.log_type).unwrap_or("")),
    );
    entry_dict.insert(
        "file".to_string(),
        Value::from(format!("{}:{} ", log_entry.file, log_entry.file_line)),
    );
    entry_dict.insert("event".to_string(), Value::from(log_entry.event.as_str()));
    entry_dict
}

/// `LogEntryAsJSON()`: the dictionary of the entry, as compact JSON.
fn log_entry_as_json(log_entry: &LogEntry) -> String {
    Value::Dict(log_entry_to_dictionary(log_entry)).to_json()
}

/// `SendLogEntryToVLogOrErrorLog()`. Errors go to the error log, other
/// entries to VLOG(1).
fn send_log_entry_to_vlog_or_error_log(log_entry: &LogEntry) {
    if log_entry.log_level != LogLevel::Error && !VLOG_1_ON.load(Ordering::Relaxed) {
        return;
    }
    let format = Format {
        show_time: ShowTime::TimeWithMs,
        show_file: true,
        show_type: true,
        show_level: log_entry.log_level != LogLevel::Error,
        format_json: false,
    };
    let line = log_entry_to_string(log_entry, &format);
    // LOG(ERROR) and VLOG(1) go to standard error in this port.
    eprintln!("{line}");
}

/// `LogEntryMatches()`: the same event, from the same place, with the same
/// level and type.
fn log_entry_matches(first: &LogEntry, second: &LogEntry) -> bool {
    first.file == second.file
        && first.file_line == second.file_line
        && first.log_level == second.log_level
        && first.log_type == second.log_type
        && first.event == second.event
}

/// `LogEntryMatchesTypes()`.
fn log_entry_matches_types(
    entry: &LogEntry,
    include_types: &[LogType],
    exclude_types: &[LogType],
) -> bool {
    if include_types.is_empty() && exclude_types.is_empty() {
        return true;
    }
    if !include_types.is_empty() && include_types.contains(&entry.log_type) {
        return true;
    }
    if !exclude_types.is_empty() && !exclude_types.contains(&entry.log_type) {
        return true;
    }
    false
}

/// `GetLogTypes()`: the types to include and to exclude, from the words
/// separated by commas. A word that starts with `non-` excludes its type.
/// Unknown names are ignored.
fn get_log_types(types: &str) -> (Vec<LogType>, Vec<LogType>) {
    let mut include_types = Vec::new();
    let mut exclude_types = Vec::new();
    for tok in types.split(',').filter(|tok| !tok.is_empty()) {
        if let Some(rest) = tok.strip_prefix("non-") {
            if let Some(log_type) = get_log_type_from_string(rest) {
                if log_type != LOG_TYPE_UNKNOWN {
                    exclude_types.push(log_type);
                }
            }
        } else if let Some(log_type) = get_log_type_from_string(tok) {
            if log_type != LOG_TYPE_UNKNOWN {
                include_types.push(log_type);
            }
        }
    }
    (include_types, exclude_types)
}

/// `IncreaseLogEntryCount()`: the repeat count goes up, the level keeps the
/// more severe of the two, and the time is now.
fn increase_log_entry_count(new_entry: &LogEntry, cur_entry: &mut LogEntry, now: Time) {
    cur_entry.count = cur_entry.count.saturating_add(1);
    cur_entry.log_level = cur_entry.log_level.min(new_entry.log_level);
    cur_entry.time = now;
}

/// `std::ranges::lower_bound` on the entries, by time, with the same steps as
/// the standard algorithm (so that unsorted times give the same result).
fn lower_bound_by_time(entries: &VecDeque<LogEntry>, value: Time) -> usize {
    let mut first = 0usize;
    let mut count = entries.len();
    while count > 0 {
        let step = count / 2;
        let middle = first + step;
        if entries[middle].time < value {
            first = middle + 1;
            count -= step + 1;
        } else {
            count = step;
        }
    }
    first
}

/// `std::ranges::upper_bound` on the entries, by time.
fn upper_bound_by_time(entries: &VecDeque<LogEntry>, value: Time) -> usize {
    let mut first = 0usize;
    let mut count = entries.len();
    while count > 0 {
        let step = count / 2;
        let middle = first + step;
        if !(value < entries[middle].time) {
            first = middle + 1;
            count -= step + 1;
        } else {
            count = step;
        }
    }
    first
}

/// The clock of the log: `base::Time::Now()`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

static START: OnceLock<Instant> = OnceLock::new();

impl Clock for SystemClock {
    fn now(&self) -> Time {
        let since_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_unix.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        let start = START.get_or_init(Instant::now);
        let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// `DeviceEventLogImpl`: the log of device events.
pub struct DeviceEventLogImpl {
    clock: Rc<dyn Clock>,
    max_entries: usize,
    entries: RefCell<VecDeque<LogEntry>>,
}

impl DeviceEventLogImpl {
    /// The constructor, with the system clock. The C++ constructor takes a
    /// task runner too; see the module documentation.
    pub fn new(max_entries: usize) -> Self {
        Self::with_clock(max_entries, Rc::new(SystemClock))
    }

    /// The constructor with the clock to read the time of the events from.
    pub fn with_clock(max_entries: usize, clock: Rc<dyn Clock>) -> Self {
        Self {
            clock,
            max_entries,
            entries: RefCell::new(VecDeque::new()),
        }
    }

    /// `AddEntry()`: implements `device_event_log::AddEntry`.
    pub fn add_entry(
        &self,
        file: &str,
        file_line: i32,
        log_type: LogType,
        log_level: LogLevel,
        event: &str,
    ) {
        let entry = LogEntry::new(
            file,
            file_line,
            log_type,
            log_level,
            event,
            self.clock.now(),
        );
        self.add_log_entry(entry);
    }

    /// `AddEntryWithTimestampForTesting()`.
    pub fn add_entry_with_timestamp_for_testing(
        &self,
        file: &str,
        file_line: i32,
        log_type: LogType,
        log_level: LogLevel,
        event: &str,
        time: Time,
    ) {
        let entry = LogEntry::new(file, file_line, log_type, log_level, event, time);
        self.add_log_entry(entry);
    }

    /// `AddLogEntry()`. An entry equal to the newest one only raises its count.
    fn add_log_entry(&self, entry: LogEntry) {
        let mut entries = self.entries.borrow_mut();
        if let Some(last) = entries.back_mut() {
            if log_entry_matches(last, &entry) {
                increase_log_entry_count(&entry, last, self.clock.now());
                return;
            }
        }
        if entries.len() >= self.max_entries {
            Self::remove_entry(&mut entries, self.max_entries);
        }
        send_log_entry_to_vlog_or_error_log(&entry);
        entries.push_back(entry);
    }

    /// `RemoveEntry()`: removes the first non-error entry among the oldest
    /// ones, or the oldest entry when more than half of the limit are errors.
    fn remove_entry(entries: &mut VecDeque<LogEntry>, max_entries: usize) {
        let max_error_entries = max_entries / 2;
        debug_assert!(max_error_entries < entries.len());
        let mut error_count = 0usize;
        let mut non_error_index = None;
        for (index, entry) in entries.iter().enumerate() {
            if entry.log_level != LogLevel::Error {
                non_error_index = Some(index);
                break;
            }
            error_count += 1;
            if error_count > max_error_entries {
                break;
            }
        }
        match non_error_index {
            Some(index) => {
                entries.remove(index);
            }
            // Too many error entries: remove the oldest entry.
            None => {
                entries.pop_front();
            }
        }
    }

    /// `GetAsString()`: the entries as text, or as a JSON list when the format
    /// has `json`. `max_events` of 0 means no limit.
    pub fn get_as_string(
        &self,
        order: StringOrder,
        format: &str,
        types: &str,
        max_level: LogLevel,
        max_events: usize,
    ) -> String {
        let format = get_format(format);
        let entries = self.entries.borrow();
        if entries.is_empty() {
            return if format.format_json {
                "[]".to_string()
            } else {
                "No Log Entries.".to_string()
            };
        }

        let (include_types, exclude_types) = get_log_types(types);
        let mut result = String::new();
        let mut log_entries: List = Vec::new();
        let shown = |entry: &LogEntry| {
            log_entry_matches_types(entry, &include_types, &exclude_types)
                && entry.log_level <= max_level
        };
        let output = |entry: &LogEntry, out: &mut String, out_list: &mut List| {
            if format.format_json {
                out_list.push(Value::from(log_entry_as_json(entry)));
            } else {
                *out += &log_entry_to_string(entry, &format);
                *out += "\n";
            }
        };

        match order {
            StringOrder::OldestFirst => {
                let mut offset = 0usize;
                if max_events > 0 && max_events < entries.len() {
                    // Walk backwards, skipping uninteresting entries, to find
                    // the first entry to include.
                    let mut shown_events = 0usize;
                    let mut num_entries = 0usize;
                    for entry in entries.iter().rev() {
                        num_entries += 1;
                        if !shown(entry) {
                            continue;
                        }
                        shown_events += 1;
                        if shown_events >= max_events {
                            break;
                        }
                    }
                    offset = entries.len() - num_entries;
                }
                for entry in entries.iter().skip(offset) {
                    if !shown(entry) {
                        continue;
                    }
                    output(entry, &mut result, &mut log_entries);
                }
            }
            StringOrder::NewestFirst => {
                // The most recent entries first.
                let mut nlines = 0usize;
                for entry in entries.iter().rev() {
                    if !shown(entry) {
                        continue;
                    }
                    output(entry, &mut result, &mut log_entries);
                    if max_events > 0 {
                        nlines += 1;
                        if nlines >= max_events {
                            break;
                        }
                    }
                }
            }
        }

        if format.format_json {
            result = Value::List(log_entries).to_json();
        }
        result
    }

    /// `ClearAll()`.
    pub fn clear_all(&self) {
        self.entries.borrow_mut().clear();
    }

    /// `Clear()`: removes the entries from `begin` up to `end`, found by
    /// binary search on the time. When `end` is before `begin` nothing is
    /// removed.
    pub fn clear(&self, begin: Time, end: Time) {
        let mut entries = self.entries.borrow_mut();
        let first = lower_bound_by_time(&entries, begin);
        let last = upper_bound_by_time(&entries, end);
        if first < last {
            entries.drain(first..last);
        }
    }

    /// `GetCountByLevelForTesting()`.
    pub fn get_count_by_level_for_testing(&self, level: LogLevel) -> i32 {
        let entries = self.entries.borrow();
        let count = entries
            .iter()
            .filter(|entry| entry.log_level == level)
            .count();
        i32::try_from(count).unwrap_or(i32::MAX)
    }

    /// `SendToVLogOrErrorLog()`: logs an event without the device event log.
    pub fn send_to_vlog_or_error_log(
        file: &str,
        file_line: i32,
        log_type: LogType,
        log_level: LogLevel,
        event: &str,
        time: Time,
    ) {
        let entry = LogEntry::new(file, file_line, log_type, log_level, event, time);
        send_log_entry_to_vlog_or_error_log(&entry);
    }

    /// `max_entries()`, for the tests.
    pub fn max_entries(&self) -> usize {
        self.max_entries
    }

    /// `set_max_entries_for_test()`.
    pub fn set_max_entries_for_test(&mut self, entries: usize) {
        self.max_entries = entries;
    }
}

impl DeviceEventLogBackend for DeviceEventLogImpl {
    fn add_entry(&self, file: &str, line: i32, log_type: LogType, level: LogLevel, event: &str) {
        DeviceEventLogImpl::add_entry(self, file, line, log_type, level, event);
    }

    fn get_as_string(
        &self,
        order: StringOrder,
        format: &str,
        types: &str,
        max_level: LogLevel,
        max_events: usize,
    ) -> String {
        DeviceEventLogImpl::get_as_string(self, order, format, types, max_level, max_events)
    }

    fn clear_all(&self) {
        DeviceEventLogImpl::clear_all(self);
    }

    fn clear(&self, begin: Time, end: Time) {
        DeviceEventLogImpl::clear(self, begin, end);
    }

    fn count_by_level_for_testing(&self, level: LogLevel) -> i32 {
        DeviceEventLogImpl::get_count_by_level_for_testing(self, level)
    }
}

/// Turns VLOG(1) output on or off, in place of the `--v` switch.
pub fn set_vlog_on_for_test(on: bool) {
    VLOG_1_ON.store(on, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT_MAX_EVENTS: usize = 100;
    const DEFAULT_LEVEL: LogLevel = LogLevel::Event;
    const DEFAULT_TYPE: LogType = LogType::Network;
    const FILE_NAME: &str = "file";

    /// `SkipTime()`: replaces the time in each line with `[time]`.
    fn skip_time(input: &str) -> String {
        let mut output = String::new();
        for piece in input.split('\n') {
            let line = trim_ascii_whitespace(piece);
            match line.find(']') {
                Some(n) => {
                    output += "[time] ";
                    output += &line[n + 2..];
                    output += "\n";
                }
                None => output += line,
            }
        }
        output
    }

    /// `CountLines()`.
    fn count_lines(input: &str) -> usize {
        input.matches('\n').count()
    }

    fn new_impl(max_entries: usize) -> DeviceEventLogImpl {
        DeviceEventLogImpl::with_clock(
            max_entries,
            Rc::new(chromium_base::time::TestClock::default()),
        )
    }

    /// The fixture of the C++ test: `GetAsString` with the given arguments.
    fn get_as_string(
        impl_: &DeviceEventLogImpl,
        order: StringOrder,
        format: &str,
        types: &str,
        max_level: LogLevel,
        max_events: usize,
    ) -> String {
        impl_.get_as_string(order, format, types, max_level, max_events)
    }

    fn get_log_string(
        impl_: &DeviceEventLogImpl,
        order: StringOrder,
        format: &str,
        max_level: LogLevel,
        max_events: usize,
    ) -> String {
        get_as_string(impl_, order, format, "", max_level, max_events)
    }

    fn get_ordered_string(
        impl_: &DeviceEventLogImpl,
        order: StringOrder,
        max_events: usize,
    ) -> String {
        get_as_string(impl_, order, "file", "", DEFAULT_LEVEL, max_events)
    }

    fn get_log_string_for_type(impl_: &DeviceEventLogImpl, types: &str) -> String {
        get_as_string(
            impl_,
            StringOrder::OldestFirst,
            "type",
            types,
            DEFAULT_LEVEL,
            0,
        )
    }

    fn add_network_entry(
        impl_: &DeviceEventLogImpl,
        file: &str,
        line: i32,
        level: LogLevel,
        event: &str,
    ) {
        impl_.add_entry(file, line, DEFAULT_TYPE, level, event);
    }

    fn add_test_event(impl_: &DeviceEventLogImpl, level: LogLevel, event: &str) {
        add_network_entry(impl_, FILE_NAME, 0, level, event);
    }

    fn add_test_event_with_timestamp(
        impl_: &DeviceEventLogImpl,
        level: LogLevel,
        event: &str,
        time: Time,
    ) {
        impl_.add_entry_with_timestamp_for_testing(FILE_NAME, 0, DEFAULT_TYPE, level, event, time);
    }

    fn add_event_type(impl_: &DeviceEventLogImpl, log_type: LogType, event: &str) {
        impl_.add_entry(FILE_NAME, 0, log_type, DEFAULT_LEVEL, event);
    }

    #[test]
    fn test_network_events() {
        let impl_ = new_impl(DEFAULT_MAX_EVENTS);
        let output_none = get_ordered_string(&impl_, StringOrder::OldestFirst, 0);
        assert_eq!(output_none, "No Log Entries.");

        let level = DEFAULT_LEVEL;
        add_network_entry(&impl_, "file1", 1, level, "event1");
        add_network_entry(&impl_, "file2", 2, level, "event2");
        add_network_entry(&impl_, "file3", 3, level, "event3");
        add_network_entry(&impl_, "file3", 3, level, "event3");

        assert_eq!(
            get_ordered_string(&impl_, StringOrder::OldestFirst, 0),
            "file1:1 event1\nfile2:2 event2\nfile3:3 event3 (2)\n"
        );
        assert_eq!(
            get_ordered_string(&impl_, StringOrder::OldestFirst, 2),
            "file2:2 event2\nfile3:3 event3 (2)\n"
        );
        assert_eq!(
            get_ordered_string(&impl_, StringOrder::NewestFirst, 0),
            "file3:3 event3 (2)\nfile2:2 event2\nfile1:1 event1\n"
        );
        assert_eq!(
            get_ordered_string(&impl_, StringOrder::NewestFirst, 2),
            "file3:3 event3 (2)\nfile2:2 event2\n"
        );
    }

    #[test]
    fn test_max_entries() {
        let impl_ = new_impl(DEFAULT_MAX_EVENTS);
        let max_entries = impl_.max_entries();
        let entries_to_add = max_entries + 3;
        for i in 0..entries_to_add {
            add_test_event(&impl_, LogLevel::Event, &format!("event_{i}"));
        }
        let output = get_ordered_string(&impl_, StringOrder::OldestFirst, 0);
        assert_eq!(count_lines(&output), max_entries);
    }

    #[test]
    fn test_string_format() {
        let impl_ = new_impl(DEFAULT_MAX_EVENTS);
        add_test_event(&impl_, LogLevel::Error, "event0");
        assert_eq!(
            get_log_string(&impl_, StringOrder::OldestFirst, "file", DEFAULT_LEVEL, 1),
            "file:0 event0\n"
        );
        assert_eq!(
            skip_time(&get_log_string(
                &impl_,
                StringOrder::OldestFirst,
                "time",
                DEFAULT_LEVEL,
                1
            )),
            "[time] event0\n"
        );
        assert_eq!(
            get_log_string(&impl_, StringOrder::OldestFirst, "", DEFAULT_LEVEL, 1),
            "event0\n"
        );
        assert_eq!(
            skip_time(&get_log_string(
                &impl_,
                StringOrder::OldestFirst,
                "file,time",
                DEFAULT_LEVEL,
                1
            )),
            "[time] file:0 event0\n"
        );

        add_test_event(&impl_, LogLevel::Debug, "event1");
        add_test_event(&impl_, DEFAULT_LEVEL, "event2");
        assert_eq!(
            get_log_string(
                &impl_,
                StringOrder::OldestFirst,
                "file,type",
                DEFAULT_LEVEL,
                1
            ),
            "Network: file:0 event2\n"
        );
    }

    #[test]
    fn test_time_format() {
        let impl_ = new_impl(DEFAULT_MAX_EVENTS);
        // 2020-01-01 12:34:56 in the UTC local zone.
        let time = Time::from_time_t(1_577_882_096);
        add_test_event_with_timestamp(&impl_, LogLevel::Event, "event0", time);

        assert_eq!(
            get_log_string(&impl_, StringOrder::OldestFirst, "time", DEFAULT_LEVEL, 1),
            "[12:34:56.000] event0\n"
        );
        // External tools expect the "unixtime" format to match the format used
        // in /var/log/messages and other system logs.
        assert_eq!(
            get_log_string(
                &impl_,
                StringOrder::OldestFirst,
                "unixtime",
                DEFAULT_LEVEL,
                1
            ),
            "2020-01-01T12:34:56.000000+00:00 event0\n"
        );
        assert_eq!(time_format_unix(time), "2020-01-01T12:34:56.000000+00:00");
    }

    #[test]
    fn test_log_level() {
        let impl_ = new_impl(DEFAULT_MAX_EVENTS);
        add_test_event(&impl_, LogLevel::Error, "error1");
        add_test_event(&impl_, LogLevel::Error, "error2");
        add_test_event(&impl_, LogLevel::Event, "event3");
        add_test_event(&impl_, LogLevel::Error, "error4");
        add_test_event(&impl_, LogLevel::Event, "event5");
        add_test_event(&impl_, LogLevel::Debug, "debug6");

        let out = get_log_string(&impl_, StringOrder::OldestFirst, "", LogLevel::Error, 0);
        assert_eq!(count_lines(&out), 3);
        let out = get_log_string(&impl_, StringOrder::OldestFirst, "", LogLevel::Event, 0);
        assert_eq!(count_lines(&out), 5);
        let out = get_log_string(&impl_, StringOrder::OldestFirst, "", LogLevel::Debug, 0);
        assert_eq!(count_lines(&out), 6);

        // Only the ERROR entries.
        let out = get_log_string(&impl_, StringOrder::OldestFirst, "", LogLevel::Error, 0);
        assert_eq!(out, "error1\nerror2\nerror4\n");
    }

    #[test]
    fn test_max_events() {
        let impl_ = new_impl(DEFAULT_MAX_EVENTS);
        add_test_event(&impl_, LogLevel::Event, "event1");
        add_test_event(&impl_, LogLevel::Error, "error2");
        add_test_event(&impl_, LogLevel::Event, "event3");
        add_test_event(&impl_, LogLevel::Error, "error4");
        add_test_event(&impl_, LogLevel::Event, "event5");

        // Oldest first.
        let oldest = |level, max| get_log_string(&impl_, StringOrder::OldestFirst, "", level, max);
        assert_eq!(oldest(LogLevel::Error, 1), "error4\n");
        assert_eq!(oldest(LogLevel::Error, 2), "error2\nerror4\n");
        assert_eq!(oldest(LogLevel::Event, 3), "event3\nerror4\nevent5\n");
        assert_eq!(
            oldest(LogLevel::Event, 4),
            "error2\nevent3\nerror4\nevent5\n"
        );
        assert_eq!(
            oldest(LogLevel::Event, 5),
            "event1\nerror2\nevent3\nerror4\nevent5\n"
        );

        // Newest first.
        let newest = |level, max| get_log_string(&impl_, StringOrder::NewestFirst, "", level, max);
        assert_eq!(newest(LogLevel::Error, 1), "error4\n");
        assert_eq!(newest(LogLevel::Error, 2), "error4\nerror2\n");
        assert_eq!(newest(LogLevel::Event, 3), "event5\nerror4\nevent3\n");
        assert_eq!(
            newest(LogLevel::Event, 4),
            "event5\nerror4\nevent3\nerror2\n"
        );
        assert_eq!(
            newest(LogLevel::Event, 5),
            "event5\nerror4\nevent3\nerror2\nevent1\n"
        );
    }

    #[test]
    fn test_max_errors() {
        let impl_ = new_impl(4);
        add_test_event(&impl_, LogLevel::Event, "event1");
        add_test_event(&impl_, LogLevel::Error, "error2");
        add_test_event(&impl_, LogLevel::Event, "event3");
        add_test_event(&impl_, LogLevel::Error, "error4");
        add_test_event(&impl_, LogLevel::Event, "event5");
        add_test_event(&impl_, LogLevel::Event, "event6");
        assert_eq!(
            get_log_string(&impl_, StringOrder::OldestFirst, "", LogLevel::Debug, 0),
            "error2\nerror4\nevent5\nevent6\n"
        );
    }

    #[test]
    fn test_type() {
        let impl_ = new_impl(DEFAULT_MAX_EVENTS);
        add_event_type(&impl_, LogType::Network, "event1");
        add_event_type(&impl_, LogType::Power, "event2");
        add_event_type(&impl_, LogType::Network, "event3");
        add_event_type(&impl_, LogType::Power, "event4");
        add_event_type(&impl_, LogType::Network, "event5");
        add_event_type(&impl_, LogType::Network, "event6");
        assert_eq!(
            get_log_string_for_type(&impl_, "network"),
            "Network: event1\nNetwork: event3\nNetwork: event5\nNetwork: event6\n"
        );
        let power_events = "Power: event2\nPower: event4\n";
        assert_eq!(get_log_string_for_type(&impl_, "power"), power_events);
        assert_eq!(get_log_string_for_type(&impl_, "non-network"), power_events);
        let all_events = "Network: event1\n\
                          Power: event2\n\
                          Network: event3\n\
                          Power: event4\n\
                          Network: event5\n\
                          Network: event6\n";
        assert_eq!(get_log_string_for_type(&impl_, "network,power"), all_events);
        assert_eq!(get_log_string_for_type(&impl_, ""), all_events);
    }

    #[test]
    fn test_clear() {
        let impl_ = new_impl(DEFAULT_MAX_EVENTS);
        add_test_event(&impl_, LogLevel::Event, "event1");
        add_test_event(&impl_, LogLevel::Event, "event2");
        add_test_event(&impl_, LogLevel::Event, "event3");
        add_test_event(&impl_, LogLevel::Event, "event4");

        let out = get_log_string(&impl_, StringOrder::OldestFirst, "", LogLevel::Event, 0);
        assert_eq!(count_lines(&out), 4);

        impl_.clear(Time::default(), Time::MAX);

        let out = get_log_string(&impl_, StringOrder::OldestFirst, "", LogLevel::Event, 0);
        assert_eq!(count_lines(&out), 0);
    }

    #[test]
    fn test_clear_range() {
        let impl_ = new_impl(DEFAULT_MAX_EVENTS);
        let at = |secs: i64| Time::default() + TimeDelta::from_secs(secs);
        add_test_event_with_timestamp(&impl_, LogLevel::Event, "event1", at(1));
        add_test_event_with_timestamp(&impl_, LogLevel::Event, "event2", at(2));
        add_test_event_with_timestamp(&impl_, LogLevel::Event, "event3", at(3));
        add_test_event_with_timestamp(&impl_, LogLevel::Event, "event4", at(4));

        assert_eq!(
            get_log_string(&impl_, StringOrder::OldestFirst, "", LogLevel::Event, 0),
            "event1\nevent2\nevent3\nevent4\n"
        );

        impl_.clear(at(2), at(3));

        assert_eq!(
            get_log_string(&impl_, StringOrder::OldestFirst, "", LogLevel::Event, 0),
            "event1\nevent4\n"
        );
    }

    #[test]
    fn test_empty() {
        let impl_ = new_impl(DEFAULT_MAX_EVENTS);
        assert_eq!(
            get_log_string(&impl_, StringOrder::OldestFirst, "", LogLevel::Error, 0),
            "No Log Entries."
        );
        assert_eq!(
            get_log_string(&impl_, StringOrder::OldestFirst, "json", LogLevel::Error, 0),
            "[]"
        );
    }

    #[test]
    fn test_json_format() {
        let impl_ = new_impl(DEFAULT_MAX_EVENTS);
        add_test_event_with_timestamp(
            &impl_,
            LogLevel::User,
            "event \"one\"",
            Time::from_time_t(1_577_882_096),
        );
        let out = get_log_string(&impl_, StringOrder::OldestFirst, "json", DEFAULT_LEVEL, 0);
        let expected_entry = concat!(
            "{\"event\":\"event \\\"one\\\"\",\"file\":\"file:0 \",",
            "\"level\":\"User\",\"timestamp\":\"2020/01/01 12:34:56.000000\",",
            "\"timestampshort\":\"12:34:56\",\"type\":\"Network\"}"
        );
        // The entry is a string inside the list, so its quotes are escaped.
        let expected = format!(
            "[\"{}\"]",
            expected_entry.replace('\\', "\\\\").replace('"', "\\\"")
        );
        assert_eq!(out, expected);
    }

    #[test]
    fn test_repeated_entries_merge_only_at_same_level() {
        let impl_ = new_impl(DEFAULT_MAX_EVENTS);
        add_test_event(&impl_, LogLevel::Debug, "same");
        add_test_event(&impl_, LogLevel::Debug, "same");
        // A different level does not match, as LogEntryMatches compares it.
        add_test_event(&impl_, LogLevel::Error, "same");
        assert_eq!(impl_.get_count_by_level_for_testing(LogLevel::Error), 1);
        assert_eq!(
            get_log_string(&impl_, StringOrder::OldestFirst, "", LogLevel::Debug, 0),
            "same (2)\nsame\n"
        );
    }

    #[test]
    fn test_log_entry_file_base_name_and_trim() {
        let entry = LogEntry::new(
            "a/b\\c.cc",
            7,
            LogType::Usb,
            LogLevel::Event,
            "  padded \t",
            Time::default(),
        );
        assert_eq!(entry.file, "c.cc");
        assert_eq!(entry.event, "padded");
        assert_eq!(entry.count, 1);
    }
}
