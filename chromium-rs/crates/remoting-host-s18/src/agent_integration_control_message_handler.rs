// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/agent_integration_control_message_handler.{h,cc}`.
//!
//! [`AgentIntegrationControlMessageHandler`] is the message handler of the
//! `agent-integration-control` data channel. It answers the queries of the
//! client about agent integration, and sets it, through the configurator.
//!
//! The configurator replies with a callback. The callback holds a `Weak` to
//! the handler, as the C++ holds a `WeakPtr`. A reply that comes after the
//! pipe was closed sends nothing, since the C++ handler is deleted then.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::agent_integration_control::{
    AgentIntegrationControl, AgentIntegrationControl_MessageOneof,
    AgentIntegrationControl_QueryStateResponse, AgentIntegrationControl_SetStateResponse,
};
use remoting_base_s2::protocol::message_pipe::MessagePipe;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_base_s6::named_message_pipe_handler::{
    NamedMessagePipeHandler, NamedMessagePipeHooks,
};
use remoting_host_s2::agent_integration_configurator::AgentIntegrationConfigurator;
use remoting_protocol_s4::message_serialization::parse_message;

/// The pipe that the hooks use.
type Pipe = NamedMessagePipeHandler<Hooks>;

/// The hooks of the pipe: the derived part of the C++ class.
pub struct Hooks {
    configurator: RefCell<Box<dyn AgentIntegrationConfigurator>>,
    /// The handler that owns the pipe, for the replies of the configurator.
    handler: Weak<AgentIntegrationControlMessageHandler>,
}

impl NamedMessagePipeHooks for Hooks {
    /// `OnConnected()`. The C++ only logs here, so nothing is done.
    fn on_connected(&self, _handler: &NamedMessagePipeHandler<Self>) {}

    /// `OnDisconnecting()`. The C++ only logs here, so nothing is done.
    fn on_disconnecting(&self, _handler: &NamedMessagePipeHandler<Self>) {}

    /// `OnIncomingMessage()`.
    fn on_incoming_message(
        &self,
        _handler: &NamedMessagePipeHandler<Self>,
        message: Box<CompoundBuffer>,
    ) {
        let Some(control_message) = parse_message::<AgentIntegrationControl>(&message) else {
            // The C++ logs an error for a message that does not parse.
            return;
        };
        if control_message.has_query_state_request() {
            let handler = self.handler.clone();
            let callback: Box<dyn FnOnce(bool)> = Box::new(move |enabled| {
                if let Some(handler) = handler.upgrade() {
                    handler.on_is_agent_integration_enabled_result(enabled);
                }
            });
            self.configurator
                .borrow_mut()
                .is_agent_integration_enabled(callback);
        } else if control_message.has_set_state_request() {
            let request = control_message.set_state_request();
            if !request.has_enabled() {
                // The C++ logs an error: the enabled field is missing.
                return;
            }
            let enabled = request.enabled();
            let handler = self.handler.clone();
            let callback: Box<dyn FnOnce(bool)> = Box::new(move |success| {
                if let Some(handler) = handler.upgrade() {
                    handler.on_set_agent_integration_enabled_result(success);
                }
            });
            self.configurator
                .borrow_mut()
                .set_agent_integration_enabled(enabled, callback);
        }
        // Any other message is an error in the C++, which is logged.
    }
}

/// `AgentIntegrationControlMessageHandler`.
pub struct AgentIntegrationControlMessageHandler {
    pipe: Rc<Pipe>,
}

impl AgentIntegrationControlMessageHandler {
    /// `kDataChannelName`.
    pub const DATA_CHANNEL_NAME: &'static str = "agent-integration-control";

    /// The constructor. The pipe is started with the handler as its event
    /// handler. The caller must keep the returned `Rc`.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `name` is not [`Self::DATA_CHANNEL_NAME`].
    pub fn new(
        agent_integration_configurator: Box<dyn AgentIntegrationConfigurator>,
        name: &str,
        pipe: Box<dyn MessagePipe<CompoundBuffer>>,
    ) -> Rc<Self> {
        debug_assert_eq!(Self::DATA_CHANNEL_NAME, name);
        Rc::new_cyclic(|weak: &Weak<Self>| Self {
            pipe: NamedMessagePipeHandler::new(
                name,
                pipe,
                Hooks {
                    configurator: RefCell::new(agent_integration_configurator),
                    handler: weak.clone(),
                },
            ),
        })
    }

