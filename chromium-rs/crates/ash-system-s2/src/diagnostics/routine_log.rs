// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/diagnostics/routine_log.{h,cc}`.
//!
//! The routine types and results are the mojom enums of `ash_public_s2`. The
//! time of each entry is formatted with [`TimeFormatter`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use ash_public_s2::mojom_enums::{RoutineType, StandardRoutineResult};

use chromium_base::time::Clock;

use super::async_log::{AsyncLog, SequencedTaskRunner};
use super::time_format::{get_current_date_time_as_string, TimeFormatter};

const CANCELLED_DESCRIPTION: &str = "Inflight Routine Cancelled";
const NEWLINE: &str = "\n";
const SEPARATOR: &str = " - ";
const STARTED_DESCRIPTION: &str = "Started";

/// The log files. Each category has its own file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RoutineCategory {
    Network = 0,
    System = 1,
}

fn get_routine_log_category_string(category: RoutineCategory) -> &'static str {
    match category {
        RoutineCategory::Network => "network",
        RoutineCategory::System => "system",
    }
}

fn get_routine_result_string(result: StandardRoutineResult) -> &'static str {
    match result {
        StandardRoutineResult::kTestPassed => "Passed",
        StandardRoutineResult::kTestFailed => "Failed",
        StandardRoutineResult::kExecutionError => "Execution error",
        StandardRoutineResult::kUnableToRun => "Unable to run",
    }
}

/// The name of the routine, as the mojom enum prints it without its leading
/// `k`: "kCpuStress" becomes "CpuStress".
fn get_routine_type_string(routine_type: RoutineType) -> &'static str {
    match routine_type {
        RoutineType::kBatteryCharge => "BatteryCharge",
        RoutineType::kBatteryDischarge => "BatteryDischarge",
        RoutineType::kCpuCache => "CpuCache",
        RoutineType::kCpuStress => "CpuStress",
        RoutineType::kCpuFloatingPoint => "CpuFloatingPoint",
        RoutineType::kCpuPrime => "CpuPrime",
        RoutineType::kMemory => "Memory",
        RoutineType::kLanConnectivity => "LanConnectivity",
        RoutineType::kSignalStrength => "SignalStrength",
        RoutineType::kGatewayCanBePinged => "GatewayCanBePinged",
        RoutineType::kHasSecureWiFiConnection => "HasSecureWiFiConnection",
        RoutineType::kDnsResolverPresent => "DnsResolverPresent",
        RoutineType::kDnsLatency => "DnsLatency",
        RoutineType::kDnsResolution => "DnsResolution",
        RoutineType::kCaptivePortal => "CaptivePortal",
        RoutineType::kHttpFirewall => "HttpFirewall",
        RoutineType::kHttpsFirewall => "HttpsFirewall",
        RoutineType::kHttpsLatency => "HttpsLatency",
        RoutineType::kArcHttp => "ArcHttp",
        RoutineType::kArcPing => "ArcPing",
        RoutineType::kArcDnsResolution => "ArcDnsResolution",
        RoutineType::kGoogleServicesConnectivity => "GoogleServicesConnectivity",
    }
}

fn get_routine_category(routine_type: RoutineType) -> RoutineCategory {
    match routine_type {
        RoutineType::kBatteryCharge
        | RoutineType::kBatteryDischarge
        | RoutineType::kCpuCache
        | RoutineType::kCpuStress
        | RoutineType::kCpuFloatingPoint
        | RoutineType::kCpuPrime
        | RoutineType::kMemory => RoutineCategory::System,
        RoutineType::kLanConnectivity
        | RoutineType::kSignalStrength
        | RoutineType::kGatewayCanBePinged
        | RoutineType::kHasSecureWiFiConnection
        | RoutineType::kDnsResolverPresent
        | RoutineType::kDnsLatency
        | RoutineType::kDnsResolution
        | RoutineType::kCaptivePortal
        | RoutineType::kHttpFirewall
        | RoutineType::kHttpsFirewall
        | RoutineType::kHttpsLatency
        | RoutineType::kArcHttp
        | RoutineType::kArcPing
        | RoutineType::kArcDnsResolution
        | RoutineType::kGoogleServicesConnectivity => RoutineCategory::Network,
    }
}

/// Logs the started, completed and cancelled routines, by category.
pub struct RoutineLog {
    /// The base directory for storing logs.
    log_base_path: PathBuf,
    clock: Rc<dyn Clock>,
    formatter: Rc<dyn TimeFormatter>,
    /// Where the writes run. `None` runs them on a background thread.
    task_runner: Option<Rc<dyn SequencedTaskRunner>>,
    /// A log file for each category, created on the first write.
    logs: BTreeMap<RoutineCategory, AsyncLog>,
}

impl RoutineLog {
    /// Creates a log in `log_base_path`. The writes run on a background thread.
    pub fn new(
        log_base_path: &Path,
        clock: Rc<dyn Clock>,
        formatter: Rc<dyn TimeFormatter>,
    ) -> Self {
        Self {
            log_base_path: log_base_path.to_path_buf(),
            clock,
            formatter,
            task_runner: None,
            logs: BTreeMap::new(),
        }
    }

