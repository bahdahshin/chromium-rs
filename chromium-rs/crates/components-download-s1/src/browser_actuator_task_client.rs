// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/browser_actuator/public/browser_actuator_task_client.h`
//! and `.cc`.
//!
//! The interface only. The implementations are not in this slice. The C++
//! `google::protobuf::MessageLite` argument is the [`MessageLite`] trait here.

use std::rc::Rc;

use chromium_proto::wire::Message;

/// `google::protobuf::MessageLite`: a message that can be serialized.
pub trait MessageLite {
    /// `SerializeAsString()`.
    fn serialize_as_string(&self) -> Vec<u8>;
}

impl<M: Message> MessageLite for M {
    fn serialize_as_string(&self) -> Vec<u8> {
        self.encode()
    }
}

/// `BrowserActuatorTaskClient::UseCase`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseCase {
    AutoPasswordChange,
}

/// `BrowserActuatorTaskClient::CompletionStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionStatus {
    Succeeded,
    Failed,
    Cancelled,
}

/// `BrowserActuatorTaskClient::ExecutionMode`: the visibility mode requested
/// for newly created task surfaces. `Unspecified` lets the server apply the use
/// case's default mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExecutionMode {
    #[default]
    Unspecified,
    Headed,
    Headless,
}

/// `BrowserActuatorTaskClient::StartTaskOptions`: optional parameters of
/// `start_task`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StartTaskOptions {
    pub execution_mode: ExecutionMode,
}

/// `BrowserActuatorTaskClient::Result`: the final outcome and diagnostic
/// details of an executed task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Result {
    pub status: CompletionStatus,
    /// Diagnostics only. Never shown in UI.
    pub error_message: String,
}

impl Default for Result {
    fn default() -> Self {
        Self {
            status: CompletionStatus::Failed,
            error_message: String::new(),
        }
    }
}

/// `BrowserActuatorTaskClient::Observer`: task lifecycle and progress events.
///
/// `on_task_started` runs at most once per task, when execution starts on the
/// server, before any `on_worklog_update` or `on_task_completed`.
/// `on_worklog_update` runs only after `on_task_started` and before
/// `on_task_completed`. `on_task_completed` runs at most once as the terminal
/// callback: no further callbacks run after it, and it may run without
/// `on_task_started`.
pub trait Observer {
    /// Invoked when execution starts on the server.
    fn on_task_started(&self) {}

    /// Invoked when an intermediate step update is reported. `step_description`
    /// contains untrusted remote text. Render it strictly as plain text.
    fn on_worklog_update(&self, step_description: &str) {
        let _ = step_description;
    }

    /// Invoked as the terminal callback.
    fn on_task_completed(&self, result: &Result);
}

/// `BrowserActuatorTaskClient`: runs a task on the server.
///
/// `start_task` is valid once per instance. The observer is kept alive by the
/// `Rc`, and must stay valid until `on_task_completed` runs, unless `self` is
/// dropped first. Callbacks always run asynchronously on the UI sequence, never
/// inside `start_task`, `cancel` or the drop of `self`. Not every outcome
/// reaches the observer: dropping `self` during an active task aborts silently,
/// without `on_task_completed`.
pub trait BrowserActuatorTaskClient {
    /// `StartTask()`.
    fn start_task(
        &mut self,
        use_case: UseCase,
        feature_payload: &dyn MessageLite,
        observer: Rc<dyn Observer>,
        options: StartTaskOptions,
    );

    /// `Cancel()`: ends an ongoing task with `CompletionStatus::Cancelled`,
    /// asynchronously. It does nothing if the task was not started or has
    /// already completed.
    fn cancel(&mut self);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_options_and_result() {
        assert_eq!(
            StartTaskOptions::default().execution_mode,
            ExecutionMode::Unspecified
        );
        let result = Result::default();
        assert_eq!(result.status, CompletionStatus::Failed);
        assert!(result.error_message.is_empty());
    }
}