    /// `connected()`: whether the pipe is open.
    pub fn connected(&self) -> bool {
        self.pipe.connected()
    }

    /// `OnIsAgentIntegrationEnabledResult()`: sends the answer to the query.
    fn on_is_agent_integration_enabled_result(&self, enabled: bool) {
        if !self.pipe.connected() {
            // The C++ handler is deleted when the pipe closes, so nothing is sent.
            return;
        }
        let message = AgentIntegrationControl {
            message: Some(AgentIntegrationControl_MessageOneof::QueryStateResponse(
                AgentIntegrationControl_QueryStateResponse {
                    enabled: Some(enabled),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        self.pipe.send(&message, Box::new(|| {}));
    }

    /// `OnSetAgentIntegrationEnabledResult()`: sends whether the change worked.
    fn on_set_agent_integration_enabled_result(&self, success: bool) {
        if !self.pipe.connected() {
            // See `on_is_agent_integration_enabled_result()`.
            return;
        }
        let message = AgentIntegrationControl {
            message: Some(AgentIntegrationControl_MessageOneof::SetStateResponse(
                AgentIntegrationControl_SetStateResponse {
                    success: Some(success),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        self.pipe.send(&message, Box::new(|| {}));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_proto::remoting::proto::agent_integration_control::{
        AgentIntegrationControl, AgentIntegrationControl_MessageOneof,
        AgentIntegrationControl_QueryStateRequest, AgentIntegrationControl_SetStateRequest,
    };
    use chromium_proto::wire::Message;
    use remoting_host_s2::agent_integration_configurator::{
        AgentIntegrationConfigurator, IsAgentIntegrationEnabledCallback,
        SetAgentIntegrationEnabledCallback,
    };

    use remoting_base_s4::compound_buffer::CompoundBuffer;

    use super::AgentIntegrationControlMessageHandler;
    use crate::test_support::FakeMessagePipe;

    /// What the fake configurator was asked, and what it answers. The answers
    /// are given at once, as a callback that runs synchronously.
    #[derive(Default)]
    struct ConfiguratorState {
        enabled_answer: bool,
        set_answer: bool,
        query_calls: usize,
        set_calls: Vec<bool>,
    }

    struct FakeConfigurator {
        state: Rc<RefCell<ConfiguratorState>>,
    }

    impl AgentIntegrationConfigurator for FakeConfigurator {
        fn is_agent_integration_enabled(&mut self, callback: IsAgentIntegrationEnabledCallback) {
            let answer = {
                let mut state = self.state.borrow_mut();
                state.query_calls += 1;
                state.enabled_answer
            };
            callback(answer);
        }

        fn set_agent_integration_enabled(
            &mut self,
            enabled: bool,
            callback: SetAgentIntegrationEnabledCallback,
        ) {
            let answer = {
                let mut state = self.state.borrow_mut();
                state.set_calls.push(enabled);
                state.set_answer
            };
            callback(answer);
        }
    }

    struct Fixture {
        pipe: FakeMessagePipe,
        configurator: Rc<RefCell<ConfiguratorState>>,
        // The handler is kept alive by the test, since the pipe holds only a Weak.
        _handler: Rc<AgentIntegrationControlMessageHandler>,
    }

    fn setup(enabled_answer: bool, set_answer: bool) -> Fixture {
        let pipe = FakeMessagePipe::default();
        let configurator = Rc::new(RefCell::new(ConfiguratorState {
            enabled_answer,
            set_answer,
            ..Default::default()
        }));
        let handler = AgentIntegrationControlMessageHandler::new(
            Box::new(FakeConfigurator {
                state: configurator.clone(),
            }),
            AgentIntegrationControlMessageHandler::DATA_CHANNEL_NAME,
            pipe.wrap(),
        );
        pipe.open_pipe();
        Fixture {
            pipe,
            configurator,
            _handler: handler,
        }
    }

    /// Decodes the first message that was sent. An invalid message decodes to
    /// the default, which fails the checks of the test.
    fn parse(sent: &[Vec<u8>]) -> AgentIntegrationControl {
        sent.first()
            .and_then(|data| AgentIntegrationControl::decode(data).ok())
            .unwrap_or_default()
    }

    #[test]
    fn data_channel_name() {
        assert_eq!(
            AgentIntegrationControlMessageHandler::DATA_CHANNEL_NAME,
            "agent-integration-control"
        );
    }

    #[test]
    fn query_state_enabled() {
        let fixture = setup(true, false);
        let request = AgentIntegrationControl {
            message: Some(AgentIntegrationControl_MessageOneof::QueryStateRequest(
                AgentIntegrationControl_QueryStateRequest::default(),
            )),
            ..Default::default()
        };
        fixture.pipe.receive_protobuf_message(&request);

        let sent = fixture.pipe.sent_messages();
        assert_eq!(sent.len(), 1);
        let response = parse(&sent);
        assert!(response.has_query_state_response());
        assert!(response.query_state_response().enabled());
    }

    #[test]
    fn query_state_disabled() {
        let fixture = setup(false, false);
        let request = AgentIntegrationControl {
            message: Some(AgentIntegrationControl_MessageOneof::QueryStateRequest(
                AgentIntegrationControl_QueryStateRequest::default(),
            )),
            ..Default::default()
        };
        fixture.pipe.receive_protobuf_message(&request);

        let sent = fixture.pipe.sent_messages();
        assert_eq!(sent.len(), 1);
        let response = parse(&sent);
        assert!(response.has_query_state_response());
        assert!(!response.query_state_response().enabled());
    }

    fn set_state(enabled: Option<bool>) -> AgentIntegrationControl {
        AgentIntegrationControl {
            message: Some(AgentIntegrationControl_MessageOneof::SetStateRequest(
                AgentIntegrationControl_SetStateRequest {
                    enabled,
                    ..Default::default()
                },
            )),
            ..Default::default()
        }
    }

    #[test]
    fn set_state_enable_success() {
        let fixture = setup(false, true);
        fixture
            .pipe
            .receive_protobuf_message(&set_state(Some(true)));

        assert_eq!(fixture.configurator.borrow().set_calls, vec![true]);
        let sent = fixture.pipe.sent_messages();
        assert_eq!(sent.len(), 1);
        let response = parse(&sent);
        assert!(response.has_set_state_response());
        assert!(response.set_state_response().success());
    }

    #[test]
    fn set_state_disable_success() {
        let fixture = setup(true, true);
        fixture
            .pipe
            .receive_protobuf_message(&set_state(Some(false)));

        assert_eq!(fixture.configurator.borrow().set_calls, vec![false]);
        let sent = fixture.pipe.sent_messages();
        assert_eq!(sent.len(), 1);
        let response = parse(&sent);
        assert!(response.has_set_state_response());
        assert!(response.set_state_response().success());
    }

    #[test]
    fn set_state_enable_failure() {
        let fixture = setup(false, false);
        fixture
            .pipe
            .receive_protobuf_message(&set_state(Some(true)));

        assert_eq!(fixture.configurator.borrow().set_calls, vec![true]);
        let sent = fixture.pipe.sent_messages();
        assert_eq!(sent.len(), 1);
        let response = parse(&sent);
        assert!(response.has_set_state_response());
        assert!(!response.set_state_response().success());
    }

    #[test]
    fn set_state_missing_enabled_field() {
        let fixture = setup(false, true);
        fixture.pipe.receive_protobuf_message(&set_state(None));

        assert!(fixture.configurator.borrow().set_calls.is_empty());
        assert!(fixture.pipe.sent_messages().is_empty());
    }

    #[test]
    fn unrecognized_message_is_ignored() {
        let fixture = setup(true, true);
        fixture
            .pipe
            .receive_protobuf_message(&AgentIntegrationControl::default());

        assert_eq!(fixture.configurator.borrow().query_calls, 0);
        assert!(fixture.pipe.sent_messages().is_empty());
    }

    #[test]
    fn malformed_message_is_ignored() {
        let fixture = setup(true, true);
        let mut buffer = CompoundBuffer::new();
        buffer.append_copy_of(b"\xff\xff\xff\xff\xff");
        fixture.pipe.receive(Box::new(buffer));

        assert_eq!(fixture.configurator.borrow().query_calls, 0);
        assert!(fixture.pipe.sent_messages().is_empty());
    }
}