    /// Like [`RoutineLog::new`], but the writes run on `task_runner`.
    pub fn with_task_runner(
        log_base_path: &Path,
        task_runner: Rc<dyn SequencedTaskRunner>,
        clock: Rc<dyn Clock>,
        formatter: Rc<dyn TimeFormatter>,
    ) -> Self {
        Self {
            log_base_path: log_base_path.to_path_buf(),
            clock,
            formatter,
            task_runner: Some(task_runner),
            logs: BTreeMap::new(),
        }
    }

    /// Logs that the routine of `routine_type` has started.
    pub fn log_routine_started(&mut self, routine_type: RoutineType) {
        let log_line = format!(
            "{}{SEPARATOR}{}{SEPARATOR}{STARTED_DESCRIPTION}{NEWLINE}",
            get_current_date_time_as_string(self.clock.as_ref(), self.formatter.as_ref()),
            get_routine_type_string(routine_type),
        );
        self.append(routine_type, &log_line);
    }

    /// Logs that the routine of `routine_type` has completed with `result`.
    pub fn log_routine_completed(
        &mut self,
        routine_type: RoutineType,
        result: StandardRoutineResult,
    ) {
        let log_line = format!(
            "{}{SEPARATOR}{}{SEPARATOR}{}{NEWLINE}",
            get_current_date_time_as_string(self.clock.as_ref(), self.formatter.as_ref()),
            get_routine_type_string(routine_type),
            get_routine_result_string(result),
        );
        self.append(routine_type, &log_line);
    }

    /// Logs the completion, and then the `details` after the result line. If
    /// `details` is empty, this is the same as
    /// [`RoutineLog::log_routine_completed`].
    pub fn log_routine_completed_with_details(
        &mut self,
        routine_type: RoutineType,
        result: StandardRoutineResult,
        details: &str,
    ) {
        self.log_routine_completed(routine_type, result);
        if !details.is_empty() {
            let mut detail_block = String::from("  Details:\n");
            for line in details.split('\n') {
                detail_block.push_str("    ");
                detail_block.push_str(line);
                detail_block.push('\n');
            }
            self.append(routine_type, &detail_block);
        }
    }

    /// Logs that the routine of `routine_type` was cancelled.
    pub fn log_routine_cancelled(&mut self, routine_type: RoutineType) {
        let log_line = format!(
            "{}{SEPARATOR}{CANCELLED_DESCRIPTION}{NEWLINE}",
            get_current_date_time_as_string(self.clock.as_ref(), self.formatter.as_ref()),
        );
        self.append(routine_type, &log_line);
    }

    /// Returns the contents of the log file of `category`, or nothing if it has
    /// not been written.
    pub fn get_contents_for_category(&self, category: RoutineCategory) -> Vec<u8> {
        match self.logs.get(&category) {
            Some(log) => log.get_contents(),
            None => Vec::new(),
        }
    }

    /// Returns the path of the log file of `category`.
    pub fn get_log_file_path(&self, category: RoutineCategory) -> PathBuf {
        self.log_base_path.join(format!(
            "diagnostics_routines_{}.log",
            get_routine_log_category_string(category)
        ))
    }

