// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `terminal_data_channel_manager`, ported from
//! `terminal_data_channel_manager_unittest.cc`. `FakeTerminalSession` of the
//! C++ is [`FakePlatform`] here, and its static state is in the fake platform
//! that each test makes.

use super::*;
use crate::test_support::FakeMessagePipe;
use chromium_proto::remoting::proto::terminal::{
    TerminalControl_RemoveTerminal, TerminalControl_ResizeTerminal, TerminalControl_TerminalInput,
};
use chromium_proto::wire::Message as _;
use remoting_base_s1::from_here;
use remoting_host_s10::terminal_session::{StartCallback, TerminalSession};
use std::collections::BTreeMap;

/// The state of one fake session, shared with the test.
struct SessionState {
    id: i32,
    output_cb: OutputCallback,
    exit_cb: ExitCallback,
    process_info_cb: ProcessInfoCallback,
    pending_start: Option<StartCallback>,
    inputs: Vec<Vec<u8>>,
    resizes: Vec<(u32, u32)>,
    is_started: bool,
    is_terminated: bool,
    is_detached: bool,
}

/// The static state of `FakeTerminalSession`.
#[derive(Default)]
struct PlatformState {
    // Every session that was created, which is active while it is alive.
    sessions: Vec<Weak<RefCell<SessionState>>>,
    terminated_ids: Vec<i32>,
    next_start_error: Option<TerminalError>,
    defer_start: bool,
    persistent_ids: Vec<i32>,
}

/// `FakeTerminalSession` and the platform that creates it.
#[derive(Clone, Default)]
struct FakePlatform {
    state: Rc<RefCell<PlatformState>>,
}

impl FakePlatform {
    /// `GetActiveSessions()`: the sessions that are alive, oldest first.
    fn active_sessions(&self) -> Vec<Rc<RefCell<SessionState>>> {
        self.state
            .borrow()
            .sessions
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }

    /// `WasTerminated(id)`.
    fn was_terminated(&self, id: i32) -> bool {
        self.state.borrow().terminated_ids.contains(&id)
    }
}

impl TerminalSessionPlatform for FakePlatform {
    fn is_supported(&self) -> bool {
        true
    }

    fn create(
        &self,
        output_cb: OutputCallback,
        exit_cb: ExitCallback,
        process_info_cb: ProcessInfoCallback,
        id: i32,
    ) -> Option<Box<dyn TerminalSession>> {
        let state = Rc::new(RefCell::new(SessionState {
            id,
            output_cb,
            exit_cb,
            process_info_cb,
            pending_start: None,
            inputs: Vec::new(),
            resizes: Vec::new(),
            is_started: false,
            is_terminated: false,
            is_detached: false,
        }));
        self.state.borrow_mut().sessions.push(Rc::downgrade(&state));
        Some(Box::new(FakeSession {
            state,
            platform: self.state.clone(),
        }))
    }

    fn get_persistent_terminal_ids(&self) -> Vec<i32> {
        self.state.borrow().persistent_ids.clone()
    }
}

/// One session that the manager owns.
struct FakeSession {
    state: Rc<RefCell<SessionState>>,
    platform: Rc<RefCell<PlatformState>>,
}

impl TerminalSession for FakeSession {
    fn start(&mut self, callback: StartCallback) {
        let next_error = self.platform.borrow_mut().next_start_error.take();
        if let Some(error) = next_error {
            callback(Err(error));
            return;
        }
        let defer = self.platform.borrow().defer_start;
        self.state.borrow_mut().pending_start = Some(callback);
        if !defer {
            complete_start(&self.state, Ok(()));
        }
    }

    fn write(&mut self, data: &[u8]) {
        self.state.borrow_mut().inputs.push(data.to_vec());
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.state.borrow_mut().resizes.push((width, height));
    }

    fn terminate(&mut self) {
        let id = {
            let mut state = self.state.borrow_mut();
            if state.is_terminated {
                return;
            }
            state.is_detached = true;
            state.is_terminated = true;
            state.id
        };
        self.platform.borrow_mut().terminated_ids.push(id);
    }

    fn detach(&mut self) {
        self.state.borrow_mut().is_detached = true;
    }
}

