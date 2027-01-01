// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/experimental_triggering/glic_experimental_triggering_types.h`.
//!
//! `optimization_guide::proto::Actions` and `ActionsResult` (of
//! `components/optimization_guide/proto/features/actions_data.proto`) are not in
//! `chromium-proto`. The types that hold them take them as the type parameters
//! `A` and `R`.
//!
//! The constants and the payload of `kGlicCapabilityBackgroundActuation` and
//! `kGlicCapabilityBackgroundOptIn` are Android only and are not ported.

use std::collections::BTreeMap;

/// `kGlicCapabilityScreenshot`.
pub const GLIC_CAPABILITY_SCREENSHOT: &str = "screenshot";
/// `kGlicCapabilityStructuredYields`.
pub const GLIC_CAPABILITY_STRUCTURED_YIELDS: &str = "structured_yields";
/// `kGlicCapabilityPaymentMetadata`.
pub const GLIC_CAPABILITY_PAYMENT_METADATA: &str = "payment_metadata";

/// `glic::DeviceOptInResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DeviceOptInResult {
    #[default]
    Unknown,
    Accepted,
    Declined,
    Failed,
}

/// `glic::ParentConversationMetadata`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParentConversationMetadata {
    pub conversation_id: String,
    pub conversation_title: String,
}

/// `glic::TaskMetadata`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskMetadata {
    pub conversation_id: String,
    pub task_id: String,
    pub sender_sequence_number: Option<i64>,
    pub last_seen_sequence_number: Option<i64>,
    pub parent_conversation_metadata: Option<ParentConversationMetadata>,
}

/// `glic::TaskUpdate`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskUpdate {
    pub state: TaskUpdateState,
    pub data_type: Option<TaskUpdateDataType>,
    pub data: String,
    pub metadata: BTreeMap<String, String>,
}

/// `TaskUpdate::State`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TaskUpdateState {
    #[default]
    Unknown,
    Starting,
    Running,
    Complete,
    Stopped,
    Failed,
    Paused,
    Yield,
    Resumed,
}

/// `TaskUpdate::DataType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TaskUpdateDataType {
    #[default]
    Unknown,
    Worklog,
    PartialResponse,
    ErrorMessage,
    FinalResponse,
}

impl TaskUpdate {
    /// `TaskUpdate::IsTerminalState`: complete, stopped and failed are terminal.
    pub fn is_terminal_state(state: TaskUpdateState) -> bool {
        matches!(
            state,
            TaskUpdateState::Complete | TaskUpdateState::Stopped | TaskUpdateState::Failed
        )
    }

    /// `TaskUpdate::IsTerminal`.
    pub fn is_terminal(&self) -> bool {
        Self::is_terminal_state(self.state)
    }
}

/// `glic::TriggerActuationRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TriggerActuationRequest {
    pub initial_prompt: String,
    pub payment_metadata: Vec<u8>,
}

/// `glic::ContinueActuationRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContinueActuationRequest {
    pub continuation_prompt: String,
}

/// `glic::StopActuationRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StopActuationRequest {
    pub stop_reason: String,
}

/// `glic::DeviceOptInRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceOptInRequest {
    pub triggering_source: String,
}

/// `glic::TaskMetadataUpdated`: a payload without fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TaskMetadataUpdated;

/// `glic::RequestPayloadNotSet`: the request was sent, but its payload was not
/// set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RequestPayloadNotSet;

/// `glic::GetScreenshotRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GetScreenshotRequest {
    pub public_key: Vec<u8>,
    pub auth_secret: Vec<u8>,
    pub request_token: Vec<u8>,
}

/// `glic::ExecuteActionsRequest`. `A` is `optimization_guide::proto::Actions`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExecuteActionsRequest<A> {
    pub actions: A,
}

/// `glic::SubmitConfirmation`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubmitConfirmation {
    pub confirmation_response: Vec<u8>,
}

/// The payload of an `ExperimentalTriggeringRequest`, as `std::variant`. The
/// first alternative, `std::monostate`, is [`Payload::Unset`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Payload<A> {
    #[default]
    Unset,
    RequestPayloadNotSet(RequestPayloadNotSet),
    TriggerActuation(TriggerActuationRequest),
    ContinueActuation(ContinueActuationRequest),
    StopActuation(StopActuationRequest),
    DeviceOptIn(DeviceOptInRequest),
    TaskMetadataUpdated(TaskMetadataUpdated),
    GetScreenshot(GetScreenshotRequest),
    ExecuteActions(ExecuteActionsRequest<A>),
    SubmitConfirmation(SubmitConfirmation),
}