    /// Appends `text` to the log of the category of `routine_type`.
    fn append(&mut self, routine_type: RoutineType, text: &str) {
        let category = get_routine_category(routine_type);
        if !self.logs.contains_key(&category) {
            let path = self.get_log_file_path(category);
            let log = match &self.task_runner {
                Some(task_runner) => AsyncLog::with_task_runner(path, Rc::clone(task_runner)),
                None => AsyncLog::new(path),
            };
            self.logs.insert(category, log);
        }
        if let Some(log) = self.logs.get(&category) {
            log.append(text.as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_base::time::TestClock;

    use super::*;
    use crate::diagnostics::log_test_helpers::{
        get_log_line_contents, get_log_lines, FixedTimeFormatter, TempDir,
    };

    fn new_log(temp_dir: &TempDir, queue: &Rc<TaskQueue>) -> RoutineLog {
        RoutineLog::with_task_runner(
            &temp_dir.0,
            queue.clone(),
            Rc::new(TestClock::default()),
            Rc::new(FixedTimeFormatter),
        )
    }

    fn contents_string(bytes: Vec<u8>) -> String {
        String::from_utf8(bytes).expect("UTF-8 log")
    }

    #[test]
    fn empty() {
        let temp_dir = TempDir::create();
        let queue = Rc::new(TaskQueue::default());
        let log = new_log(&temp_dir, &queue);
        // Ensure pending tasks complete.
        queue.run_until_idle();
        assert!(!log.get_log_file_path(RoutineCategory::System).exists());
        assert!(log
            .get_contents_for_category(RoutineCategory::System)
            .is_empty());
    }

    #[test]
    fn basic() {
        let temp_dir = TempDir::create();
        let queue = Rc::new(TaskQueue::default());
        let mut log = new_log(&temp_dir, &queue);
        log.log_routine_started(RoutineType::kCpuStress);
        queue.run_until_idle();
        assert!(log.get_log_file_path(RoutineCategory::System).exists());
        let contents = contents_string(log.get_contents_for_category(RoutineCategory::System));
        let first_line = get_log_lines(&contents)[0].clone();
        let first_line_contents = get_log_line_contents(&first_line, "-");
        assert_eq!(first_line_contents.len(), 3);
        assert_eq!(first_line_contents[1], "CpuStress");
        assert_eq!(first_line_contents[2], "Started");
    }

    #[test]
    fn two_line() {
        let temp_dir = TempDir::create();
        let queue = Rc::new(TaskQueue::default());
        let mut log = new_log(&temp_dir, &queue);
        log.log_routine_started(RoutineType::kMemory);
        log.log_routine_completed(RoutineType::kMemory, StandardRoutineResult::kTestPassed);
        queue.run_until_idle();
        assert!(log.get_log_file_path(RoutineCategory::System).exists());
        let contents = contents_string(log.get_contents_for_category(RoutineCategory::System));
        let log_lines = get_log_lines(&contents);

        let first_line_contents = get_log_line_contents(&log_lines[0], "-");
        assert_eq!(first_line_contents.len(), 3);
        assert_eq!(first_line_contents[1], "Memory");
        assert_eq!(first_line_contents[2], "Started");

        let second_line_contents = get_log_line_contents(&log_lines[1], "-");
        assert_eq!(second_line_contents.len(), 3);
        assert_eq!(second_line_contents[1], "Memory");
        assert_eq!(second_line_contents[2], "Passed");
    }

    #[test]
    fn cancelled() {
        let temp_dir = TempDir::create();
        let queue = Rc::new(TaskQueue::default());
        let mut log = new_log(&temp_dir, &queue);
        log.log_routine_started(RoutineType::kMemory);
        log.log_routine_cancelled(RoutineType::kMemory);
        queue.run_until_idle();
        assert!(log.get_log_file_path(RoutineCategory::System).exists());
        let contents = contents_string(log.get_contents_for_category(RoutineCategory::System));
        let log_lines = get_log_lines(&contents);
        assert_eq!(log_lines.len(), 2);
        let second_line_contents = get_log_line_contents(&log_lines[1], "-");
        assert_eq!(second_line_contents.len(), 2);
        assert_eq!(second_line_contents[1], "Inflight Routine Cancelled");
    }

    #[test]
    fn completed_with_details() {
        let temp_dir = TempDir::create();
        let queue = Rc::new(TaskQueue::default());
        let mut log = new_log(&temp_dir, &queue);
        log.log_routine_started(RoutineType::kGoogleServicesConnectivity);
        log.log_routine_completed_with_details(
            RoutineType::kGoogleServicesConnectivity,
            StandardRoutineResult::kTestFailed,
            "clients1.google.com:\n  Status: FAIL\n  Error: Connection refused\n\
             clients2.google.com:\n  Status: FAIL\n  Error: DNS failed",
        );
        queue.run_until_idle();
        let contents = contents_string(log.get_contents_for_category(RoutineCategory::Network));
        let log_lines = get_log_lines(&contents);
        // Started, Failed, "Details:", and 6 detail lines.
        assert_eq!(log_lines.len(), 9);
        let completed_parts = get_log_line_contents(&log_lines[1], "-");
        assert_eq!(completed_parts.len(), 3);
        assert_eq!(completed_parts[1], "GoogleServicesConnectivity");
        assert_eq!(completed_parts[2], "Failed");
        assert!(contents.contains("clients1.google.com:"));
        assert!(contents.contains("clients2.google.com:"));
        assert!(contents.contains("Error: Connection refused"));
        assert!(contents.contains("Error: DNS failed"));
    }

    #[test]
    fn completed_with_empty_details() {
        let temp_dir = TempDir::create();
        let queue = Rc::new(TaskQueue::default());
        let mut log = new_log(&temp_dir, &queue);
        log.log_routine_started(RoutineType::kGoogleServicesConnectivity);
        log.log_routine_completed_with_details(
            RoutineType::kGoogleServicesConnectivity,
            StandardRoutineResult::kTestPassed,
            "",
        );
        queue.run_until_idle();
        let contents = contents_string(log.get_contents_for_category(RoutineCategory::Network));
        assert_eq!(get_log_lines(&contents).len(), 2);
    }

    #[test]
    fn categories_of_routines() {
        assert_eq!(
            get_routine_category(RoutineType::kMemory),
            RoutineCategory::System
        );
        assert_eq!(
            get_routine_category(RoutineType::kDnsLatency),
            RoutineCategory::Network
        );
        assert_eq!(get_routine_type_string(RoutineType::kArcPing), "ArcPing");
    }
}
