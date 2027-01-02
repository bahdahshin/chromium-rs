// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/diagnostics_ui/backend/session_log_async_helper.{h,cc}`.
//!
//! The C++ code writes the file on the blocking pool. Here the write is a
//! synchronous call of [`FileWriter`], which the caller runs on the thread that
//! the C++ code posts to.

use std::fs;
use std::path::Path;
use std::rc::Rc;

use ash_system_s2::diagnostics::networking_log::NetworkingLog;
use ash_system_s2::diagnostics::routine_log::{RoutineCategory, RoutineLog};
use ash_system_s2::diagnostics::telemetry_log::TelemetryLog;

/// `kRoutineLogSubsectionHeader`.
const ROUTINE_LOG_SUBSECTION_HEADER: &str = "--- Test Routines --- \n";
/// `kSystemLogSectionHeader`.
const SYSTEM_LOG_SECTION_HEADER: &str = "=== System === \n";
/// `kNetworkingLogSectionHeader`.
const NETWORKING_LOG_SECTION_HEADER: &str = "=== Networking === \n";
/// `kNoRoutinesRun`.
const NO_ROUTINES_RUN: &str = "No routines of this type were run in the session.\n";

/// `base::WriteFile`: writes `data` to the file at `path`, and says whether it
/// succeeded.
pub trait FileWriter {
    fn write_file(&self, path: &Path, data: &[u8]) -> bool;
}

/// `base::WriteFile` on the file system.
#[derive(Clone, Copy, Debug, Default)]
pub struct FileSystemWriter;

impl FileWriter for FileSystemWriter {
    fn write_file(&self, path: &Path, data: &[u8]) -> bool {
        fs::write(path, data).is_ok()
    }
}

/// `GetRoutineResultsString()`: the section header of the routines, followed by
/// the results, or by the text that no routine was run.
fn get_routine_results_string(results: &[u8]) -> Vec<u8> {
    let section_header = format!("{ROUTINE_LOG_SUBSECTION_HEADER}\n");
    if results.is_empty() {
        return [section_header.as_bytes(), NO_ROUTINES_RUN.as_bytes()].concat();
    }
    [section_header.as_bytes(), results].concat()
}

/// `ash::diagnostics::SessionLogAsyncHelper`: gathers the session data of the
/// three logs, and writes it to a file.
pub struct SessionLogAsyncHelper {
    writer: Rc<dyn FileWriter>,
}

impl Default for SessionLogAsyncHelper {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionLogAsyncHelper {
    /// The constructor, which writes with the file system.
    pub fn new() -> Self {
        Self::with_file_writer(Rc::new(FileSystemWriter))
    }

    /// Creates a helper that writes with `writer`.
    pub fn with_file_writer(writer: Rc<dyn FileWriter>) -> Self {
        Self { writer }
    }