/// `glic::ExperimentalTriggeringRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExperimentalTriggeringRequest<A> {
    pub version: Option<i32>,
    pub context_id: String,
    pub task_metadata: Option<TaskMetadata>,
    pub payload: Payload<A>,
}

/// `glic::ExecuteActionsResponse`. `R` is `optimization_guide::proto::ActionsResult`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExecuteActionsResponse<R> {
    pub actions_result: R,
}

/// `glic::ScreenshotResult`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScreenshotResult {
    pub status: ScreenshotResultStatus,
    pub file_token: String,
    pub request_token: Vec<u8>,
}

/// `ScreenshotResult::Status`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScreenshotResultStatus {
    #[default]
    Unspecified,
    Success,
    ErrorCapture,
    ErrorServer,
    ErrorDisabled,
    ErrorInvalidRequest,
}

/// `glic::ConfirmationResult`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfirmationResult {
    pub status: ConfirmationResultStatus,
    pub error_message: String,
}

/// `ConfirmationResult::Status`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ConfirmationResultStatus {
    #[default]
    Unspecified,
    Applied,
    NotApplied,
    ErrorInvalidRequest,
    ErrorUnavailable,
}

/// `glic::DeviceCapabilities`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceCapabilities {
    pub state: DeviceCapabilitiesState,
    pub capabilities: Vec<String>,
    pub browser_window_available: Option<bool>,
    pub can_show_opt_in_ui: Option<bool>,
}

/// `DeviceCapabilities::State`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DeviceCapabilitiesState {
    #[default]
    Unspecified,
    NotEligible,
    NeedsOptIn,
    Ready,
}

/// `glic::ExperimentalTriggeringResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExperimentalTriggeringResponse<R> {
    pub version: Option<i32>,
    pub context_id: String,
    pub task_metadata: Option<TaskMetadata>,
    pub device_capabilities: Option<DeviceCapabilities>,
    pub task_update: Option<TaskUpdate>,
    pub device_opt_in_result: Option<DeviceOptInResult>,
    pub screenshot_result: Option<ScreenshotResult>,
    pub execute_actions_response: Option<ExecuteActionsResponse<R>>,
    pub confirmation_result: Option<ConfirmationResult>,
}

/// `GlicExperimentalTriggeringResponseCallback`.
pub type GlicExperimentalTriggeringResponseCallback<R> =
    Box<dyn FnOnce(Option<ExperimentalTriggeringResponse<R>>)>;

/// `GlicExperimentalTriggeringUpdateCallback`.
pub type GlicExperimentalTriggeringUpdateCallback<R> =
    Box<dyn FnMut(ExperimentalTriggeringResponse<R>)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_states() {
        for state in [
            TaskUpdateState::Complete,
            TaskUpdateState::Stopped,
            TaskUpdateState::Failed,
        ] {
            assert!(TaskUpdate::is_terminal_state(state));
        }
        for state in [
            TaskUpdateState::Unknown,
            TaskUpdateState::Starting,
            TaskUpdateState::Running,
            TaskUpdateState::Paused,
            TaskUpdateState::Yield,
            TaskUpdateState::Resumed,
        ] {
            assert!(!TaskUpdate::is_terminal_state(state));
        }
        let update = TaskUpdate {
            state: TaskUpdateState::Failed,
            ..TaskUpdate::default()
        };
        assert!(update.is_terminal());
        assert!(!TaskUpdate::default().is_terminal());
    }

    #[test]
    fn defaults_match_the_cpp_initializers() {
        assert_eq!(TaskUpdateState::Unknown, TaskUpdate::default().state);
        assert_eq!(None, TaskUpdate::default().data_type);
        assert_eq!(
            ScreenshotResultStatus::Unspecified,
            ScreenshotResult::default().status
        );
        assert_eq!(
            ConfirmationResultStatus::Unspecified,
            ConfirmationResult::default().status
        );
        assert_eq!(
            DeviceCapabilitiesState::Unspecified,
            DeviceCapabilities::default().state
        );
        assert!(matches!(
            ExperimentalTriggeringRequest::<()>::default().payload,
            Payload::Unset
        ));
    }

    #[test]
    fn capability_names() {
        assert_eq!("screenshot", GLIC_CAPABILITY_SCREENSHOT);
        assert_eq!("structured_yields", GLIC_CAPABILITY_STRUCTURED_YIELDS);
        assert_eq!("payment_metadata", GLIC_CAPABILITY_PAYMENT_METADATA);
    }
}