/// `CompleteStart()`: runs the pending start callback with `result`. As with a
/// real session, the callback is not run if the session was detached or
/// terminated.
fn complete_start(session: &Rc<RefCell<SessionState>>, result: Result<(), TerminalError>) {
    let callback = {
        let mut state = session.borrow_mut();
        let callback = state
            .pending_start
            .take()
            .expect("CompleteStart() needs a pending start");
        if state.is_detached || state.is_terminated {
            return;
        }
        state.is_started = result.is_ok();
        callback
    };
    callback(result);
}

/// `TriggerOutput()`.
fn trigger_output(session: &Rc<RefCell<SessionState>>, data: &[u8]) {
    let (cb, id) = {
        let state = session.borrow();
        (state.output_cb.clone(), state.id)
    };
    cb(id, data);
}

/// `TriggerExit()`.
fn trigger_exit(session: &Rc<RefCell<SessionState>>) {
    let (cb, id) = {
        let state = session.borrow();
        (state.exit_cb.clone(), state.id)
    };
    cb(id);
}

/// `TriggerProcessInfo()`.
fn trigger_process_info(session: &Rc<RefCell<SessionState>>, is_active: bool, name: &str) {
    let (cb, id) = {
        let state = session.borrow();
        (state.process_info_cb.clone(), state.id)
    };
    cb(id, is_active, name.as_bytes());
}

/// Returns the last message sent on `pipe`, parsed as a TerminalControl.
fn last_sent_message(pipe: &FakeMessagePipe) -> TerminalControl {
    pipe.sent_messages()
        .last()
        .and_then(|data| TerminalControl::decode(data).ok())
        .unwrap_or_default()
}

fn sent_count(pipe: &FakeMessagePipe) -> usize {
    pipe.sent_messages().len()
}

/// The outgoing channels that the manager creates, by name.
#[derive(Default)]
struct Outgoing {
    channels: BTreeMap<String, FakeMessagePipe>,
    allow: bool,
}

struct Fixture {
    queue: TaskQueue,
    platform: FakePlatform,
    outgoing: Rc<RefCell<Outgoing>>,
    manager: Option<TerminalDataChannelManager>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let platform = FakePlatform::default();
        let outgoing = Rc::new(RefCell::new(Outgoing {
            channels: BTreeMap::new(),
            allow: true,
        }));
        let create_outgoing: CreateOutgoingChannelCallback = {
            let outgoing = outgoing.clone();
            Rc::new(move |name: &str| {
                let mut outgoing = outgoing.borrow_mut();
                if !outgoing.allow {
                    return None;
                }
                let pipe = FakeMessagePipe::default();
                outgoing.channels.insert(name.to_string(), pipe.clone());
                Some(pipe.wrap())
            })
        };
        let manager = TerminalDataChannelManager::new(
            create_outgoing,
            Rc::new(platform.clone()),
            queue.clone(),
        );
        Self {
            queue,
            platform,
            outgoing,
            manager: Some(manager),
        }
    }

    fn manager(&self) -> &TerminalDataChannelManager {
        self.manager.as_ref().expect("the manager is alive")
    }

    /// Runs all the tasks that are queued.
    fn flush(&self) {
        self.queue.run_until_idle();
    }

    /// `StartManager()`: starts the manager and waits for the persistent
    /// terminals to be restored.
    fn start_manager(&self) {
        self.manager().start();
        self.flush();
    }

    /// Simulates the client opening a terminal data channel backed by `pipe`.
    fn open_incoming_channel(&self, pipe: &FakeMessagePipe) {
        self.manager()
            .on_incoming_channel("terminal-client-1", pipe.wrap());
        pipe.open_pipe();
    }

    /// The live session with the given index in creation order.
    fn session(&self, index: usize) -> Rc<RefCell<SessionState>> {
        self.platform
            .active_sessions()
            .get(index)
            .cloned()
            .expect("a session is alive")
    }

    /// `GetActiveSessions().size()`.
    fn active_count(&self) -> usize {
        self.platform.active_sessions().len()
    }
}

