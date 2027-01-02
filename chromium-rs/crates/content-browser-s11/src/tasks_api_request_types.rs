// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/tasks/tasks_api_request_types.h` and `.cc`.

use chromium_base::value::{Dict, Value};
use media_capabilities_s1::tasks_api_task_status::{task_status_to_string, TaskStatus};

const API_REQUEST_BODY_TASK_STATUS_KEY: &str = "status";
const API_REQUEST_BODY_TASK_TITLE_KEY: &str = "title";

/// `google_apis::tasks::TaskRequestPayload`: the request body for API requests
/// that create or modify a task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskRequestPayload {
    /// Title of the task. An empty title is left out of the JSON.
    pub title: String,
    /// Status of the task. [`TaskStatus::Unknown`] is left out of the JSON.
    pub status: TaskStatus,
}

impl Default for TaskRequestPayload {
    fn default() -> Self {
        Self {
            title: String::new(),
            status: TaskStatus::Unknown,
        }
    }
}

impl TaskRequestPayload {
    /// `TaskRequestPayload::ToJson`: compact JSON with sorted keys.
    pub fn to_json(&self) -> String {
        let mut root = Dict::new();
        if !self.title.is_empty() {
            root.insert(
                API_REQUEST_BODY_TASK_TITLE_KEY.to_string(),
                Value::String(self.title.clone()),
            );
        }
        if self.status != TaskStatus::Unknown {
            root.insert(
                API_REQUEST_BODY_TASK_STATUS_KEY.to_string(),
                Value::String(task_status_to_string(self.status)),
            );
        }
        // `WriteJson` of a dictionary of strings cannot fail.
        Value::Dict(root).to_json()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOREM: &str = "Lorem ipsum dolor sit amet";

    #[test]
    fn converts_to_json() {
        let test_cases = [
            (
                TaskRequestPayload {
                    status: TaskStatus::Completed,
                    ..TaskRequestPayload::default()
                },
                r#"{"status":"completed"}"#,
            ),
            (
                TaskRequestPayload {
                    status: TaskStatus::NeedsAction,
                    ..TaskRequestPayload::default()
                },
                r#"{"status":"needsAction"}"#,
            ),
            (
                TaskRequestPayload {
                    status: TaskStatus::Unknown,
                    ..TaskRequestPayload::default()
                },
                "{}",
            ),
            (
                TaskRequestPayload {
                    title: LOREM.to_string(),
                    status: TaskStatus::Completed,
                },
                r#"{"status":"completed","title":"Lorem ipsum dolor sit amet"}"#,
            ),
            (
                TaskRequestPayload {
                    title: LOREM.to_string(),
                    status: TaskStatus::NeedsAction,
                },
                r#"{"status":"needsAction","title":"Lorem ipsum dolor sit amet"}"#,
            ),
            (
                TaskRequestPayload {
                    title: LOREM.to_string(),
                    status: TaskStatus::Unknown,
                },
                r#"{"title":"Lorem ipsum dolor sit amet"}"#,
            ),
        ];
        for (payload, expected_json) in test_cases {
            assert_eq!(payload.to_json(), expected_json);
        }
    }
}
