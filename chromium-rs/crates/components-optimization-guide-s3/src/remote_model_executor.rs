// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/remote_model_executor.{h,cc}`.
//!
//! `RemoteModelExecutionSession::Create` is defined in a file outside this
//! slice, and needs the network stack. It is not ported here.

use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;
use chromium_proto::components::optimization_guide::proto::model_quality_metadata::ModelExecutionInfo;
use components_optimization_guide_s1::feature_keys::ModelBasedCapabilityKey;

use crate::optimization_guide_model_execution_error::OptimizationGuideModelExecutionError;
use crate::MessageLite;

/// `ModelExecutionServiceType`: the model execution service.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ModelExecutionServiceType {
    /// Use the default backend for model executions.
    #[default]
    Default = 0,
    /// Use the Private AI compute backend. Currently only supported for ZSS.
    PrivateAi = 1,
}

/// `OptimizationGuideModelExecutionResult`: the result type of model execution.
#[derive(Debug)]
pub struct OptimizationGuideModelExecutionResult {
    /// The response metadata, or the error.
    pub response: Result<ProtoAny, OptimizationGuideModelExecutionError>,
    /// The execution info, if any.
    pub execution_info: Option<Box<ModelExecutionInfo>>,
}

impl OptimizationGuideModelExecutionResult {
    /// The constructor that takes the response and the execution info.
    pub fn new(
        response: Result<ProtoAny, OptimizationGuideModelExecutionError>,
        execution_info: Option<Box<ModelExecutionInfo>>,
    ) -> Self {
        Self {
            response,
            execution_info,
        }
    }
}

impl Default for OptimizationGuideModelExecutionResult {
    /// The C++ default constructor: an expected that holds a default `proto::Any`.
    fn default() -> Self {
        Self::new(Ok(ProtoAny::default()), None)
    }
}

/// `OptimizationGuideModelExecutionResultCallback`. The quality log entry is
/// `Q`, the type of the `ModelQualityLogEntry` that the caller supplies.
pub type OptimizationGuideModelExecutionResultCallback<Q> =
    Box<dyn FnOnce(OptimizationGuideModelExecutionResult, Option<Box<Q>>)>;

/// `ModelExecutionOptions`: optional parameters for `RemoteModelExecutor::ExecuteModel`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModelExecutionOptions {
    /// The timeout of the execution, if any.
    pub execution_timeout: Option<TimeDelta>,
    /// The service that executes the model.
    pub service_type: ModelExecutionServiceType,
}

/// `OptimizationGuideModelStreamingResult`: the result type of streaming model
/// execution.
#[derive(Debug)]
pub struct OptimizationGuideModelStreamingResult {
    /// The response metadata, or the error.
    pub response: Result<ProtoAny, OptimizationGuideModelExecutionError>,
    /// The execution info, if any.
    pub execution_info: Option<Box<ModelExecutionInfo>>,
}

impl OptimizationGuideModelStreamingResult {
    /// The constructor that takes the response and the execution info.
    pub fn new(
        response: Result<ProtoAny, OptimizationGuideModelExecutionError>,
        execution_info: Option<Box<ModelExecutionInfo>>,
    ) -> Self {
        Self {
            response,
            execution_info,
        }
    }
}

impl Default for OptimizationGuideModelStreamingResult {
    /// The C++ default constructor: an expected that holds a default `proto::Any`.
    fn default() -> Self {
        Self::new(Ok(ProtoAny::default()), None)
    }
}

/// `OptimizationGuideModelExecutionStreamingCallback`: receives streamed results.
pub type OptimizationGuideModelExecutionStreamingCallback =
    Rc<dyn Fn(OptimizationGuideModelStreamingResult)>;