#[test]
fn create_terminal() {
    let f = Fixture::new();
    f.start_manager();

    let pipe = FakeMessagePipe::default();
    f.open_incoming_channel(&pipe);

    let response = last_sent_message(&pipe);
    assert!(response.has_create_response());
    assert_eq!(response.create_response().terminal_id(), 1);
    assert!(!response.create_response().has_error());
}

#[test]
fn create_terminal_failure() {
    let f = Fixture::new();
    f.start_manager();

    let error = TerminalError::new(from_here!(), Reason::PtyError, "start failed", Some(42));
    f.platform.state.borrow_mut().next_start_error = Some(error.clone());

    // The failure is reported synchronously, before the pipe has opened, so the
    // error must be queued until it does.
    let pipe = FakeMessagePipe::default();
    f.open_incoming_channel(&pipe);

    let response = last_sent_message(&pipe);
    assert!(response.has_create_response());
    assert!(!response.create_response().has_terminal_id());
    assert!(response.create_response().has_error());
    let error_proto = response.create_response().error();
    assert_eq!(
        error_proto.reason(),
        TerminalControl_CreateTerminalResponse_Error_Reason::PTY_ERROR
    );
    assert_eq!(error_proto.code(), 42);
    assert_eq!(error_proto.error_message(), "start failed");
    assert_eq!(error_proto.file_name(), error.location.file_name());
    assert_eq!(error_proto.line_number(), error.location.line_number());

    // The channel is deleted once the error has been sent.
    f.flush();
    assert!(!pipe.has_wrappers());
    assert_eq!(f.active_count(), 0);
}

#[test]
fn create_terminal_waits_for_async_start() {
    let f = Fixture::new();
    f.start_manager();
    f.platform.state.borrow_mut().defer_start = true;

    let pipe = FakeMessagePipe::default();
    f.open_incoming_channel(&pipe);

    assert_eq!(f.active_count(), 1);
    let session = f.session(0);
    assert!(session.borrow().pending_start.is_some());
    assert_eq!(sent_count(&pipe), 0);

    complete_start(&session, Ok(()));

    let response = last_sent_message(&pipe);
    assert!(response.has_create_response());
    assert_eq!(response.create_response().terminal_id(), 1);
    assert!(!response.create_response().has_error());
}

#[test]
fn create_terminal_async_failure() {
    let f = Fixture::new();
    f.start_manager();
    f.platform.state.borrow_mut().defer_start = true;

    let pipe = FakeMessagePipe::default();
    f.open_incoming_channel(&pipe);

    assert_eq!(f.active_count(), 1);
    let session = Rc::downgrade(&f.session(0));
    assert!(session
        .upgrade()
        .is_some_and(|s| s.borrow().pending_start.is_some()));

    let launch_error =
        TerminalError::new(from_here!(), Reason::LaunchFailed, "launch failed", None);
    let live = session.upgrade().expect("the session is alive");
    complete_start(&live, Err(launch_error));
    drop(live);

    let response = last_sent_message(&pipe);
    assert!(response.has_create_response());
    assert!(!response.create_response().has_terminal_id());
    assert!(response.create_response().has_error());
    assert_eq!(
        response.create_response().error().reason(),
        TerminalControl_CreateTerminalResponse_Error_Reason::LAUNCH_FAILED
    );
    assert_eq!(
        response.create_response().error().error_message(),
        "launch failed"
    );
    f.flush();
    assert!(!pipe.has_wrappers());
    assert!(session.upgrade().is_none());
    assert_eq!(f.active_count(), 0);
}

#[test]
fn destroyed_while_create_pending() {
    let mut f = Fixture::new();
    f.start_manager();
    f.platform.state.borrow_mut().defer_start = true;

    let pipe = FakeMessagePipe::default();
    f.open_incoming_channel(&pipe);
    assert_eq!(f.active_count(), 1);

    f.manager = None;
    assert_eq!(sent_count(&pipe), 0);
    assert_eq!(f.active_count(), 0);
}

