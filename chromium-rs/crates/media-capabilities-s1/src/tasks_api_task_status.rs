// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/tasks/tasks_api_task_status.h` and `.cc`.

/// The status of a task in the Tasks API. The C++ `google_apis::tasks::TaskStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskStatus {
    Unknown,
    NeedsAction,
    Completed,
}

const TASK_STATUS_COMPLETED: &str = "completed";
const TASK_STATUS_NEEDS_ACTION: &str = "needsAction";

/// `TaskStatusFromString()`. Returns [`TaskStatus::Unknown`] for any other text.
pub fn task_status_from_string(task_status: &str) -> TaskStatus {
    if task_status == TASK_STATUS_COMPLETED {
        return TaskStatus::Completed;
    }
    if task_status == TASK_STATUS_NEEDS_ACTION {
        return TaskStatus::NeedsAction;
    }
    TaskStatus::Unknown
}

/// `TaskStatusToString()`.
///
/// # Panics
///
/// Panics for [`TaskStatus::Unknown`], as the C++ `NOTREACHED()` ends the
/// process.
pub fn task_status_to_string(task_status: TaskStatus) -> String {
    match task_status {
        TaskStatus::Completed => TASK_STATUS_COMPLETED.to_string(),
        TaskStatus::NeedsAction => TASK_STATUS_NEEDS_ACTION.to_string(),
        TaskStatus::Unknown => panic!("NOTREACHED: TaskStatus::Unknown has no string"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_to_enum_value() {
        assert_eq!(task_status_from_string("completed"), TaskStatus::Completed);
        assert_eq!(
            task_status_from_string("needsAction"),
            TaskStatus::NeedsAction
        );
        assert_eq!(task_status_from_string("???"), TaskStatus::Unknown);
    }

    #[test]
    fn converts_to_string() {
        assert_eq!(task_status_to_string(TaskStatus::Completed), "completed");
        assert_eq!(
            task_status_to_string(TaskStatus::NeedsAction),
            "needsAction"
        );
    }

    #[test]
    #[should_panic]
    fn unknown_status_has_no_string() {
        let _ = task_status_to_string(TaskStatus::Unknown);
    }
}
