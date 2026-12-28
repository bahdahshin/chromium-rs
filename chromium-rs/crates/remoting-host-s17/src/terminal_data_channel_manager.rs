// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/terminal_data_channel_manager.{h,cc}`.
//!
//! The manager owns the terminal sessions of one client connection, and one
//! data channel per terminal. The channel is named `terminal-<id>`.
//!
//! Differences from the C++:
//! - The manager is single-threaded: it is an `Rc`-based handle, and its
//!   callbacks hold `Weak` pointers to its state. The C++ sequence checks are
//!   therefore not needed, and are left out.
//! - The C++ `DeleteSoon()` calls are posted on the [`TaskQueue`] that the
//!   manager is given.
//! - Terminal output and process names are bytes in the C++ and in the
//!   callbacks, but the generated `TerminalControl` keeps `string` fields as
//!   `String`. A message with terminal output or a process name is therefore
//!   encoded here, field by field, with the same wire format as the C++, so
//!   that non-UTF-8 bytes are passed on unchanged.
//! - `ParseMessage` is [`remoting_protocol_s4::message_serialization::parse_message`],
//!   which reads a `string` field as UTF-8. A client message whose input is
//!   not UTF-8 is therefore dropped as a whole.
//! - The `channel_name` argument of `OnIncomingChannel` is not used, as in the
//!   C++.
//! - Log output is left out.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_proto::remoting::proto::terminal::{
    TerminalControl, TerminalControl_AgentInfo, TerminalControl_AgentInfo_AgentState,
    TerminalControl_CloseTerminal, TerminalControl_ControlOneof,
    TerminalControl_CreateTerminalResponse, TerminalControl_CreateTerminalResponse_Error,
    TerminalControl_CreateTerminalResponse_Error_Reason,
    TerminalControl_CreateTerminalResponse_ResultOneof,
};
use remoting_base_s2::protocol::message_pipe::{MessageLite, MessagePipe, MessagePipeEventHandler};
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_host_s10::terminal_session::TerminalSessionPlatform;
use remoting_host_s14::terminal_session_manager::{RestoredCallback, TerminalSessionManager};
use remoting_host_s6::terminal_error::{Reason, TerminalError};
use remoting_protocol_s4::message_serialization::parse_message;

pub use remoting_host_s10::terminal_session::{ExitCallback, OutputCallback, ProcessInfoCallback};

/// Prefix of the names of terminal data channels (`kChannelPrefix`).
pub const CHANNEL_PREFIX: &str = "terminal-";

/// The maximum number of messages to queue for a terminal data channel while
/// waiting for its terminal to be created. Further messages are dropped.
const MAX_PENDING_INCOMING_MESSAGES: usize = 50;

/// `CreateOutgoingChannelCallback`: creates an outgoing data channel with the
/// given name. Returns `None` if the channel cannot be created.
pub type CreateOutgoingChannelCallback =
    Rc<dyn Fn(&str) -> Option<Box<dyn MessagePipe<CompoundBuffer>>>>;

/// Callback for the messages that a channel receives once it is attached.
type MessageCallback = Rc<dyn Fn(Box<CompoundBuffer>)>;

/// A message that the manager sends to a client on a terminal data channel.
enum OutgoingMessage {
    /// A message with no `string` field that holds data.
    Control(TerminalControl),
    /// A `TerminalControl` with `terminal_output` set, with the output bytes.
    TerminalOutput(Vec<u8>),
    /// A `TerminalControl` with `process_info` set.
    ProcessInfo { name: Vec<u8>, is_active: bool },
}

impl MessageLite for OutgoingMessage {
    fn serialize_to(&self, out: &mut Vec<u8>) {
        match self {
            Self::Control(message) => message.serialize_to(out),
            Self::TerminalOutput(data) => {
                let mut inner = Vec::new();
                push_bytes_field(&mut inner, 1, data);
                push_bytes_field(out, 4, &inner);
            }
            Self::ProcessInfo { name, is_active } => {
                let mut inner = Vec::new();
                push_bytes_field(&mut inner, 1, name);
                push_varint_field(&mut inner, 2, u64::from(*is_active));
                push_bytes_field(out, 5, &inner);
            }
        }
    }
}