#[test]
fn channel_closed_while_create_pending() {
    let f = Fixture::new();
    f.start_manager();
    f.platform.state.borrow_mut().defer_start = true;

    let pipe = FakeMessagePipe::default();
    f.open_incoming_channel(&pipe);
    assert_eq!(f.active_count(), 1);
    let session = f.session(0);

    pipe.close_pipe();
    complete_start(&session, Ok(()));

    // The terminal is left running so that it can be restored on reconnection.
    assert_eq!(sent_count(&pipe), 0);
    assert!(!f.platform.was_terminated(1));
    let manager = f
        .manager()
        .terminal_session_manager_for_tests()
        .expect("the manager is started");
    assert!(manager.get_terminal_session(1).is_some());
}

#[test]
fn messages_received_while_create_pending_are_delivered() {
    let f = Fixture::new();
    f.start_manager();
    f.platform.state.borrow_mut().defer_start = true;

    let pipe = FakeMessagePipe::default();
    f.open_incoming_channel(&pipe);
    assert_eq!(f.active_count(), 1);
    let session = f.session(0);

    // The client sends input and a resize before the terminal has started.
    let resize_msg = TerminalControl {
        control: Some(TerminalControl_ControlOneof::ResizeTerminal(
            TerminalControl_ResizeTerminal {
                width: Some(80),
                height: Some(24),
                ..Default::default()
            },
        )),
        ..Default::default()
    };
    pipe.receive_protobuf_message(&resize_msg);
    let input_msg = TerminalControl {
        control: Some(TerminalControl_ControlOneof::TerminalInput(
            TerminalControl_TerminalInput {
                input: Some("early input".to_string()),
                ..Default::default()
            },
        )),
        ..Default::default()
    };
    pipe.receive_protobuf_message(&input_msg);
    assert!(session.borrow().inputs.is_empty());
    assert!(session.borrow().resizes.is_empty());

    complete_start(&session, Ok(()));

    // The response is sent first, then the queued messages are delivered in
    // order.
    let response = last_sent_message(&pipe);
    assert!(response.has_create_response());
    assert_eq!(response.create_response().terminal_id(), 1);
    assert_eq!(session.borrow().resizes, vec![(80, 24)]);
    assert_eq!(session.borrow().inputs, vec![b"early input".to_vec()]);
}

