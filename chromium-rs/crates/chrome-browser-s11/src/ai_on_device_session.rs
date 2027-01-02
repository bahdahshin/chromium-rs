// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ai/ai_on_device_session.h` and `.cc`.
//!
//! The session is not thread-safe. Callbacks of the optimization guide
//! session hold a `Weak` to the state, as the C++ binds a `WeakPtr`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::ResponseConstraint;
use components_optimization_guide_s2::multimodal_message::{
    MultimodalMessage, MultimodalMessageReadView, MultimodalProto,
};
use components_optimization_guide_s3::on_device_capability::{
    OnDeviceSession, OptimizationGuideModelExecutionResultStreamingCallback,
    OptimizationGuideModelSizeInTokenCallback, OptimizationGuideModelStreamingExecutionResult,
};
use components_optimization_guide_s3::{MessageLite, MultimodalMessageReadView as ReadViewMarker};

thread_local! {
    static MIN_EXECUTION_TIME_FOR_TESTING: Cell<TimeDelta> = const { Cell::new(TimeDelta::ZERO) };
}

/// `base::AutoReset<base::TimeDelta>`: restores the value that it replaced when
/// it is dropped.
#[must_use]
pub struct MinExecutionTimeReset {
    previous: TimeDelta,
}

impl Drop for MinExecutionTimeReset {
    fn drop(&mut self) {
        MIN_EXECUTION_TIME_FOR_TESTING.with(|duration| duration.set(self.previous));
    }
}

/// `AIOnDeviceSession::SetMinExecutionTimeForTesting`: sets the minimum
/// execution time that a completed execution reports, until the result is
/// dropped. The value is per thread.
pub fn set_min_execution_time_for_testing(duration: TimeDelta) -> MinExecutionTimeReset {
    let previous = MIN_EXECUTION_TIME_FOR_TESTING.with(|current| current.replace(duration));
    MinExecutionTimeReset { previous }
}

/// A request that waits for the running execution to end.
struct ExecutionRequest<M, A> {
    message: MultimodalMessage<M, A>,
    callback: OptimizationGuideModelExecutionResultStreamingCallback,
    constraint: Option<ResponseConstraint>,
}

/// The state that the callbacks of the session share.
struct Inner<M, A> {
    // The session is shared with the callbacks, which are kept by the session.
    session: Option<Rc<dyn OnDeviceSession>>,
    requests: RefCell<VecDeque<ExecutionRequest<M, A>>>,
    is_execution_in_progress: Cell<bool>,
}

/// `AIOnDeviceSession`: a session of Optimization Guide. It queues the requests
/// for `ExecuteModel()`, since several executions are not supported.
pub struct AiOnDeviceSession<M, A> {
    inner: Rc<Inner<M, A>>,
}

/// A view of a message, as the marker trait of the optimization guide session
/// needs it. The view is public, so that the session implementation can read it.
pub struct ReadViewRef<'a, M, A>(pub MultimodalMessageReadView<'a, M, A>);

impl<M, A> ReadViewMarker for ReadViewRef<'_, M, A> {}

impl<M: MultimodalProto + MessageLite + 'static, A: 'static> AiOnDeviceSession<M, A> {
    /// `AIOnDeviceSession::AIOnDeviceSession`. A session of `None` is
    /// a session that does not exist, and its requests are not run.
    pub fn new(session: Option<Box<dyn OnDeviceSession>>) -> Self {
        Self {
            inner: Rc::new(Inner {
                session: session.map(Rc::from),
                requests: RefCell::new(VecDeque::new()),
                is_execution_in_progress: Cell::new(false),
            }),
        }
    }

    /// `AIOnDeviceSession::session`: the underlying session, if there is one.
    pub fn session(&self) -> Option<&dyn OnDeviceSession> {
        self.inner.session.as_deref()
    }