/// Appends a base-128 varint.
fn push_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

/// Appends the tag of a field: the field number and the wire type.
fn push_tag(out: &mut Vec<u8>, field: u32, wire_type: u8) {
    push_varint(out, (u64::from(field) << 3) | u64::from(wire_type));
}

/// Appends a length-delimited field.
fn push_bytes_field(out: &mut Vec<u8>, field: u32, data: &[u8]) {
    push_tag(out, field, 2);
    push_varint(out, data.len() as u64);
    out.extend_from_slice(data);
}

/// Appends a varint field.
fn push_varint_field(out: &mut Vec<u8>, field: u32, value: u64) {
    push_tag(out, field, 0);
    push_varint(out, value);
}

/// Maps a reason of [`TerminalError`] to the reason in the proto
/// (`ToProtoReason`).
fn to_proto_reason(reason: Reason) -> TerminalControl_CreateTerminalResponse_Error_Reason {
    match reason {
        Reason::InternalError => {
            TerminalControl_CreateTerminalResponse_Error_Reason::INTERNAL_ERROR
        }
        Reason::Busy => TerminalControl_CreateTerminalResponse_Error_Reason::BUSY,
        Reason::PtyError => TerminalControl_CreateTerminalResponse_Error_Reason::PTY_ERROR,
        Reason::TmuxMissing => TerminalControl_CreateTerminalResponse_Error_Reason::TMUX_MISSING,
        Reason::LaunchFailed => TerminalControl_CreateTerminalResponse_Error_Reason::LAUNCH_FAILED,
    }
}

/// Builds the create-terminal error that is sent to the client
/// (`SetCreateTerminalError`).
fn create_terminal_error(error: &TerminalError) -> TerminalControl_CreateTerminalResponse_Error {
    let mut proto_error = TerminalControl_CreateTerminalResponse_Error {
        reason: Some(to_proto_reason(error.reason)),
        error_message: Some(error.message.clone()),
        ..Default::default()
    };
    if let Some(code) = error.system_error_code {
        proto_error.code = Some(code);
    }
    // A default location has no file name (and an invalid line number), so the
    // location is reported only when it has a file name.
    let file_name = error.location.file_name();
    if !file_name.is_empty() {
        proto_error.file_name = Some(file_name.to_string());
        proto_error.line_number = Some(error.location.line_number());
    }
    proto_error
}

/// A `TerminalControl` with the create-terminal response `result`.
fn create_response(result: TerminalControl_CreateTerminalResponse_ResultOneof) -> TerminalControl {
    TerminalControl {
        control: Some(TerminalControl_ControlOneof::CreateResponse(
            TerminalControl_CreateTerminalResponse {
                result: Some(result),
                ..Default::default()
            },
        )),
        ..Default::default()
    }
}

/// Wraps the MessagePipe for a single terminal data channel. Messages sent
/// before the pipe has opened are queued and sent once it does.
struct TerminalDataChannel {
    task_queue: TaskQueue,
    pipe: RefCell<Box<dyn MessagePipe<CompoundBuffer>>>,
    state: RefCell<ChannelState>,
}

#[derive(Default)]
struct ChannelState {
    on_message: Option<MessageCallback>,
    on_closed: Option<Box<dyn FnOnce()>>,
    is_open: bool,
    is_closed: bool,
    self_owned: bool,
    deletion_pending: bool,
    // Keeps a self-owned channel alive until it is deleted. Set only while
    // `self_owned` is true.
    keep_alive: Option<Rc<TerminalDataChannel>>,
    // Messages passed to send() before the pipe opened, with their callbacks.
    pending_outgoing: Vec<(OutgoingMessage, Box<dyn FnOnce()>)>,
    // Messages received before attach() was called, up to
    // MAX_PENDING_INCOMING_MESSAGES.
    pending_incoming: Vec<CompoundBuffer>,
}