#[test]
fn messages_received_while_create_pending_are_limited() {
    // Must match MAX_PENDING_INCOMING_MESSAGES in terminal_data_channel_manager.rs.
    const MAX_PENDING: usize = 50;

    let f = Fixture::new();
    f.start_manager();
    f.platform.state.borrow_mut().defer_start = true;

    let pipe = FakeMessagePipe::default();
    f.open_incoming_channel(&pipe);
    assert_eq!(f.active_count(), 1);
    let session = f.session(0);

    // Send one more message than can be queued before the terminal starts.
    for i in 0..=MAX_PENDING {
        let input_msg = TerminalControl {
            control: Some(TerminalControl_ControlOneof::TerminalInput(
                TerminalControl_TerminalInput {
                    input: Some(i.to_string()),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        pipe.receive_protobuf_message(&input_msg);
    }

    complete_start(&session, Ok(()));

    // Only the first MAX_PENDING are delivered, in order.
    let inputs = session.borrow().inputs.clone();
    assert_eq!(inputs.len(), MAX_PENDING);
    for (i, input) in inputs.iter().enumerate() {
        assert_eq!(input, i.to_string().as_bytes());
    }

    // Messages received after the terminal has started are not limited.
    let input_msg = TerminalControl {
        control: Some(TerminalControl_ControlOneof::TerminalInput(
            TerminalControl_TerminalInput {
                input: Some("later".to_string()),
                ..Default::default()
            },
        )),
        ..Default::default()
    };
    pipe.receive_protobuf_message(&input_msg);
    let inputs = session.borrow().inputs.clone();
    assert_eq!(inputs.len(), MAX_PENDING + 1);
    assert_eq!(inputs.last().map(Vec::as_slice), Some(&b"later"[..]));
}

#[test]
fn terminal_output() {
    let f = Fixture::new();
    f.start_manager();

    let pipe = FakeMessagePipe::default();
    f.open_incoming_channel(&pipe);
    assert_eq!(f.active_count(), 1);
    let session = f.session(0);

    trigger_output(&session, b"test output");

    assert!(sent_count(&pipe) >= 2);
    let message = last_sent_message(&pipe);
    assert!(message.has_terminal_output());
    assert_eq!(message.terminal_output().output(), "test output");
}

#[test]
fn terminal_output_keeps_non_utf8_bytes() {
    let f = Fixture::new();
    f.start_manager();

    let pipe = FakeMessagePipe::default();
    f.open_incoming_channel(&pipe);
    let session = f.session(0);

    // Bytes that are not UTF-8 are sent as they are.
    trigger_output(&session, &[0xff, b'a', 0x80]);

    let sent = pipe.sent_messages().last().cloned().unwrap_or_default();
    let mut expected = Vec::new();
    expected.extend_from_slice(&[0x22, 0x05, 0x0a, 0x03, 0xff, b'a', 0x80]);
    assert_eq!(sent, expected);
}

#[test]
fn terminal_input_and_resize() {
    let f = Fixture::new();
    f.start_manager();

    let pipe = FakeMessagePipe::default();
    f.open_incoming_channel(&pipe);
    assert_eq!(f.active_count(), 1);
    let session = f.session(0);

    let input_msg = TerminalControl {
        control: Some(TerminalControl_ControlOneof::TerminalInput(
            TerminalControl_TerminalInput {
                input: Some("test input".to_string()),
                ..Default::default()
            },
        )),
        ..Default::default()
    };
    pipe.receive_protobuf_message(&input_msg);
    assert_eq!(
        session.borrow().inputs.last().map(Vec::as_slice),
        Some(&b"test input"[..])
    );

    let resize_msg = TerminalControl {
        control: Some(TerminalControl_ControlOneof::ResizeTerminal(
            TerminalControl_ResizeTerminal {
                width: Some(80),
                height: Some(24),
                ..Default::default()
            },
        )),
        ..Default::default()
    };
    pipe.receive_protobuf_message(&resize_msg);
    assert_eq!(session.borrow().resizes.last().copied(), Some((80, 24)));
}

#[test]
fn process_info() {
    let f = Fixture::new();
    f.start_manager();

    let pipe = FakeMessagePipe::default();
    f.open_incoming_channel(&pipe);
    assert_eq!(f.active_count(), 1);
    let session = f.session(0);

    trigger_process_info(&session, true, "vim");

    assert!(sent_count(&pipe) >= 2);
    let message = last_sent_message(&pipe);
    assert!(message.has_process_info());
    assert_eq!(message.process_info().process_name(), "vim");
    assert!(message.process_info().is_active());
}

#[test]
fn remove_request() {
    let f = Fixture::new();
    f.start_manager();

    let pipe = FakeMessagePipe::default();
    f.open_incoming_channel(&pipe);
    assert_eq!(f.active_count(), 1);

    let remove_msg = TerminalControl {
        control: Some(TerminalControl_ControlOneof::RemoveRequest(
            TerminalControl_RemoveTerminal::default(),
        )),
        ..Default::default()
    };
    pipe.receive_protobuf_message(&remove_msg);

    assert_eq!(f.active_count(), 0);
}

#[test]
fn terminal_exited() {
    let f = Fixture::new();
    f.start_manager();

    let pipe = FakeMessagePipe::default();
    f.open_incoming_channel(&pipe);
    assert_eq!(f.active_count(), 1);
    let session = f.session(0);

    trigger_exit(&session);

    assert!(sent_count(&pipe) >= 2);
    assert!(last_sent_message(&pipe).has_close_terminal());
}

#[test]
fn restore_terminals() {
    let f = Fixture::new();
    f.platform.state.borrow_mut().persistent_ids = vec![1, 2];
    f.start_manager();

    let (pipe1, pipe2) = {
        let outgoing = f.outgoing.borrow();
        assert_eq!(outgoing.channels.len(), 2);
        (
            outgoing.channels["terminal-1"].clone(),
            outgoing.channels["terminal-2"].clone(),
        )
    };

    pipe1.open_pipe();
    pipe2.open_pipe();

    let response1 = last_sent_message(&pipe1);
    assert!(response1.has_create_response());
    assert_eq!(response1.create_response().terminal_id(), 1);

    let response2 = last_sent_message(&pipe2);
    assert!(response2.has_create_response());
    assert_eq!(response2.create_response().terminal_id(), 2);
}

#[test]
fn restore_terminals_when_channel_cannot_be_created() {
    let f = Fixture::new();
    f.platform.state.borrow_mut().persistent_ids = vec![1];
    f.outgoing.borrow_mut().allow = false;
    f.start_manager();

    // The terminal is still restored, even though there is no channel for it.
    assert!(f.outgoing.borrow().channels.is_empty());
    let manager = f
        .manager()
        .terminal_session_manager_for_tests()
        .expect("the manager is started");
    assert!(manager.get_terminal_session(1).is_some());
}

#[test]
fn agent_status() {
    let f = Fixture::new();
    f.start_manager();

    // The ID assigned to the first terminal created by the manager.
    const TERMINAL_ID: i32 = 1;
    // An ID that does not correspond to any terminal.
    const UNKNOWN_TERMINAL_ID: i32 = 99;

    let status = TerminalControl_AgentInfo {
        agent_state: Some(TerminalControl_AgentInfo_AgentState::TOOL_USE),
        conversation_title: Some("My Title".to_string()),
        ..Default::default()
    };

    // Ignored before terminal 1 is created.
    f.manager().set_agent_status(TERMINAL_ID, &status);

    let pipe = FakeMessagePipe::default();
    f.open_incoming_channel(&pipe);
    assert_eq!(sent_count(&pipe), 1);

    // Ignored for an unknown terminal ID.
    f.manager().set_agent_status(UNKNOWN_TERMINAL_ID, &status);
    assert_eq!(sent_count(&pipe), 1);

    // Ignored when agent_state is UNSPECIFIED and conversation_title is unset.
    let empty_status = TerminalControl_AgentInfo {
        agent_state: Some(TerminalControl_AgentInfo_AgentState::UNSPECIFIED),
        ..Default::default()
    };
    f.manager().set_agent_status(TERMINAL_ID, &empty_status);
    assert_eq!(sent_count(&pipe), 1);

    // Forwarded when both agent_state and conversation_title are set.
    f.manager().set_agent_status(TERMINAL_ID, &status);
    assert_eq!(sent_count(&pipe), 2);
    let message = last_sent_message(&pipe);
    assert!(message.has_agent_info());
    assert_eq!(
        message.agent_info().agent_state(),
        TerminalControl_AgentInfo_AgentState::TOOL_USE
    );
    assert_eq!(message.agent_info().conversation_title(), "My Title");

    // Forwarded when only agent_state is set.
    let state_only = TerminalControl_AgentInfo {
        agent_state: Some(TerminalControl_AgentInfo_AgentState::WORKING),
        ..Default::default()
    };
    f.manager().set_agent_status(TERMINAL_ID, &state_only);
    assert_eq!(sent_count(&pipe), 3);
    let message = last_sent_message(&pipe);
    assert!(message.has_agent_info());
    assert_eq!(
        message.agent_info().agent_state(),
        TerminalControl_AgentInfo_AgentState::WORKING
    );
    assert!(!message.agent_info().has_conversation_title());

    // Forwarded when only conversation_title is set.
    let title_only = TerminalControl_AgentInfo {
        conversation_title: Some("Title Only".to_string()),
        ..Default::default()
    };
    f.manager().set_agent_status(TERMINAL_ID, &title_only);
    assert_eq!(sent_count(&pipe), 4);
    let message = last_sent_message(&pipe);
    assert!(message.has_agent_info());
    assert!(!message.agent_info().has_agent_state());
    assert_eq!(message.agent_info().conversation_title(), "Title Only");

    // Ignored after terminal 1 is closed.
    let remove_msg = TerminalControl {
        control: Some(TerminalControl_ControlOneof::RemoveRequest(
            TerminalControl_RemoveTerminal::default(),
        )),
        ..Default::default()
    };
    pipe.receive_protobuf_message(&remove_msg);
    f.manager().set_agent_status(TERMINAL_ID, &status);
    assert_eq!(sent_count(&pipe), 4);
}