/// `StreamingModelExecutionOptions`: configuration options for remote streaming
/// model executions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreamingModelExecutionOptions {
    /// Max time the persistent WebSocket stays open without traffic.
    pub idle_disconnect_timeout: TimeDelta,
    /// If true, the session proactively initiates the WebSocket handshake upon
    /// creation, before the first request is sent.
    pub prewarm_connection: bool,
}

impl Default for StreamingModelExecutionOptions {
    fn default() -> Self {
        Self {
            idle_disconnect_timeout: TimeDelta::from_minutes(10),
            prewarm_connection: false,
        }
    }
}

/// `RemoteModelExecutionSession::ConnectionState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Connected,
}

/// `RemoteModelExecutionSession::DisconnectReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DisconnectReason {
    /// Disconnected automatically after `idle_disconnect_timeout` elapsed
    /// without traffic.
    IdleTimeout,
    /// Closed cleanly by the remote server.
    ServerClosed,
    /// Failed during connection setup or dropped due to a network, auth, or
    /// protocol error.
    Error,
}

/// `RemoteModelExecutionSession::Observer`: monitors the WebSocket connection
/// status.
pub trait RemoteModelExecutionSessionObserver {
    /// Called when the connection state changes. `disconnect_reason` is present
    /// if and only if `state` is `ConnectionState::Disconnected`.
    fn on_connection_state_changed(
        &self,
        state: ConnectionState,
        disconnect_reason: Option<DisconnectReason>,
    );
}

/// `RemoteModelExecutionSession`: a model execution session that maintains a
/// persistent streaming connection.
pub trait RemoteModelExecutionSession {
    /// Sends input through this session.
    fn send(&self, message: &dyn MessageLite);

    /// Observer management for connection state changes.
    fn add_observer(&self, observer: &Rc<dyn RemoteModelExecutionSessionObserver>);
    fn remove_observer(&self, observer: &Rc<dyn RemoteModelExecutionSessionObserver>);
}

/// `RemoteModelExecutor`: interface for remote model execution.
pub trait RemoteModelExecutor {
    /// The `ModelQualityLogEntry` type that is passed to the callbacks.
    type QualityLogEntry;

    /// Executes the model for `feature` with `request_metadata`, and invokes
    /// `callback` with the result.
    fn execute_model(
        &self,
        feature: ModelBasedCapabilityKey,
        request_metadata: &dyn MessageLite,
        options: &ModelExecutionOptions,
        callback: OptimizationGuideModelExecutionResultCallback<Self::QualityLogEntry>,
    );

    /// Establishes a persistent bidi streaming session for execution. `None` is
    /// the null `std::unique_ptr` that the C++ returns.
    fn start_streaming_session(
        &self,
        feature: ModelBasedCapabilityKey,
        options: &StreamingModelExecutionOptions,
        callback: OptimizationGuideModelExecutionStreamingCallback,
    ) -> Option<Box<dyn RemoteModelExecutionSession>>;

    /// Prewarms authentication state (for example the OAuth access token) for an
    /// upcoming `execute_model()` call for `feature`.
    fn prewarm_model_execution(&self, feature: ModelBasedCapabilityKey);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_execution_options() {
        let options = ModelExecutionOptions::default();
        assert_eq!(options.execution_timeout, None);
        assert_eq!(options.service_type, ModelExecutionServiceType::Default);
        assert_eq!(ModelExecutionServiceType::PrivateAi as i32, 1);
    }

    #[test]
    fn default_streaming_options() {
        let options = StreamingModelExecutionOptions::default();
        assert_eq!(options.idle_disconnect_timeout, TimeDelta::from_minutes(10));
        assert!(!options.prewarm_connection);
    }

    #[test]
    fn default_results_hold_an_ok_response() {
        let result = OptimizationGuideModelExecutionResult::default();
        assert!(result.response.is_ok());
        assert!(result.execution_info.is_none());
        let streaming = OptimizationGuideModelStreamingResult::default();
        assert!(streaming.response.is_ok());
        assert!(streaming.execution_info.is_none());
    }
}