impl TerminalDataChannel {
    /// Creates the channel and starts `pipe` with the channel as its handler.
    fn new(pipe: Box<dyn MessagePipe<CompoundBuffer>>, task_queue: TaskQueue) -> Rc<Self> {
        let channel = Rc::new(Self {
            task_queue,
            pipe: RefCell::new(pipe),
            state: RefCell::new(ChannelState::default()),
        });
        let weak: Weak<Self> = Rc::downgrade(&channel);
        let handler: Weak<dyn MessagePipeEventHandler<CompoundBuffer>> = weak;
        channel.pipe.borrow_mut().start(handler);
        channel
    }

    /// Sends `message` on `channel`, which then deletes itself once the message
    /// has been sent. If the pipe closes before the message can be sent, the
    /// message is dropped and `channel` deletes itself then instead.
    fn send_and_close(channel: Rc<Self>, message: OutgoingMessage) {
        let is_closed = {
            let mut state = channel.state.borrow_mut();
            state.self_owned = true;
            state.keep_alive = Some(channel.clone());
            state.is_closed
        };
        if is_closed {
            channel.delete_self_soon();
            return;
        }
        let weak = Rc::downgrade(&channel);
        channel.send(
            message,
            Box::new(move || {
                if let Some(channel) = weak.upgrade() {
                    channel.delete_self_soon();
                }
            }),
        );
    }

    /// Sets the callbacks to run when a message is received or the pipe closes.
    /// Messages received before this is called (up to
    /// MAX_PENDING_INCOMING_MESSAGES) are passed to `on_message` now, in the
    /// order they were received. If the pipe has already closed, `on_closed` is
    /// run immediately, after any queued messages.
    fn attach(&self, on_message: MessageCallback, on_closed: Box<dyn FnOnce()>) {
        self.state.borrow_mut().on_message = Some(on_message.clone());
        let pending = std::mem::take(&mut self.state.borrow_mut().pending_incoming);
        for message in pending {
            on_message(Box::new(message));
        }
        let is_closed = self.state.borrow().is_closed;
        if is_closed {
            on_closed();
        } else {
            self.state.borrow_mut().on_closed = Some(on_closed);
        }
    }

    /// Sends `message`, or queues it until the pipe opens. `done` runs once the
    /// message has been sent.
    fn send(&self, message: OutgoingMessage, done: Box<dyn FnOnce()>) {
        let is_open = self.state.borrow().is_open;
        if !is_open {
            self.state
                .borrow_mut()
                .pending_outgoing
                .push((message, done));
            return;
        }
        // The state is not borrowed while the pipe runs, since `done` may call
        // back into the channel.
        self.pipe.borrow_mut().send(&message, done);
    }

    fn is_closed(&self) -> bool {
        self.state.borrow().is_closed
    }

    /// Deletes a self-owned channel once the current call has returned. Posts
    /// the release of the owning reference on the task queue.
    fn delete_self_soon(&self) {
        let owner = {
            let mut state = self.state.borrow_mut();
            if state.deletion_pending {
                return;
            }
            state.deletion_pending = true;
            state.keep_alive.take()
        };
        if let Some(owner) = owner {
            self.task_queue.post(move || drop(owner));
        }
    }
}

impl MessagePipeEventHandler<CompoundBuffer> for TerminalDataChannel {
    fn on_message_pipe_open(&self) {
        self.state.borrow_mut().is_open = true;
        let pending = std::mem::take(&mut self.state.borrow_mut().pending_outgoing);
        for (message, done) in pending {
            self.pipe.borrow_mut().send(&message, done);
        }
    }

    fn on_message_received(&self, message: Box<CompoundBuffer>) {
        let on_message = self.state.borrow().on_message.clone();
        if let Some(on_message) = on_message {
            on_message(message);
            return;
        }
        // The terminal may still be starting. Hold on to the message until
        // attach() is called, so that early input or resizes are not lost.
        let mut state = self.state.borrow_mut();
        if state.pending_incoming.len() < MAX_PENDING_INCOMING_MESSAGES {
            state.pending_incoming.push(*message);
        }
    }

    fn on_message_pipe_closed(&self) {
        let (on_closed, self_owned) = {
            let mut state = self.state.borrow_mut();
            state.is_open = false;
            state.is_closed = true;
            // The callbacks of the dropped messages are not run.
            state.pending_outgoing.clear();
            (state.on_closed.take(), state.self_owned)
        };
        if self_owned {
            self.delete_self_soon();
        } else if let Some(on_closed) = on_closed {
            on_closed();
        }
    }
}