    /// `CreateSessionLogOnBlockingPool()`: gathers the session data from the
    /// telemetry, routine and networking logs, and writes the combined
    /// information to `file_path`. A log that is `None` contributes nothing.
    /// Returns whether the write succeeded.
    pub fn create_session_log_on_blocking_pool(
        &self,
        file_path: &Path,
        telemetry_log: Option<&TelemetryLog>,
        routine_log: Option<&RoutineLog>,
        networking_log: Option<&NetworkingLog>,
    ) -> bool {
        // Fetch routine logs.
        let system_routines = routine_log
            .map(|log| log.get_contents_for_category(RoutineCategory::System))
            .unwrap_or_default();
        let network_routines = routine_log
            .map(|log| log.get_contents_for_category(RoutineCategory::Network))
            .unwrap_or_default();

        // Fetch system data from the telemetry log.
        let system_log_contents = telemetry_log
            .map(|log| log.get_contents().into_bytes())
            .unwrap_or_default();

        let mut pieces: Vec<Vec<u8>> = Vec::new();
        pieces.push(SYSTEM_LOG_SECTION_HEADER.as_bytes().to_vec());
        if !system_log_contents.is_empty() {
            pieces.push(system_log_contents);
        }

        // Add the routine section for the system category.
        pieces.push(get_routine_results_string(&system_routines));

        // Add networking category.
        pieces.push(NETWORKING_LOG_SECTION_HEADER.as_bytes().to_vec());

        // Add the network info section.
        if let Some(log) = networking_log {
            pieces.push(log.get_network_info().into_bytes());
        }

        // Add the routine section for the network category.
        pieces.push(get_routine_results_string(&network_routines));

        // Add the network events section.
        if let Some(log) = networking_log {
            pieces.push(log.get_network_events());
        }

        let contents = pieces.join(&b'\n');
        self.writer.write_file(file_path, &contents)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ash_system_s2::diagnostics::time_format::TimeFormatter;
    use chromium_base::strings::trim_ascii_whitespace;
    use chromium_base::time::{Clock, TestClock, Time};
    use std::cell::RefCell;
    use std::path::PathBuf;

    const FILE_PATH_NAME: &str = "session_log.txt";
    const ROUTINE_LOG_SUBSECTION_HEADER_LINE: &str = "--- Test Routines ---";
    const SYSTEM_LOG_SECTION_HEADER_LINE: &str = "=== System ===";
    const NETWORKING_LOG_SECTION_HEADER_LINE: &str = "=== Networking ===";
    const NETWORK_INFO_SECTION_HEADER: &str = "--- Network Info ---";
    const NETWORK_EVENTS_SECTION_HEADER: &str = "--- Network Events ---";
    const NO_ROUTINES_RUN_LINE: &str = "No routines of this type were run in the session.";

    /// `GetLogLines()` of `log_test_helpers`: the non-empty lines, trimmed.
    fn get_log_lines(log: &str) -> Vec<String> {
        log.split('\n')
            .map(trim_ascii_whitespace)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// A writer that keeps what it is asked to write.
    #[derive(Default)]
    struct RecordingWriter {
        writes: RefCell<Vec<(PathBuf, Vec<u8>)>>,
    }

    impl FileWriter for RecordingWriter {
        fn write_file(&self, path: &Path, data: &[u8]) -> bool {
            self.writes
                .borrow_mut()
                .push((path.to_path_buf(), data.to_vec()));
            true
        }
    }

    /// The date of the texts of the logs. The logs of the tests have no text
    /// that depends on it.
    struct FixedTimeFormatter;

    impl TimeFormatter for FixedTimeFormatter {
        fn short_date_and_time(&self, _time: Time) -> String {
            "1/1/26, 12:00 PM".to_string()
        }

        fn short_date_and_time_with_time_zone(&self, _time: Time) -> String {
            "1/1/26, 12:00 PM UTC".to_string()
        }
    }

    /// A directory that does not exist, so that the logs have no files.
    fn log_base_path() -> PathBuf {
        std::env::temp_dir().join("ash-webui-s4-session-log-no-such-dir")
    }

    /// The text of the write of the helper, which must be exactly one write.
    fn written_lines(writer: &RecordingWriter) -> (PathBuf, Vec<String>) {
        let writes = writer.writes.borrow();
        assert_eq!(1, writes.len());
        let (path, data) = &writes[0];
        let contents = String::from_utf8(data.clone()).expect("the log is text");
        (path.clone(), get_log_lines(&contents))
    }

    #[test]
    fn create_session_log_file() {
        let writer = Rc::new(RecordingWriter::default());
        let helper = SessionLogAsyncHelper::with_file_writer(writer.clone());
        let path = log_base_path();
        let file_path = path.join(FILE_PATH_NAME);
        let clock: Rc<dyn Clock> = Rc::new(TestClock::default());
        let formatter: Rc<dyn TimeFormatter> = Rc::new(FixedTimeFormatter);
        let telemetry_log = TelemetryLog::new(clock.clone(), formatter.clone());
        let routine_log = RoutineLog::new(&path, clock.clone(), formatter.clone());
        let networking_log = NetworkingLog::new(&path, clock, formatter);

        assert!(helper.create_session_log_on_blocking_pool(
            &file_path,
            Some(&telemetry_log),
            Some(&routine_log),
            Some(&networking_log),
        ));

        let (written_path, lines) = written_lines(&writer);
        assert_eq!(file_path, written_path);
        assert_eq!(8, lines.len());
        assert_eq!(SYSTEM_LOG_SECTION_HEADER_LINE, lines[0]);
        assert_eq!(ROUTINE_LOG_SUBSECTION_HEADER_LINE, lines[1]);
        assert_eq!(NO_ROUTINES_RUN_LINE, lines[2]);
        assert_eq!(NETWORKING_LOG_SECTION_HEADER_LINE, lines[3]);
        assert_eq!(NETWORK_INFO_SECTION_HEADER, lines[4]);
        assert_eq!(ROUTINE_LOG_SUBSECTION_HEADER_LINE, lines[5]);
        assert_eq!(NO_ROUTINES_RUN_LINE, lines[6]);
        assert_eq!(NETWORK_EVENTS_SECTION_HEADER, lines[7]);
    }

    #[test]
    fn handles_null_log_pointers() {
        let writer = Rc::new(RecordingWriter::default());
        let helper = SessionLogAsyncHelper::with_file_writer(writer.clone());
        let file_path = log_base_path().join(FILE_PATH_NAME);

        assert!(helper.create_session_log_on_blocking_pool(&file_path, None, None, None));

        let (written_path, lines) = written_lines(&writer);
        assert_eq!(file_path, written_path);
        assert_eq!(6, lines.len());
        assert_eq!(SYSTEM_LOG_SECTION_HEADER_LINE, lines[0]);
        assert_eq!(ROUTINE_LOG_SUBSECTION_HEADER_LINE, lines[1]);
        assert_eq!(NO_ROUTINES_RUN_LINE, lines[2]);
        assert_eq!(NETWORKING_LOG_SECTION_HEADER_LINE, lines[3]);
        assert_eq!(ROUTINE_LOG_SUBSECTION_HEADER_LINE, lines[4]);
        assert_eq!(NO_ROUTINES_RUN_LINE, lines[5]);
    }

    #[test]
    fn failed_write_is_reported() {
        struct FailingWriter;
        impl FileWriter for FailingWriter {
            fn write_file(&self, _path: &Path, _data: &[u8]) -> bool {
                false
            }
        }
        let helper = SessionLogAsyncHelper::with_file_writer(Rc::new(FailingWriter));
        let file_path = log_base_path().join(FILE_PATH_NAME);
        assert!(!helper.create_session_log_on_blocking_pool(&file_path, None, None, None));
    }
}