    /// `AIOnDeviceSession::ExecuteModelOrQueue`: queues `request` for
    /// `OnDeviceSession::ExecuteModel()`.
    pub fn execute_model_or_queue(
        &self,
        request: MultimodalMessage<M, A>,
        callback: OptimizationGuideModelExecutionResultStreamingCallback,
        constraint: Option<ResponseConstraint>,
    ) {
        self.inner
            .requests
            .borrow_mut()
            .push_back(ExecutionRequest {
                message: request,
                callback,
                constraint,
            });
        maybe_run_next_execution_request(&self.inner);
    }

    /// `AIOnDeviceSession::GetInputSizeInTokens`: the total number of input
    /// tokens of `request`. Runs `callback` with `None` on failure.
    pub fn get_input_size_in_tokens(
        &self,
        request: MultimodalMessageReadView<'_, M, A>,
        callback: OptimizationGuideModelSizeInTokenCallback,
    ) {
        let Some(session) = self.inner.session.as_ref() else {
            callback(None);
            return;
        };
        session.get_input_size_in_tokens(&ReadViewRef(request), callback);
    }

    /// `AIOnDeviceSession::GetInputContextLimit`: the maximum number of input
    /// tokens, or `default_limit` when the session does not give one.
    pub fn get_input_context_limit(&self, default_limit: u32) -> u32 {
        match self.inner.session.as_ref() {
            Some(session) if session.get_token_limits().max_execute_tokens > 0 => {
                session.get_token_limits().max_execute_tokens
            }
            _ => default_limit,
        }
    }
}

/// `AIOnDeviceSession::MaybeRunNextExecutionRequest`: takes the next pending
/// request, if there is no execution in flight.
fn maybe_run_next_execution_request<M, A>(inner: &Rc<Inner<M, A>>)
where
    M: MultimodalProto + MessageLite + 'static,
    A: 'static,
{
    // The borrow of the queue ends before the session runs, since the session
    // may call back into this object.
    if inner.is_execution_in_progress.get() {
        return;
    }
    let Some(session) = inner.session.clone() else {
        return;
    };
    let Some(request) = inner.requests.borrow_mut().pop_front() else {
        return;
    };

    inner.is_execution_in_progress.set(true);
    let weak: Weak<Inner<M, A>> = Rc::downgrade(inner);
    let final_callback = request.callback;
    session.execute_model_with_response_constraint(
        request.message.build_proto_message(),
        request.constraint,
        Rc::new(
            move |result: OptimizationGuideModelStreamingExecutionResult| {
                model_execution_callback(&weak, &final_callback, result);
            },
        ),
    );
}

/// `AIOnDeviceSession::ModelExecutionCallback`: called for each part of a
/// streamed execution. The call does nothing when the session is gone, as the
/// C++ bound `WeakPtr` does.
fn model_execution_callback<M, A>(
    weak: &Weak<Inner<M, A>>,
    final_callback: &OptimizationGuideModelExecutionResultStreamingCallback,
    mut result: OptimizationGuideModelStreamingExecutionResult,
) where
    M: MultimodalProto + MessageLite + 'static,
    A: 'static,
{
    let Some(inner) = weak.upgrade() else {
        return;
    };
    // The execution is over when there is no response (an error), or when the
    // streamed response is complete.
    let in_progress = match &result.response {
        Ok(response) => !response.is_complete,
        Err(_) => false,
    };
    inner.is_execution_in_progress.set(in_progress);
    let min_execution_time = MIN_EXECUTION_TIME_FOR_TESTING.with(Cell::get);
    if !in_progress
        && min_execution_time != TimeDelta::ZERO
        && (result.response.is_ok() || result.execution_duration > TimeDelta::ZERO)
    {
        result.execution_duration = result.execution_duration.max(min_execution_time);
    }
    // Release the strong reference, so that the callback can drop the session.
    drop(inner);

    final_callback(result);

    // The session may be gone after the callback. Then nothing else runs.
    let Some(inner) = weak.upgrade() else {
        return;
    };
    maybe_run_next_execution_request(&inner);
}