/// The state of a [`TerminalDataChannelManager`], shared with its handle. The
/// callbacks hold a `Weak` to it.
type Shared = Rc<RefCell<State>>;

/// The state of the manager. The channels are declared before the terminal
/// session manager, so that the channels are dropped first, as in the C++.
struct State {
    create_outgoing_channel: CreateOutgoingChannelCallback,
    platform: Rc<dyn TerminalSessionPlatform>,
    task_queue: TaskQueue,
    channels: BTreeMap<i32, Rc<TerminalDataChannel>>,
    terminal_session_manager: Option<Rc<TerminalSessionManager>>,
}

/// A weak pointer to a [`TerminalDataChannelManager`]. It is `WeakPtr` in the
/// C++.
#[derive(Clone)]
pub struct WeakTerminalDataChannelManager(Weak<RefCell<State>>);

impl WeakTerminalDataChannelManager {
    /// Returns the manager, or `None` if it has been dropped.
    pub fn upgrade(&self) -> Option<TerminalDataChannelManager> {
        self.0
            .upgrade()
            .map(|state| TerminalDataChannelManager { state })
    }
}

/// Owns the terminal sessions for a single client connection, and the
/// per-terminal data channels (named with [`CHANNEL_PREFIX`]) used to
/// communicate with the client about them.
pub struct TerminalDataChannelManager {
    state: Shared,
}

impl TerminalDataChannelManager {
    /// Creates a manager. `create_outgoing_channel` opens the channels of the
    /// restored terminals, `platform` creates the terminal sessions, and
    /// `task_queue` runs the restoration and the deferred deletions.
    pub fn new(
        create_outgoing_channel: CreateOutgoingChannelCallback,
        platform: Rc<dyn TerminalSessionPlatform>,
        task_queue: TaskQueue,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                create_outgoing_channel,
                platform,
                task_queue,
                channels: BTreeMap::new(),
                terminal_session_manager: None,
            })),
        }
    }

    /// Restores any persistent terminals, opening an outgoing data channel for
    /// each one. Must be called once, before any other method.
    ///
    /// # Panics
    ///
    /// Panics if it is called a second time (the C++ `CHECK`).
    pub fn start(&self) {
        let (platform, task_queue) = {
            let state = self.state.borrow();
            assert!(
                state.terminal_session_manager.is_none(),
                "Start() should only be called once."
            );
            (state.platform.clone(), state.task_queue.clone())
        };
        let manager = Rc::new(TerminalSessionManager::new(platform, task_queue));
        self.state.borrow_mut().terminal_session_manager = Some(manager.clone());

        let weak = Rc::downgrade(&self.state);
        let output: OutputCallback = {
            let weak = weak.clone();
            Rc::new(move |terminal_id: i32, data: &[u8]| {
                send_terminal_output(&weak, terminal_id, data);
            })
        };
        let exit: ExitCallback = {
            let weak = weak.clone();
            Rc::new(move |terminal_id: i32| on_terminal_exited(&weak, terminal_id))
        };
        let process_info: ProcessInfoCallback = {
            let weak = weak.clone();
            Rc::new(move |terminal_id: i32, is_active: bool, name: &[u8]| {
                send_terminal_process_info(&weak, terminal_id, is_active, name);
            })
        };
        let restored: RestoredCallback = Rc::new(move |terminal_id: i32| {
            on_terminal_restored(&weak, terminal_id);
        });
        manager.start(output, exit, process_info, restored);
    }

    /// Called when the client opens a terminal data channel. Creates a new
    /// terminal session for the channel. `channel_name` is not used, as in the
    /// C++.
    pub fn on_incoming_channel(
        &self,
        _channel_name: &str,
        pipe: Box<dyn MessagePipe<CompoundBuffer>>,
    ) {
        let Some((manager, task_queue)) = self.session_manager_and_queue() else {
            debug_assert!(false, "OnIncomingChannel() called before Start()");
            return;
        };
        // The terminal is created immediately; the response is queued until the
        // pipe opens. `channel` is owned by the callback until the terminal has
        // been created.
        let channel = TerminalDataChannel::new(pipe, task_queue);
        let weak = Rc::downgrade(&self.state);
        manager.create_terminal(Box::new(move |result| {
            on_terminal_created(&weak, channel, result);
        }));
    }

    /// Forwards `agent_status` to the client on the data channel for
    /// `terminal_id`. Ignored if the terminal is unknown, or if `agent_status`
    /// contains no valid fields.
    pub fn set_agent_status(&self, terminal_id: i32, agent_status: &TerminalControl_AgentInfo) {
        let has_valid_agent_state = agent_status.has_agent_state()
            && agent_status.agent_state() != TerminalControl_AgentInfo_AgentState::UNSPECIFIED;
        if !has_valid_agent_state && !agent_status.has_conversation_title() {
            return;
        }
        let Some((manager, _)) = self.session_manager_and_queue() else {
            debug_assert!(false, "SetAgentStatus() called before Start()");
            return;
        };
        if manager.get_terminal_session(terminal_id).is_none() {
            // LOG(WARNING): unknown terminal ID.
            return;
        }

        let mut info = TerminalControl_AgentInfo::default();
        if has_valid_agent_state {
            info.agent_state = Some(agent_status.agent_state());
        }
        if agent_status.has_conversation_title() {
            info.conversation_title = Some(agent_status.conversation_title().to_string());
        }
        let message = TerminalControl {
            control: Some(TerminalControl_ControlOneof::AgentInfo(info)),
            ..Default::default()
        };
        send_to_terminal(&self.state, terminal_id, OutgoingMessage::Control(message));
    }

    /// The terminal session manager, or `None` before `start()`.
    pub fn terminal_session_manager_for_tests(&self) -> Option<Rc<TerminalSessionManager>> {
        self.state.borrow().terminal_session_manager.clone()
    }

    /// A weak pointer to this manager.
    pub fn get_weak_ptr(&self) -> WeakTerminalDataChannelManager {
        WeakTerminalDataChannelManager(Rc::downgrade(&self.state))
    }

    fn session_manager_and_queue(&self) -> Option<(Rc<TerminalSessionManager>, TaskQueue)> {
        let state = self.state.borrow();
        state
            .terminal_session_manager
            .clone()
            .map(|manager| (manager, state.task_queue.clone()))
    }
}

