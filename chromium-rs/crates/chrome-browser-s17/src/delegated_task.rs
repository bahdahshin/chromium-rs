// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Delegated tasks run by the platform experience helper
//! (`platform_experience::DelegatedTask`).

use chromium_base::command_line::CommandLine;
use chromium_base::time::TimeDelta;

/// Outcome status of executing a delegated task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelegatedTaskStatus {
    Success = 0,
    PehNotFound = 1,
    ProcessLaunchFailure = 2,
    RunnerDestroyedBeforeTaskCompletion = 3,
    InvalidExitCode = 4,
    WatchProcessHandleFailure = 5,
    TaskTimeout = 6,
    InvalidTaskType = 7,
    InvalidArgs = 8,
    PehValidationFailure = 9,
    UnsupportedVersion = 10,
}

impl DelegatedTaskStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: DelegatedTaskStatus = DelegatedTaskStatus::UnsupportedVersion;
}

/// The delegated task types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelegatedTaskType {
    RegisterSearchPromotion = 0,
}

impl DelegatedTaskType {
    /// `kMaxValue`.
    pub const MAX_VALUE: DelegatedTaskType = DelegatedTaskType::RegisterSearchPromotion;
}

/// Standard exit codes returned by PEH.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PehExitCode {
    InvalidTaskType = 1,
    InvalidArgs = 2,
}

/// `ParseDelegatedTaskType`: maps a task name to its type. The names are
/// matched exactly.
pub fn parse_delegated_task_type(task_name: &str) -> Option<DelegatedTaskType> {
    match task_name {
        "RegisterSearchPromotion" => Some(DelegatedTaskType::RegisterSearchPromotion),
        _ => None,
    }
}

/// The interface of a delegated task. Concrete implementations give the task
/// type and name. The timeout and the command line switches have defaults.
pub trait DelegatedTask {
    /// The delegated task type to be executed.
    fn task_type(&self) -> DelegatedTaskType;

    /// Returns the task name.
    fn task_name(&self) -> &str;

    /// Optionally appends task-specific command line switches. Defaults to no-op.
    fn append_command_line_switches(&self, _cmd_line: &mut CommandLine) {}

    /// The execution timeout for this task. Defaults to 10 seconds.
    fn timeout(&self) -> TimeDelta {
        TimeDelta::from_secs(10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeTask;

    impl DelegatedTask for FakeTask {
        fn task_type(&self) -> DelegatedTaskType {
            DelegatedTaskType::RegisterSearchPromotion
        }
        fn task_name(&self) -> &str {
            "RegisterSearchPromotion"
        }
    }

    #[test]
    fn parses_known_task_name() {
        assert_eq!(
            parse_delegated_task_type("RegisterSearchPromotion"),
            Some(DelegatedTaskType::RegisterSearchPromotion)
        );
    }

    #[test]
    fn unknown_or_differently_cased_names_do_not_parse() {
        assert_eq!(parse_delegated_task_type(""), None);
        assert_eq!(parse_delegated_task_type("registersearchpromotion"), None);
        assert_eq!(parse_delegated_task_type("RegisterSearchPromotion "), None);
    }

    #[test]
    fn default_timeout_is_ten_seconds() {
        assert_eq!(FakeTask.timeout(), TimeDelta::from_secs(10));
    }

    #[test]
    fn default_switches_do_nothing() {
        let mut cmd_line = CommandLine::default();
        FakeTask.append_command_line_switches(&mut cmd_line);
        assert_eq!(cmd_line, CommandLine::default());
    }

    #[test]
    fn exit_codes_and_status_values() {
        assert_eq!(PehExitCode::InvalidTaskType as i32, 1);
        assert_eq!(PehExitCode::InvalidArgs as i32, 2);
        assert_eq!(DelegatedTaskStatus::Success as i32, 0);
        assert_eq!(DelegatedTaskStatus::MAX_VALUE as i32, 10);
        assert_eq!(DelegatedTaskType::MAX_VALUE as i32, 0);
    }
}
