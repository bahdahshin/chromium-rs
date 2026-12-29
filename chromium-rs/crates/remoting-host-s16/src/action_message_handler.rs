// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/action_message_handler.{h,cc}`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use chromium_proto::remoting::proto::action::{
    ActionRequest, ActionRequest_Action, ActionResponse, ActionResponse_ProtocolErrorType,
    ActionResponse_ReturnCode,
};
use remoting_base_s2::protocol::message_pipe::MessagePipe;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_base_s6::named_message_pipe_handler::{
    NamedMessagePipeHandler, NamedMessagePipeHooks,
};
use remoting_host_s1::action_executor::ActionExecutor;
use remoting_protocol_s4::message_serialization::parse_message;

/// `kActionDataChannelPrefix`.
pub const ACTION_DATA_CHANNEL_PREFIX: &str = "actions";

/// The state that `ActionMessageHandler` keeps beside the pipe.
pub struct ActionMessageHooks {
    action_executor: RefCell<Box<dyn ActionExecutor>>,
    supported_actions: HashSet<ActionRequest_Action>,
}

impl NamedMessagePipeHooks for ActionMessageHooks {
    fn on_incoming_message(
        &self,
        handler: &NamedMessagePipeHandler<Self>,
        message: Box<CompoundBuffer>,
    ) {
        let request: Option<Box<ActionRequest>> = parse_message::<ActionRequest>(&message);
        let mut response = ActionResponse {
            request_id: Some(request.as_ref().map_or(0, |r| r.request_id())),
            ..Default::default()
        };
        match request.as_deref() {
            None => {
                response.code = Some(ActionResponse_ReturnCode::PROTOCOL_ERROR);
                response.protocol_error_type =
                    Some(ActionResponse_ProtocolErrorType::INVALID_MESSAGE_ERROR);
            }
            Some(request) if !request.has_action() => {
                response.code = Some(ActionResponse_ReturnCode::PROTOCOL_ERROR);
                response.protocol_error_type =
                    Some(ActionResponse_ProtocolErrorType::INVALID_ACTION_ERROR);
            }
            Some(request) if !self.supported_actions.contains(&request.action()) => {
                response.code = Some(ActionResponse_ReturnCode::PROTOCOL_ERROR);
                response.protocol_error_type =
                    Some(ActionResponse_ProtocolErrorType::UNSUPPORTED_ACTION_ERROR);
            }
            Some(request) => {
                self.action_executor.borrow_mut().execute_action(request);
                response.code = Some(ActionResponse_ReturnCode::ACTION_SUCCESS);
            }
        }
        handler.send(&response, Box::new(|| {}));
    }
}

/// `ActionMessageHandler`: a named message pipe that runs the actions of the
/// client's action requests and answers each one.
pub struct ActionMessageHandler {
    handler: Rc<NamedMessagePipeHandler<ActionMessageHooks>>,
}

impl ActionMessageHandler {
    /// Creates the handler on `pipe`. The `action_executor` is required, as in
    /// the C++ constructor; `actions` are the actions the handler accepts.
    pub fn new(
        name: &str,
        actions: &[ActionRequest_Action],
        pipe: Box<dyn MessagePipe<CompoundBuffer>>,
        action_executor: Box<dyn ActionExecutor>,
    ) -> Self {
        let hooks = ActionMessageHooks {
            action_executor: RefCell::new(action_executor),
            supported_actions: actions.iter().copied().collect(),
        };
        Self {
            handler: NamedMessagePipeHandler::new(name, pipe, hooks),
        }
    }

    /// The underlying named pipe handler.
    pub fn handler(&self) -> &Rc<NamedMessagePipeHandler<ActionMessageHooks>> {
        &self.handler
    }
}