/// Calls `TerminalDataChannelManager::OnTerminalCreated`.
fn on_terminal_created(
    weak: &Weak<RefCell<State>>,
    channel: Rc<TerminalDataChannel>,
    result: Result<i32, TerminalError>,
) {
    let Some(state) = weak.upgrade() else {
        // The manager is gone: the channel is dropped, and the terminal, if it
        // started, is destroyed with the manager.
        return;
    };
    match result {
        Err(error) => {
            let response =
                create_response(TerminalControl_CreateTerminalResponse_ResultOneof::Error(
                    create_terminal_error(&error),
                ));
            // The pipe may not have opened yet, so let the channel outlive this
            // call until the error has been sent.
            TerminalDataChannel::send_and_close(channel, OutgoingMessage::Control(response));
        }
        Ok(terminal_id) => {
            if channel.is_closed() {
                // The client closed the channel before learning the terminal
                // ID. Leave the terminal running; it will be offered to the
                // client as a restored terminal when it next connects.
                return;
            }
            attach_channel(&state, terminal_id, channel);
        }
    }
}

/// Calls `TerminalDataChannelManager::OnTerminalRestored`.
fn on_terminal_restored(weak: &Weak<RefCell<State>>, terminal_id: i32) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let name = format!("{}{}", CHANNEL_PREFIX, terminal_id);
    let (create_outgoing_channel, task_queue) = {
        let state = state.borrow();
        (
            state.create_outgoing_channel.clone(),
            state.task_queue.clone(),
        )
    };
    let Some(pipe) = create_outgoing_channel(&name) else {
        return;
    };
    let channel = TerminalDataChannel::new(pipe, task_queue);
    attach_channel(&state, terminal_id, channel);
}

/// Associates `channel` with `terminal_id` and sends the create-terminal
/// response for it (`AttachChannel`).
fn attach_channel(state: &Shared, terminal_id: i32, channel: Rc<TerminalDataChannel>) {
    // Send the response before attaching, so that it precedes any messages
    // generated by handling queued input.
    let response = create_response(
        TerminalControl_CreateTerminalResponse_ResultOneof::TerminalId(terminal_id),
    );
    channel.send(OutgoingMessage::Control(response), Box::new(|| {}));

    // Add the channel to `channels` before attaching, since attach() may run
    // on_channel_message_received() or on_channel_closed() synchronously.
    let replaced = state
        .borrow_mut()
        .channels
        .insert(terminal_id, channel.clone());
    drop(replaced);

    let weak_message = Rc::downgrade(state);
    let on_message: MessageCallback = Rc::new(move |message: Box<CompoundBuffer>| {
        on_channel_message_received(&weak_message, terminal_id, message);
    });
    let weak_closed = Rc::downgrade(state);
    let on_closed: Box<dyn FnOnce()> = Box::new(move || {
        on_channel_closed(&weak_closed, terminal_id);
    });
    channel.attach(on_message, on_closed);
}

/// Handles a message that the client sent on the channel of `terminal_id`
/// (`OnChannelMessageReceived`).
fn on_channel_message_received(
    weak: &Weak<RefCell<State>>,
    terminal_id: i32,
    message: Box<CompoundBuffer>,
) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let Some(control) = parse_message::<TerminalControl>(&message) else {
        return;
    };
    let manager = state.borrow().terminal_session_manager.clone();
    let Some(manager) = manager else {
        debug_assert!(false, "a channel message arrived before Start()");
        return;
    };
    if control.has_terminal_input() {
        manager.write_terminal(terminal_id, control.terminal_input().input().as_bytes());
    } else if control.has_resize_terminal() {
        let resize = control.resize_terminal();
        manager.resize_terminal(terminal_id, resize.width(), resize.height());
    } else if control.has_remove_request() {
        manager.close_terminal(terminal_id);
    }
}

/// Handles the close of the channel of `terminal_id` (`OnChannelClosed`). The
/// terminal keeps running.
fn on_channel_closed(weak: &Weak<RefCell<State>>, terminal_id: i32) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let (removed, task_queue) = {
        let mut state = state.borrow_mut();
        let removed = state.channels.remove(&terminal_id);
        (removed, state.task_queue.clone())
    };
    // This is called from the channel's own event handler, so it must not be
    // deleted synchronously.
    if let Some(channel) = removed {
        task_queue.post(move || drop(channel));
    }
}

/// Sends `message` on the data channel for `terminal_id`, if there is one
/// (`SendToTerminal`).
fn send_to_terminal(state: &Shared, terminal_id: i32, message: OutgoingMessage) {
    let channel = state.borrow().channels.get(&terminal_id).cloned();
    if let Some(channel) = channel {
        channel.send(message, Box::new(|| {}));
    }
}

fn send_terminal_output(weak: &Weak<RefCell<State>>, terminal_id: i32, data: &[u8]) {
    if let Some(state) = weak.upgrade() {
        send_to_terminal(
            &state,
            terminal_id,
            OutgoingMessage::TerminalOutput(data.to_vec()),
        );
    }
}

fn on_terminal_exited(weak: &Weak<RefCell<State>>, terminal_id: i32) {
    if let Some(state) = weak.upgrade() {
        let message = TerminalControl {
            control: Some(TerminalControl_ControlOneof::CloseTerminal(
                TerminalControl_CloseTerminal::default(),
            )),
            ..Default::default()
        };
        send_to_terminal(&state, terminal_id, OutgoingMessage::Control(message));
    }
}

fn send_terminal_process_info(
    weak: &Weak<RefCell<State>>,
    terminal_id: i32,
    is_active: bool,
    process_name: &[u8],
) {
    if let Some(state) = weak.upgrade() {
        send_to_terminal(
            &state,
            terminal_id,
            OutgoingMessage::ProcessInfo {
                name: process_name.to_vec(),
                is_active,
            },
        );
    }
}

#[cfg(test)]
mod tests;
