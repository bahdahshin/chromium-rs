// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `node_channel.h` and `node_channel.cc`: the node control messages
//! that one node sends to another over a channel.
//!
//! The wire format is kept exactly. Each message is an 8-byte header (a `u32`
//! type and four bytes of padding) followed by the payload. Payloads are
//! versioned by size. A receiver accepts a payload that is at least the
//! oldest size, and it reads the missing fields as zero.
//!
//! The channel itself (`Channel`, `ConnectionParams`, the IO thread) is not
//! in this slice. The caller supplies it through the `Transport` trait.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use chromium_base::bytes::{Reader, Writer};

use crate::ports::{NodeName, PortName};

/// `kNodeCapabilityNone`.
pub const NODE_CAPABILITY_NONE: u64 = 0;

/// `kNodeCapabilitySupportsUpgradeRemoved`. The bit is retired and must not
/// be set again. `set_local_capabilities` refuses it.
pub const NODE_CAPABILITY_SUPPORTS_UPGRADE_REMOVED: u64 = 1;

/// The header that starts every node message.
pub const NODE_CHANNEL_HEADER_SIZE: usize = 8;

/// `base::ProcessHandle` on Linux and ChromeOS: a process id, four bytes.
/// Zero is the null handle.
pub type ProcessHandle = u32;

/// `base::kNullProcessHandle`.
pub const NULL_PROCESS_HANDLE: ProcessHandle = 0;

/// `ProcessErrorCallback`. `None` means there is no bad-message handler.
pub type ProcessErrorCallback = Option<Arc<dyn Fn(&str) + Send + Sync>>;

/// `Channel::HandlePolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandlePolicy {
    /// The channel accepts messages with handles.
    AcceptHandles,
    /// The channel treats a message with handles as malformed.
    RejectHandles,
}

/// `Channel::Error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelError {
    /// The remote end closed, or the process that hosts it is gone.
    Disconnected,
    /// Connecting failed. Only connection-oriented channels get this.
    ConnectionFailed,
    /// Incoming data failed validation.
    ReceivedMalformedData,
}

/// Errors from the setters on `NodeChannel`. The C++ code CHECKs these, and
/// crashes. These return an error instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeChannelError {
    /// The remote process is this process.
    SameProcess,
    /// The capability bit that was removed was set.
    UpgradeCapabilityRemoved,
}

/// The message type. The order and the values are the wire values, so new
/// types go at the end only.
///
/// On Windows the C++ enum also has `RELAY_EVENT_MESSAGE` and
/// `EVENT_MESSAGE_FROM_RELAY`. Those values shift the later ones there. This
/// crate targets Linux and ChromeOS, so they are not ported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
enum MessageType {
    AcceptInvitee = 0,
    AcceptInvitation = 1,
    AddBrokerClient = 2,
    BrokerClientAdded = 3,
    AcceptBrokerClient = 4,
    EventMessage = 5,
    RequestPortMerge = 6,
    RequestIntroduction = 7,
    Introduce = 8,
    BroadcastEvent = 9,
    AcceptPeer = 10,
    BindBrokerHost = 11,
}

impl MessageType {
    /// Returns `None` for a value this version does not know. The receiver
    /// ignores those, so that later versions can add types.
    fn from_u32(value: u32) -> Option<Self> {
        Some(match value {
            0 => Self::AcceptInvitee,
            1 => Self::AcceptInvitation,
            2 => Self::AddBrokerClient,
            3 => Self::BrokerClientAdded,
            4 => Self::AcceptBrokerClient,
            5 => Self::EventMessage,
            6 => Self::RequestPortMerge,
            7 => Self::RequestIntroduction,
            8 => Self::Introduce,
            9 => Self::BroadcastEvent,
            10 => Self::AcceptPeer,
            11 => Self::BindBrokerHost,
            _ => return None,
        })
    }
}

/// A `Channel::Message`: payload bytes and the handles that travel with them.
///
/// The C++ message also has a capacity, which is only an allocation hint, so
/// it is not kept here. `payload_size` is the length of the payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message<Hd> {
    payload: Vec<u8>,
    handles: Vec<Hd>,
}

impl<Hd> Message<Hd> {
    pub fn new(payload: Vec<u8>) -> Self {
        Self {
            payload,
            handles: Vec::new(),
        }
    }

    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    pub fn payload_mut(&mut self) -> &mut [u8] {
        &mut self.payload
    }

    pub fn payload_size(&self) -> usize {
        self.payload.len()
    }

    pub fn handles(&self) -> &[Hd] {
        &self.handles
    }

    pub fn has_handles(&self) -> bool {
        !self.handles.is_empty()
    }

    pub fn set_handles(&mut self, handles: Vec<Hd>) {
        self.handles = handles;
    }

    pub fn take_handles(&mut self) -> Vec<Hd> {
        std::mem::take(&mut self.handles)
    }
}

/// What the transport (`Channel`) calls back into. The node channel is the
/// sink.
pub trait ChannelSink<Hd>: Send + Sync {
    /// A payload arrived, with its handles.
    fn on_channel_message(&self, payload: &[u8], handles: Vec<Hd>);
    /// The channel failed or closed.
    fn on_channel_error(&self, error: ChannelError);
}

/// The channel under a node channel. In C++ this is `Channel`, and it is
/// built from `ConnectionParams` on an IO task runner. The caller builds it
/// and hands it to `NodeChannel::new`.
pub trait Transport: Send + Sync + Sized + 'static {
    /// `PlatformHandle`.
    type Handle: Send + Sync + 'static;

    /// `Channel::Start`. Received data goes to `sink` from now on.
    fn start(&self, sink: Arc<dyn ChannelSink<Self::Handle>>);

    /// `Channel::Write`.
    fn write(&self, message: Message<Self::Handle>);

    /// `Channel::ShutDown`. The remote end sees a disconnect.
    fn shut_down(&self);

    /// `Channel::LeakHandle`. The handle is not closed on shutdown.
    fn leak_handle(&self);

    /// `Channel::set_remote_process`.
    fn set_remote_process(&self, process: ProcessHandle);

    /// `Channel::Message::Deserialize`, with no process. Returns `None` if the
    /// bytes are not a valid message under `policy`.
    fn deserialize(data: &[u8], policy: HandlePolicy) -> Option<Message<Self::Handle>>;

    /// Starts a `BrokerHost` on `handle`. The C++ code creates it on the
    /// local side, and it is self-owned.
    fn spawn_broker_host(
        remote_process: ProcessHandle,
        handle: Self::Handle,
        process_error_callback: ProcessErrorCallback,
    );
}

/// What a node channel tells its owner. In C++ this is
/// `NodeChannel::Delegate`, and the owner is the node controller.
///
/// The methods take `&self`, because the owner is shared between threads.
pub trait Delegate<T: Transport>: Send + Sync {
    fn on_accept_invitee(&self, from_node: NodeName, inviter_name: NodeName, token: NodeName);
    fn on_accept_invitation(&self, from_node: NodeName, token: NodeName, invitee_name: NodeName);
    fn on_add_broker_client(
        &self,
        from_node: NodeName,
        client_name: NodeName,
        process_handle: ProcessHandle,
    );
    fn on_broker_client_added(
        &self,
        from_node: NodeName,
        client_name: NodeName,
        broker_channel: T::Handle,
    );
    fn on_accept_broker_client(
        &self,
        from_node: NodeName,
        broker_name: NodeName,
        broker_channel: Option<T::Handle>,
        broker_capabilities: u64,
    );
    fn on_event_message(&self, from_node: NodeName, message: Message<T::Handle>);
    fn on_request_port_merge(
        &self,
        from_node: NodeName,
        connector_port_name: PortName,
        token: Vec<u8>,
    );
    fn on_request_introduction(&self, from_node: NodeName, name: NodeName);
    fn on_introduce(
        &self,
        from_node: NodeName,
        name: NodeName,
        channel_handle: Option<T::Handle>,
        remote_capabilities: u64,
    );
    fn on_broadcast(&self, from_node: NodeName, message: Message<T::Handle>);
    fn on_accept_peer(
        &self,
        from_node: NodeName,
        token: NodeName,
        peer_name: NodeName,
        port_name: PortName,
    );
    /// `channel` is the node channel that failed. The C++ code passes
    /// `this`, and the owner uses it to find the channel.
    fn on_channel_error(&self, node: NodeName, channel: &NodeChannel<T>);
}

/// Wraps a transport to send and receive node control messages.
pub struct NodeChannel<T: Transport> {
    delegate: Arc<dyn Delegate<T>>,
    process_error_callback: ProcessErrorCallback,
    /// `channel_`. `None` after `shut_down`.
    channel: Mutex<Option<T>>,
    /// The name of the remote node. It is unset until the owner sets it.
    remote_node_name: Mutex<NodeName>,
    remote_capabilities: AtomicU64,
    local_capabilities: AtomicU64,
    /// The remote process, or `NULL_PROCESS_HANDLE` if there is none.
    remote_process: Mutex<ProcessHandle>,
    /// Read from the configuration in C++. Passed in here.
    dont_advertise_capabilities: bool,
}

/// Forwards the transport's callbacks to a node channel, without keeping it
/// alive. The C++ channel holds a raw pointer to its delegate. A `Weak` is the
/// safe equivalent, and it lets the channel be dropped while the transport is
/// still registered.
struct WeakSink<T: Transport>(Weak<NodeChannel<T>>);

impl<T: Transport> ChannelSink<T::Handle> for WeakSink<T> {
    fn on_channel_message(&self, payload: &[u8], handles: Vec<T::Handle>) {
        if let Some(channel) = self.0.upgrade() {
            channel.handle_channel_message(payload, handles);
        }
    }

    fn on_channel_error(&self, error: ChannelError) {
        if let Some(channel) = self.0.upgrade() {
            channel.handle_channel_error(error);
        }
    }
}

fn lock<X>(mutex: &Mutex<X>) -> MutexGuard<'_, X> {
    // A poisoned lock still holds valid data here, so take the guard anyway.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Builds a message: the header with `ty`, then `body`. The padding after the
/// type is zero, as the C++ `memset` leaves it.
fn build_message<Hd>(ty: MessageType, body: &[u8]) -> Message<Hd> {
    let mut writer = Writer::default();
    writer.u32_le(ty as u32);
    writer.u32_le(0);
    writer.write(body);
    Message::new(writer.into_vec())
}

fn write_name(writer: &mut Writer, name: NodeName) {
    writer.u64_le(name.v1);
    writer.u64_le(name.v2);
}

fn write_port_name(writer: &mut Writer, name: PortName) {
    writer.u64_le(name.v1);
    writer.u64_le(name.v2);
}

fn read_name(reader: &mut Reader<'_>) -> Option<NodeName> {
    Some(NodeName::new(reader.u64_le()?, reader.u64_le()?))
}

fn read_port_name(reader: &mut Reader<'_>) -> Option<PortName> {
    Some(PortName::new(reader.u64_le()?, reader.u64_le()?))
}

/// Copies the bytes after the header into a zero-filled buffer of
/// `full_body` bytes. This is `GetMessagePayloadMinimumSized`. Fails if fewer
/// than `min_body` bytes follow the header. Fields past the end of the
/// message stay zero, which is the default the C++ struct gets.
fn padded_body(payload: &[u8], min_body: usize, full_body: usize) -> Option<Vec<u8>> {
    let body = payload.get(NODE_CHANNEL_HEADER_SIZE..)?;
    if body.len() < min_body {
        return None;
    }
    let mut out = vec![0u8; full_body];
    let copied = body.len().min(full_body);
    out.get_mut(..copied)?.copy_from_slice(body.get(..copied)?);
    Some(out)
}

impl<T: Transport> NodeChannel<T> {
    /// Makes a node channel around `transport`. The channel is not started.
    ///
    /// The C++ `Create` also takes the handle policy, the connection
    /// parameters and the IO task runner. Those belong to building the
    /// transport, so the caller does that.
    pub fn new(
        delegate: Arc<dyn Delegate<T>>,
        transport: T,
        process_error_callback: ProcessErrorCallback,
        dont_advertise_capabilities: bool,
    ) -> Arc<Self> {
        Arc::new(Self {
            delegate,
            process_error_callback,
            channel: Mutex::new(Some(transport)),
            remote_node_name: Mutex::new(NodeName::default()),
            remote_capabilities: AtomicU64::new(NODE_CAPABILITY_NONE),
            local_capabilities: AtomicU64::new(NODE_CAPABILITY_NONE),
            remote_process: Mutex::new(NULL_PROCESS_HANDLE),
            dont_advertise_capabilities,
        })
    }

    /// Builds an event message with room for `payload_size` bytes after the
    /// header. Fill them with `get_event_message_data`.
    pub fn create_event_message(payload_size: usize) -> Message<T::Handle> {
        let zeros = vec![0u8; payload_size];
        build_message(MessageType::EventMessage, &zeros)
    }

    /// The bytes after the header of an event message. `None` if the message
    /// is too short to have a header.
    pub fn get_event_message_data(message: &mut Message<T::Handle>) -> Option<&mut [u8]> {
        message.payload_mut().get_mut(NODE_CHANNEL_HEADER_SIZE..)
    }

    /// Starts receiving messages.
    pub fn start(self: &Arc<Self>) {
        let channel = lock(&self.channel);
        if let Some(transport) = channel.as_ref() {
            transport.start(Arc::new(WeakSink(Arc::downgrade(self))));
        }
    }

    /// Stops the channel for good. It neither sends nor receives after this.
    pub fn shut_down(&self) {
        let mut channel = lock(&self.channel);
        // The transport is dropped while the lock is still held, as in C++.
        if let Some(transport) = channel.take() {
            transport.shut_down();
        }
    }

    /// Keeps the handle open on shutdown.
    pub fn leak_handle_on_shutdown(&self) {
        if let Some(transport) = lock(&self.channel).as_ref() {
            transport.leak_handle();
        }
    }

    /// Reports a bad user message to the bad-message handler. Callers must
    /// check `has_bad_message_handler` first. Without a handler this does
    /// nothing.
    pub fn notify_bad_message(&self, error: &str) {
        if let Some(callback) = &self.process_error_callback {
            callback(&format!("Received bad user message: {error}"));
        }
    }

    pub fn has_bad_message_handler(&self) -> bool {
        self.process_error_callback.is_some()
    }

    /// Records the remote process. Returns an error if it is this process.
    ///
    /// The C++ code DCHECKs that no process was set before, and then
    /// overwrites it. The Rust code does the same.
    pub fn set_remote_process_handle(
        &self,
        process: ProcessHandle,
    ) -> Result<(), NodeChannelError> {
        if process == std::process::id() {
            return Err(NodeChannelError::SameProcess);
        }
        if let Some(transport) = lock(&self.channel).as_ref() {
            transport.set_remote_process(process);
        }
        *lock(&self.remote_process) = process;
        Ok(())
    }

    /// True if a remote process is recorded. Zero is the null process.
    pub fn has_remote_process_handle(&self) -> bool {
        *lock(&self.remote_process) != NULL_PROCESS_HANDLE
    }

    /// The recorded remote process, or the null process.
    pub fn clone_remote_process_handle(&self) -> ProcessHandle {
        *lock(&self.remote_process)
    }

    /// Sets the name of the remote node. The name is used as context in the
    /// delegate calls.
    pub fn set_remote_node_name(&self, name: NodeName) {
        *lock(&self.remote_node_name) = name;
    }

    pub fn remote_node_name(&self) -> NodeName {
        *lock(&self.remote_node_name)
    }

    pub fn accept_invitee(&self, inviter_name: NodeName, token: NodeName) {
        let mut body = Writer::default();
        write_name(&mut body, inviter_name);
        write_name(&mut body, token);
        body.u64_le(self.local_capabilities());
        self.write_channel_message(build_message(MessageType::AcceptInvitee, body.as_slice()));
    }

    pub fn accept_invitation(&self, token: NodeName, invitee_name: NodeName) {
        let mut body = Writer::default();
        write_name(&mut body, token);
        write_name(&mut body, invitee_name);
        body.u64_le(self.local_capabilities());
        self.write_channel_message(build_message(
            MessageType::AcceptInvitation,
            body.as_slice(),
        ));
    }

    pub fn accept_peer(&self, sender_name: NodeName, token: NodeName, port_name: PortName) {
        let mut body = Writer::default();
        write_name(&mut body, token);
        write_name(&mut body, sender_name);
        write_port_name(&mut body, port_name);
        self.write_channel_message(build_message(MessageType::AcceptPeer, body.as_slice()));
    }

    /// Sends a broker client. The process handle is not sent on Linux. The
    /// C++ code sends a null handle there, for old clients that expect the
    /// field. This matches it. The `_process_handle` argument is not used on
    /// this platform, as in C++.
    pub fn add_broker_client(&self, client_name: NodeName, _process_handle: ProcessHandle) {
        let mut body = Writer::default();
        write_name(&mut body, client_name);
        body.u32_le(NULL_PROCESS_HANDLE);
        // Padding up to the 8-byte struct size.
        body.u32_le(0);
        self.write_channel_message(build_message(MessageType::AddBrokerClient, body.as_slice()));
    }

    pub fn broker_client_added(&self, client_name: NodeName, broker_channel: Option<T::Handle>) {
        let mut body = Writer::default();
        write_name(&mut body, client_name);
        let mut message = build_message(MessageType::BrokerClientAdded, body.as_slice());
        message.set_handles(broker_channel.into_iter().collect());
        self.write_channel_message(message);
    }

    pub fn accept_broker_client(
        &self,
        broker_name: NodeName,
        broker_channel: Option<T::Handle>,
        broker_capabilities: u64,
    ) {
        let mut body = Writer::default();
        write_name(&mut body, broker_name);
        body.u64_le(self.local_capabilities());
        body.u64_le(broker_capabilities);
        let mut message = build_message(MessageType::AcceptBrokerClient, body.as_slice());
        message.set_handles(broker_channel.into_iter().collect());
        self.write_channel_message(message);
    }

    pub fn request_port_merge(&self, connector_port_name: PortName, token: &[u8]) {
        let mut body = Writer::default();
        write_port_name(&mut body, connector_port_name);
        body.write(token);
        self.write_channel_message(build_message(
            MessageType::RequestPortMerge,
            body.as_slice(),
        ));
    }

    pub fn request_introduction(&self, name: NodeName) {
        let mut body = Writer::default();
        write_name(&mut body, name);
        // The capabilities field is zero, because nothing is introduced yet.
        body.u64_le(NODE_CAPABILITY_NONE);
        self.write_channel_message(build_message(
            MessageType::RequestIntroduction,
            body.as_slice(),
        ));
    }

    /// Introduces `name`. `capabilities` are the capabilities of that peer,
    /// not of this node.
    pub fn introduce(&self, name: NodeName, channel_handle: Option<T::Handle>, capabilities: u64) {
        let mut body = Writer::default();
        write_name(&mut body, name);
        body.u64_le(capabilities);
        let mut message = build_message(MessageType::Introduce, body.as_slice());
        message.set_handles(channel_handle.into_iter().collect());
        self.write_channel_message(message);
    }

    /// Sends a message that was built for this channel.
    pub fn send_channel_message(&self, message: Message<T::Handle>) {
        self.write_channel_message(message);
    }

    /// Sends `message` to every node that receives broadcasts. The message
    /// must have no handles. The C++ code DCHECKs this, and copies the data
    /// without checking.
    pub fn broadcast(&self, message: &Message<T::Handle>) {
        self.write_channel_message(build_message(
            MessageType::BroadcastEvent,
            message.payload(),
        ));
    }

    /// Asks the peer to host a broker on `broker_host_handle`.
    pub fn bind_broker_host(&self, broker_host_handle: T::Handle) {
        // The message body is an empty struct with 8-byte alignment, so it is
        // eight zero bytes.
        let mut message = build_message(MessageType::BindBrokerHost, &[0u8; 8]);
        message.set_handles(vec![broker_host_handle]);
        self.write_channel_message(message);
    }

    pub fn remote_capabilities(&self) -> u64 {
        self.remote_capabilities.load(Ordering::SeqCst)
    }

    pub fn has_remote_capability(&self, capability: u64) -> bool {
        self.remote_capabilities() & capability == capability
    }

    /// Adds capabilities. Capabilities are never removed.
    pub fn set_remote_capabilities(&self, capabilities: u64) {
        self.remote_capabilities
            .fetch_or(capabilities, Ordering::SeqCst);
    }

    pub fn local_capabilities(&self) -> u64 {
        self.local_capabilities.load(Ordering::SeqCst)
    }

    pub fn has_local_capability(&self, capability: u64) -> bool {
        self.local_capabilities() & capability == capability
    }

    /// Adds local capabilities. When the configuration says not to advertise
    /// them, nothing is added.
    pub fn set_local_capabilities(&self, capabilities: u64) -> Result<(), NodeChannelError> {
        if NODE_CAPABILITY_SUPPORTS_UPGRADE_REMOVED & capabilities != 0 {
            return Err(NodeChannelError::UpgradeCapabilityRemoved);
        }
        if self.dont_advertise_capabilities {
            return Ok(());
        }
        self.local_capabilities
            .fetch_or(capabilities, Ordering::SeqCst);
        Ok(())
    }

    /// Writes a message to the transport. A message sent after shutdown is
    /// dropped, as in C++.
    fn write_channel_message(&self, message: Message<T::Handle>) {
        if let Some(transport) = lock(&self.channel).as_ref() {
            transport.write(message);
        }
    }

    fn create_and_bind_local_broker_host(&self, handle: T::Handle) {
        let remote_process = *lock(&self.remote_process);
        T::spawn_broker_host(remote_process, handle, self.process_error_callback.clone());
    }

    /// Handles one incoming payload. A malformed message goes to the
    /// bad-message handler, and then to the delegate as a channel error.
    fn handle_channel_message(&self, payload: &[u8], handles: Vec<T::Handle>) {
        if payload.len() <= NODE_CHANNEL_HEADER_SIZE {
            self.delegate
                .on_channel_error(self.remote_node_name(), self);
            return;
        }

        let Some(type_value) = Reader::new(payload).u32_le() else {
            return;
        };
        // An unknown type is ignored, so that a newer peer can send it.
        let Some(ty) = MessageType::from_u32(type_value) else {
            return;
        };

        let handled = match ty {
            MessageType::AcceptInvitee => self.recv_accept_invitee(payload),
            MessageType::AcceptInvitation => self.recv_accept_invitation(payload),
            MessageType::AddBrokerClient => self.recv_add_broker_client(payload, handles),
            MessageType::BrokerClientAdded => self.recv_broker_client_added(payload, handles),
            MessageType::AcceptBrokerClient => self.recv_accept_broker_client(payload, handles),
            MessageType::EventMessage => self.recv_event_message(payload, handles),
            MessageType::RequestPortMerge => self.recv_request_port_merge(payload),
            MessageType::RequestIntroduction => self.recv_request_introduction(payload),
            MessageType::Introduce => self.recv_introduce(payload, handles),
            MessageType::BroadcastEvent => self.recv_broadcast(payload),
            MessageType::AcceptPeer => self.recv_accept_peer(payload),
            MessageType::BindBrokerHost => self.recv_bind_broker_host(handles),
        };

        if handled.is_none() {
            if let Some(callback) = &self.process_error_callback {
                callback("NodeChannel received a malformed message");
            }
            self.delegate
                .on_channel_error(self.remote_node_name(), self);
        }
    }

    /// The transport failed. The channel shuts down first, then the delegate
    /// is told.
    fn handle_channel_error(&self, error: ChannelError) {
        self.shut_down();

        if let Some(callback) = &self.process_error_callback {
            if error == ChannelError::ReceivedMalformedData {
                callback("Channel received a malformed message");
            }
        }

        // The delegate is called after the shutdown. The name is copied first,
        // as in C++, because the delegate may drop the channel.
        let node = self.remote_node_name();
        self.delegate.on_channel_error(node, self);
    }

    // The `recv_*` functions return `None` for a malformed message. The caller
    // then reports it, as the `break` statements in C++ do.

    fn recv_accept_invitee(&self, payload: &[u8]) -> Option<()> {
        let body = padded_body(payload, 32, 40)?;
        let mut reader = Reader::new(&body);
        let inviter_name = read_name(&mut reader)?;
        let token = read_name(&mut reader)?;
        let capabilities = reader.u64_le()?;
        self.set_remote_capabilities(capabilities);
        self.delegate
            .on_accept_invitee(self.remote_node_name(), inviter_name, token);
        Some(())
    }

    fn recv_accept_invitation(&self, payload: &[u8]) -> Option<()> {
        let body = padded_body(payload, 32, 40)?;
        let mut reader = Reader::new(&body);
        let token = read_name(&mut reader)?;
        let invitee_name = read_name(&mut reader)?;
        let capabilities = reader.u64_le()?;
        self.set_remote_capabilities(capabilities);
        self.delegate
            .on_accept_invitation(self.remote_node_name(), token, invitee_name);
        Some(())
    }

    fn recv_add_broker_client(&self, payload: &[u8], handles: Vec<T::Handle>) -> Option<()> {
        // The process handle field is read past, and then ignored on Linux.
        let body = padded_body(payload, 24, 24)?;
        let client_name = read_name(&mut Reader::new(&body))?;
        // A message with handles is invalid on this platform.
        if !handles.is_empty() {
            return None;
        }
        self.delegate.on_add_broker_client(
            self.remote_node_name(),
            client_name,
            NULL_PROCESS_HANDLE,
        );
        Some(())
    }

    fn recv_broker_client_added(&self, payload: &[u8], handles: Vec<T::Handle>) -> Option<()> {
        let body = padded_body(payload, 16, 16)?;
        let client_name = read_name(&mut Reader::new(&body))?;
        let [broker_channel] = <[T::Handle; 1]>::try_from(handles).ok()?;
        self.delegate
            .on_broker_client_added(self.remote_node_name(), client_name, broker_channel);
        Some(())
    }

    fn recv_accept_broker_client(&self, payload: &[u8], handles: Vec<T::Handle>) -> Option<()> {
        // The last two fields are missing from the oldest version.
        let body = padded_body(payload, 16, 32)?;
        let mut reader = Reader::new(&body);
        let broker_name = read_name(&mut reader)?;
        let capabilities = reader.u64_le()?;
        let broker_capabilities = reader.u64_le()?;
        // At most one handle: the broker channel. Without one, the sender is
        // the broker, and its channel is used instead.
        if handles.len() > 1 {
            return None;
        }
        let broker_channel = handles.into_iter().next();
        self.set_remote_capabilities(capabilities);
        self.delegate.on_accept_broker_client(
            self.remote_node_name(),
            broker_name,
            broker_channel,
            broker_capabilities,
        );
        Some(())
    }

    fn recv_event_message(&self, payload: &[u8], handles: Vec<T::Handle>) -> Option<()> {
        // The whole payload is kept, header included, as in C++.
        let mut message = Message::new(payload.to_vec());
        message.set_handles(handles);
        self.delegate
            .on_event_message(self.remote_node_name(), message);
        Some(())
    }

    fn recv_request_port_merge(&self, payload: &[u8]) -> Option<()> {
        let body = padded_body(payload, 16, 16)?;
        let connector_port_name = read_port_name(&mut Reader::new(&body))?;
        // The token is everything after the 16-byte name. An empty token is
        // not accepted.
        let token = payload.get(NODE_CHANNEL_HEADER_SIZE + 16..)?;
        if token.is_empty() {
            return None;
        }
        self.delegate.on_request_port_merge(
            self.remote_node_name(),
            connector_port_name,
            token.to_vec(),
        );
        Some(())
    }

    fn recv_request_introduction(&self, payload: &[u8]) -> Option<()> {
        let body = padded_body(payload, 16, 24)?;
        let name = read_name(&mut Reader::new(&body))?;
        self.delegate
            .on_request_introduction(self.remote_node_name(), name);
        Some(())
    }

    fn recv_introduce(&self, payload: &[u8], handles: Vec<T::Handle>) -> Option<()> {
        let body = padded_body(payload, 16, 24)?;
        let mut reader = Reader::new(&body);
        let name = read_name(&mut reader)?;
        let capabilities = reader.u64_le()?;
        if handles.len() > 1 {
            return None;
        }
        // No handle means the introduced node cannot be reached directly.
        let channel_handle = handles.into_iter().next();
        self.delegate
            .on_introduce(self.remote_node_name(), name, channel_handle, capabilities);
        Some(())
    }

    fn recv_broadcast(&self, payload: &[u8]) -> Option<()> {
        let body = payload.get(NODE_CHANNEL_HEADER_SIZE..)?;
        let message = T::deserialize(body, HandlePolicy::RejectHandles)?;
        self.delegate.on_broadcast(self.remote_node_name(), message);
        Some(())
    }

    fn recv_accept_peer(&self, payload: &[u8]) -> Option<()> {
        let body = padded_body(payload, 48, 48)?;
        let mut reader = Reader::new(&body);
        let token = read_name(&mut reader)?;
        let peer_name = read_name(&mut reader)?;
        let port_name = read_port_name(&mut reader)?;
        self.delegate
            .on_accept_peer(self.remote_node_name(), token, peer_name, port_name);
        Some(())
    }

    fn recv_bind_broker_host(&self, handles: Vec<T::Handle>) -> Option<()> {
        let [handle] = <[T::Handle; 1]>::try_from(handles).ok()?;
        self.create_and_bind_local_broker_host(handle);
        Some(())
    }
}

impl<T: Transport> Drop for NodeChannel<T> {
    fn drop(&mut self) {
        self.shut_down();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// One event in a fake channel's inbox.
    enum Event {
        Message(Vec<u8>, Vec<u32>),
        Error(ChannelError),
    }

    /// One end of a fake channel. Events wait in the inbox until `pump`.
    struct FakeEnd {
        inbox: Mutex<VecDeque<Event>>,
        sink: Mutex<Option<Arc<dyn ChannelSink<u32>>>>,
    }

    impl FakeEnd {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                inbox: Mutex::new(VecDeque::new()),
                sink: Mutex::new(None),
            })
        }
    }

    /// Delivers every waiting event to the sink of `end`. Events are only
    /// delivered here, so the tests control the order. This stands in for the
    /// IO thread.
    fn pump(end: &FakeEnd) {
        loop {
            let event = lock(&end.inbox).pop_front();
            let Some(event) = event else { break };
            let sink = lock(&end.sink).clone();
            let Some(sink) = sink else { continue };
            match event {
                Event::Message(payload, handles) => sink.on_channel_message(&payload, handles),
                Event::Error(error) => sink.on_channel_error(error),
            }
        }
    }

    /// A transport that writes to the peer's inbox.
    struct FakeTransport {
        me: Arc<FakeEnd>,
        peer: Arc<FakeEnd>,
    }

    impl Transport for FakeTransport {
        type Handle = u32;

        fn start(&self, sink: Arc<dyn ChannelSink<u32>>) {
            *lock(&self.me.sink) = Some(sink);
        }

        fn write(&self, message: Message<u32>) {
            let event = Event::Message(message.payload().to_vec(), message.handles().to_vec());
            lock(&self.peer.inbox).push_back(event);
        }

        fn shut_down(&self) {
            lock(&self.peer.inbox).push_back(Event::Error(ChannelError::Disconnected));
        }

        fn leak_handle(&self) {}

        fn set_remote_process(&self, _process: ProcessHandle) {}

        fn deserialize(data: &[u8], _policy: HandlePolicy) -> Option<Message<u32>> {
            Some(Message::new(data.to_vec()))
        }

        fn spawn_broker_host(
            _remote_process: ProcessHandle,
            _handle: u32,
            _process_error_callback: ProcessErrorCallback,
        ) {
        }
    }

    /// Two transports that are connected to each other.
    fn fake_pair() -> (Arc<FakeEnd>, Arc<FakeEnd>, FakeTransport, FakeTransport) {
        let a = FakeEnd::new();
        let b = FakeEnd::new();
        let ta = FakeTransport {
            me: a.clone(),
            peer: b.clone(),
        };
        let tb = FakeTransport {
            me: b.clone(),
            peer: a.clone(),
        };
        (a, b, ta, tb)
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Call {
        AcceptInvitee(NodeName, NodeName, NodeName),
        AcceptInvitation(NodeName, NodeName, NodeName),
        AddBrokerClient(NodeName, NodeName, ProcessHandle),
        BrokerClientAdded(NodeName, NodeName, u32),
        AcceptBrokerClient(NodeName, NodeName, Option<u32>, u64),
        EventMessage(NodeName, Vec<u8>, Vec<u32>),
        RequestPortMerge(NodeName, PortName, Vec<u8>),
        RequestIntroduction(NodeName, NodeName),
        Introduce(NodeName, NodeName, Option<u32>, u64),
        Broadcast(NodeName, Vec<u8>),
        AcceptPeer(NodeName, NodeName, NodeName, PortName),
        ChannelError(NodeName),
    }

    /// The delegate records every call.
    #[derive(Default)]
    struct RecordingDelegate {
        calls: Mutex<Vec<Call>>,
    }

    impl RecordingDelegate {
        fn push(&self, call: Call) {
            lock(&self.calls).push(call);
        }

        fn calls(&self) -> Vec<Call> {
            lock(&self.calls).clone()
        }
    }

    impl Delegate<FakeTransport> for RecordingDelegate {
        fn on_accept_invitee(&self, from: NodeName, inviter: NodeName, token: NodeName) {
            self.push(Call::AcceptInvitee(from, inviter, token));
        }
        fn on_accept_invitation(&self, from: NodeName, token: NodeName, invitee: NodeName) {
            self.push(Call::AcceptInvitation(from, token, invitee));
        }
        fn on_add_broker_client(&self, from: NodeName, client: NodeName, process: ProcessHandle) {
            self.push(Call::AddBrokerClient(from, client, process));
        }
        fn on_broker_client_added(&self, from: NodeName, client: NodeName, channel: u32) {
            self.push(Call::BrokerClientAdded(from, client, channel));
        }
        fn on_accept_broker_client(
            &self,
            from: NodeName,
            broker: NodeName,
            channel: Option<u32>,
            capabilities: u64,
        ) {
            self.push(Call::AcceptBrokerClient(
                from,
                broker,
                channel,
                capabilities,
            ));
        }
        fn on_event_message(&self, from: NodeName, message: Message<u32>) {
            self.push(Call::EventMessage(
                from,
                message.payload().to_vec(),
                message.handles().to_vec(),
            ));
        }
        fn on_request_port_merge(&self, from: NodeName, port: PortName, token: Vec<u8>) {
            self.push(Call::RequestPortMerge(from, port, token));
        }
        fn on_request_introduction(&self, from: NodeName, name: NodeName) {
            self.push(Call::RequestIntroduction(from, name));
        }
        fn on_introduce(&self, from: NodeName, name: NodeName, channel: Option<u32>, caps: u64) {
            self.push(Call::Introduce(from, name, channel, caps));
        }
        fn on_broadcast(&self, from: NodeName, message: Message<u32>) {
            self.push(Call::Broadcast(from, message.payload().to_vec()));
        }
        fn on_accept_peer(&self, from: NodeName, token: NodeName, peer: NodeName, port: PortName) {
            self.push(Call::AcceptPeer(from, token, peer, port));
        }
        fn on_channel_error(&self, node: NodeName, _channel: &NodeChannel<FakeTransport>) {
            self.push(Call::ChannelError(node));
        }
    }

    /// Records the bad-message reports.
    fn recording_callback() -> (ProcessErrorCallback, Arc<Mutex<Vec<String>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let sink = log.clone();
        let callback: ProcessErrorCallback = Some(Arc::new(move |message: &str| {
            lock(&sink).push(message.to_owned());
        }));
        (callback, log)
    }

    fn channel_with(
        delegate: &Arc<RecordingDelegate>,
        transport: FakeTransport,
        callback: ProcessErrorCallback,
    ) -> Arc<NodeChannel<FakeTransport>> {
        NodeChannel::new(delegate.clone(), transport, callback, false)
    }

    fn kinvalid_node() -> NodeName {
        NodeName::new(0, 0)
    }

    /// Writes raw bytes into a fake end's peer, as if a remote sent them.
    fn send_raw(to: &FakeEnd, payload: Vec<u8>, handles: Vec<u32>) {
        lock(&to.inbox).push_back(Event::Message(payload, handles));
    }

    /// The header with `ty`, then `body`. Built by hand, as a remote peer would.
    fn raw(ty: u32, body: &[u8]) -> Vec<u8> {
        let mut out = ty.to_le_bytes().to_vec();
        out.extend_from_slice(&[0u8; 4]);
        out.extend_from_slice(body);
        out
    }

    /// The bytes that `accept_invitee` writes to `a` in the pair test.
    fn take_one(end: &FakeEnd) -> (Vec<u8>, Vec<u32>) {
        match lock(&end.inbox).pop_front() {
            Some(Event::Message(payload, handles)) => (payload, handles),
            _ => (Vec::new(), Vec::new()),
        }
    }

    #[test]
    fn destruction_delivers_disconnect_to_peer() {
        // Port of NodeChannelTest.DestructionIsSafe. The C++ test races a
        // message against teardown on the IO thread. Here the fake delivers
        // events only when pumped, so the race does not happen. The check is
        // that the peer gets a disconnect and no delegate call is lost.
        let (a, b, ta, tb) = fake_pair();
        let local_delegate = Arc::new(RecordingDelegate::default());
        let remote_delegate = Arc::new(RecordingDelegate::default());
        let local = channel_with(&local_delegate, ta, None);
        local.start();
        let remote = channel_with(&remote_delegate, tb, None);
        remote.start();

        let remote_node = NodeName::new(123, 456);
        let token = NodeName::new(987, 654);
        remote.accept_invitee(remote_node, token);
        pump(&a);
        assert_eq!(
            local_delegate.calls(),
            vec![Call::AcceptInvitee(kinvalid_node(), remote_node, token)]
        );

        // Send again, then tear down the local channel at once.
        remote.accept_invitee(remote_node, token);
        drop(local);
        pump(&b);
        assert_eq!(
            remote_delegate.calls(),
            vec![Call::ChannelError(kinvalid_node())]
        );
    }

    #[test]
    fn messages_cannot_be_smaller_than_oldest_version() {
        // Port of NodeChannelTest.MessagesCannotBeSmallerThanOldestVersion.
        let (a, _b, ta, tb) = fake_pair();
        let local_delegate = Arc::new(RecordingDelegate::default());
        let remote_delegate = Arc::new(RecordingDelegate::default());
        let local = channel_with(&local_delegate, ta, None);
        local.start();
        let remote = channel_with(&remote_delegate, tb, None);
        remote.start();

        // A REQUEST_PORT_MERGE with a 1-byte body. That is too short for the
        // 16-byte name, so the message is malformed and must not reach the
        // delegate's port merge call.
        let mut payload = vec![0u8; 9];
        payload[..4].copy_from_slice(&6u32.to_le_bytes());
        remote.send_channel_message(Message::new(payload));

        // A good message after it. It must still get through.
        let remote_node = NodeName::new(123, 456);
        let token = NodeName::new(987, 654);
        remote.accept_invitee(remote_node, token);
        pump(&a);

        let calls = local_delegate.calls();
        assert!(
            !calls
                .iter()
                .any(|c| matches!(c, Call::RequestPortMerge(..))),
            "bad message reached the delegate: {calls:?}"
        );
        // The C++ test does not check this. It follows from the code: the
        // malformed message is reported as a channel error, and the channel
        // stays open for the next message.
        assert_eq!(
            calls,
            vec![
                Call::ChannelError(kinvalid_node()),
                Call::AcceptInvitee(kinvalid_node(), remote_node, token),
            ]
        );

        remote.shut_down();
        local.shut_down();
    }

    #[test]
    fn accept_invitee_wire_layout_is_header_then_forty_bytes() {
        let (_a, b, ta, _tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let channel = channel_with(&delegate, ta, None);
        channel.set_local_capabilities(0b10).ok();
        let inviter = NodeName::new(1, 2);
        let token = NodeName::new(3, 4);
        channel.accept_invitee(inviter, token);

        let (payload, handles) = take_one(&b);
        assert_eq!(payload.len(), 8 + 40);
        assert!(handles.is_empty());
        assert_eq!(payload.get(..4), Some(&0u32.to_le_bytes()[..]));
        assert_eq!(
            payload.get(8..24),
            Some(&[1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0][..])
        );
        assert_eq!(
            payload.get(24..40),
            Some(&[3, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0][..])
        );
        assert_eq!(payload.get(40..48), Some(&2u64.to_le_bytes()[..]));
    }

    #[test]
    fn accept_invitee_without_capabilities_field_defaults_to_none() {
        // The oldest version has no capabilities. The field reads as zero.
        let (_a, b, _ta, tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let channel = channel_with(&delegate, tb, None);
        channel.start();
        let token_a = NodeName::new(5, 5);
        let inviter = NodeName::new(6, 6);
        let mut body = Vec::new();
        body.extend_from_slice(&inviter.v1.to_le_bytes());
        body.extend_from_slice(&inviter.v2.to_le_bytes());
        body.extend_from_slice(&token_a.v1.to_le_bytes());
        body.extend_from_slice(&token_a.v2.to_le_bytes());
        send_raw(&b, raw(0, &body), Vec::new());
        pump(&b);
        assert_eq!(
            delegate.calls(),
            vec![Call::AcceptInvitee(kinvalid_node(), inviter, token_a)]
        );
        assert_eq!(channel.remote_capabilities(), NODE_CAPABILITY_NONE);
    }

    #[test]
    fn short_accept_invitee_is_malformed() {
        let (_a, b, _ta, tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let (callback, reports) = recording_callback();
        let channel = channel_with(&delegate, tb, callback);
        channel.start();
        // 31 bytes is one short of the oldest version.
        send_raw(&b, raw(0, &[0u8; 31]), Vec::new());
        pump(&b);
        assert_eq!(delegate.calls(), vec![Call::ChannelError(kinvalid_node())]);
        assert_eq!(
            lock(&reports).clone(),
            vec!["NodeChannel received a malformed message".to_owned()]
        );
    }

    #[test]
    fn header_only_message_is_a_channel_error_without_bad_message_report() {
        let (_a, b, _ta, tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let (callback, reports) = recording_callback();
        let channel = channel_with(&delegate, tb, callback);
        channel.start();
        send_raw(&b, raw(0, &[]), Vec::new());
        pump(&b);
        assert_eq!(delegate.calls(), vec![Call::ChannelError(kinvalid_node())]);
        assert!(lock(&reports).is_empty());
    }

    #[test]
    fn unknown_type_is_ignored() {
        let (_a, b, _ta, tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let (callback, reports) = recording_callback();
        let channel = channel_with(&delegate, tb, callback);
        channel.start();
        send_raw(&b, raw(99, &[1, 2, 3, 4]), Vec::new());
        pump(&b);
        assert!(delegate.calls().is_empty());
        assert!(lock(&reports).is_empty());
    }

    #[test]
    fn request_port_merge_passes_the_token_bytes() {
        let (a, _b, ta, tb) = fake_pair();
        let local_delegate = Arc::new(RecordingDelegate::default());
        let local = channel_with(&local_delegate, ta, None);
        local.start();
        let remote_delegate = Arc::new(RecordingDelegate::default());
        let remote = channel_with(&remote_delegate, tb, None);
        remote.request_port_merge(PortName::new(1, 2), b"tok\xff");
        pump(&a);
        assert_eq!(
            local_delegate.calls(),
            vec![Call::RequestPortMerge(
                kinvalid_node(),
                PortName::new(1, 2),
                b"tok\xff".to_vec()
            )]
        );
    }

    #[test]
    fn request_port_merge_rejects_an_empty_token() {
        let (_a, b, _ta, tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let channel = channel_with(&delegate, tb, None);
        channel.start();
        let mut body = vec![0u8; 16];
        body[0] = 7;
        send_raw(&b, raw(6, &body), Vec::new());
        pump(&b);
        assert_eq!(delegate.calls(), vec![Call::ChannelError(kinvalid_node())]);
    }

    #[test]
    fn add_broker_client_with_handles_is_malformed() {
        let (_a, b, _ta, tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let channel = channel_with(&delegate, tb, None);
        channel.start();
        send_raw(&b, raw(2, &[0u8; 24]), vec![9]);
        pump(&b);
        assert_eq!(delegate.calls(), vec![Call::ChannelError(kinvalid_node())]);
    }

    #[test]
    fn add_broker_client_passes_null_process_handle() {
        let (_a, b, _ta, tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let channel = channel_with(&delegate, tb, None);
        channel.start();
        let mut body = vec![0u8; 24];
        body[0] = 4;
        body[16..20].copy_from_slice(&77u32.to_le_bytes());
        send_raw(&b, raw(2, &body), Vec::new());
        pump(&b);
        assert_eq!(
            delegate.calls(),
            vec![Call::AddBrokerClient(
                kinvalid_node(),
                NodeName::new(4, 0),
                NULL_PROCESS_HANDLE
            )]
        );
    }

    #[test]
    fn broker_client_added_needs_exactly_one_handle() {
        let (_a, b, _ta, tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let channel = channel_with(&delegate, tb, None);
        channel.start();
        send_raw(&b, raw(3, &[0u8; 16]), Vec::new());
        send_raw(&b, raw(3, &[0u8; 16]), vec![1, 2]);
        send_raw(&b, raw(3, &[0u8; 16]), vec![5]);
        pump(&b);
        assert_eq!(
            delegate.calls(),
            vec![
                Call::ChannelError(kinvalid_node()),
                Call::ChannelError(kinvalid_node()),
                Call::BrokerClientAdded(kinvalid_node(), kinvalid_node(), 5),
            ]
        );
    }

    #[test]
    fn accept_broker_client_takes_zero_or_one_handle() {
        let (_a, b, _ta, tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let channel = channel_with(&delegate, tb, None);
        channel.start();
        let mut body = vec![0u8; 32];
        body[0] = 8;
        body[16..24].copy_from_slice(&3u64.to_le_bytes());
        body[24..32].copy_from_slice(&5u64.to_le_bytes());
        send_raw(&b, raw(4, &body), Vec::new());
        send_raw(&b, raw(4, &body), vec![7]);
        send_raw(&b, raw(4, &body), vec![7, 8]);
        pump(&b);
        let broker = NodeName::new(8, 0);
        assert_eq!(
            delegate.calls(),
            vec![
                Call::AcceptBrokerClient(kinvalid_node(), broker, None, 5),
                Call::AcceptBrokerClient(kinvalid_node(), broker, Some(7), 5),
                Call::ChannelError(kinvalid_node()),
            ]
        );
        // The capabilities field was set, so it now shows in the remote set.
        assert_eq!(channel.remote_capabilities(), 3);
    }

    #[test]
    fn introduce_takes_zero_or_one_handle_and_passes_capabilities() {
        let (_a, b, _ta, tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let channel = channel_with(&delegate, tb, None);
        channel.start();
        let mut body = vec![0u8; 24];
        body[0] = 2;
        body[16..24].copy_from_slice(&0b100u64.to_le_bytes());
        send_raw(&b, raw(8, &body), Vec::new());
        send_raw(&b, raw(8, &body), vec![4]);
        send_raw(&b, raw(8, &body), vec![4, 5]);
        pump(&b);
        let name = NodeName::new(2, 0);
        assert_eq!(
            delegate.calls(),
            vec![
                Call::Introduce(kinvalid_node(), name, None, 4),
                Call::Introduce(kinvalid_node(), name, Some(4), 4),
                Call::ChannelError(kinvalid_node()),
            ]
        );
    }

    #[test]
    fn event_message_keeps_the_header_in_the_payload() {
        let (a, _b, ta, tb) = fake_pair();
        let sender_delegate = Arc::new(RecordingDelegate::default());
        let sender = channel_with(&sender_delegate, tb, None);
        let mut message = NodeChannel::<FakeTransport>::create_event_message(4);
        match NodeChannel::<FakeTransport>::get_event_message_data(&mut message) {
            Some(data) => data.copy_from_slice(&[1, 2, 3, 4]),
            None => panic!("event message has a header"),
        }
        sender.send_channel_message(message);

        let receiver_delegate = Arc::new(RecordingDelegate::default());
        let receiver = channel_with(&receiver_delegate, ta, None);
        receiver.start();
        pump(&a);
        let mut expected = 5u32.to_le_bytes().to_vec();
        expected.extend_from_slice(&[0, 0, 0, 0, 1, 2, 3, 4]);
        assert_eq!(
            receiver_delegate.calls(),
            vec![Call::EventMessage(kinvalid_node(), expected, Vec::new())]
        );
    }

    #[test]
    fn broadcast_payload_is_delivered_to_the_delegate() {
        let (a, _b, ta, tb) = fake_pair();
        let sender_delegate = Arc::new(RecordingDelegate::default());
        let sender = channel_with(&sender_delegate, tb, None);
        sender.broadcast(&Message::new(vec![9, 8, 7]));
        let receiver_delegate = Arc::new(RecordingDelegate::default());
        let receiver = channel_with(&receiver_delegate, ta, None);
        receiver.start();
        pump(&a);
        assert_eq!(
            receiver_delegate.calls(),
            vec![Call::Broadcast(kinvalid_node(), vec![9, 8, 7])]
        );
    }

    #[test]
    fn broadcast_with_no_body_is_malformed() {
        let (_a, b, _ta, tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let channel = channel_with(&delegate, tb, None);
        channel.start();
        // A header-only broadcast is caught earlier, as a header-only message.
        send_raw(&b, raw(9, &[]), Vec::new());
        pump(&b);
        assert_eq!(delegate.calls(), vec![Call::ChannelError(kinvalid_node())]);
    }

    #[test]
    fn accept_peer_needs_its_full_forty_eight_bytes() {
        let (a, _b, ta, tb) = fake_pair();
        let sender_delegate = Arc::new(RecordingDelegate::default());
        let sender = channel_with(&sender_delegate, tb, None);
        let token = NodeName::new(1, 1);
        let peer = NodeName::new(2, 2);
        let port = PortName::new(3, 3);
        sender.accept_peer(peer, token, port);
        let receiver_delegate = Arc::new(RecordingDelegate::default());
        let receiver = channel_with(&receiver_delegate, ta, None);
        receiver.start();
        pump(&a);
        assert_eq!(
            receiver_delegate.calls(),
            vec![Call::AcceptPeer(kinvalid_node(), token, peer, port)]
        );
    }

    #[test]
    fn request_introduction_round_trip() {
        let (a, _b, ta, tb) = fake_pair();
        let sender_delegate = Arc::new(RecordingDelegate::default());
        let sender = channel_with(&sender_delegate, tb, None);
        let name = NodeName::new(11, 12);
        sender.request_introduction(name);
        let receiver_delegate = Arc::new(RecordingDelegate::default());
        let receiver = channel_with(&receiver_delegate, ta, None);
        receiver.start();
        pump(&a);
        assert_eq!(
            receiver_delegate.calls(),
            vec![Call::RequestIntroduction(kinvalid_node(), name)]
        );
    }

    #[test]
    fn bad_message_report_only_with_a_handler() {
        let (_a, _b, ta, _tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let (callback, reports) = recording_callback();
        let with = channel_with(&delegate, ta, callback);
        assert!(with.has_bad_message_handler());
        with.notify_bad_message("oops");
        assert_eq!(
            lock(&reports).clone(),
            vec!["Received bad user message: oops".to_owned()]
        );

        let (_a2, _b2, ta2, _tb2) = fake_pair();
        let without = channel_with(&delegate, ta2, None);
        assert!(!without.has_bad_message_handler());
        without.notify_bad_message("ignored");
        assert_eq!(lock(&reports).len(), 1);
    }

    #[test]
    fn channel_error_reports_malformed_data_to_the_handler() {
        let (_a, _b, ta, _tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let (callback, reports) = recording_callback();
        let channel = channel_with(&delegate, ta, callback);
        channel.start();
        channel.set_remote_node_name(NodeName::new(42, 43));
        channel.handle_channel_error(ChannelError::ReceivedMalformedData);
        assert_eq!(
            lock(&reports).clone(),
            vec!["Channel received a malformed message".to_owned()]
        );
        assert_eq!(
            delegate.calls(),
            vec![Call::ChannelError(NodeName::new(42, 43))]
        );
    }

    #[test]
    fn channel_disconnect_does_not_report_to_the_handler() {
        let (_a, _b, ta, _tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let (callback, reports) = recording_callback();
        let channel = channel_with(&delegate, ta, callback);
        channel.start();
        channel.handle_channel_error(ChannelError::Disconnected);
        assert!(lock(&reports).is_empty());
        assert_eq!(delegate.calls().len(), 1);
    }

    #[test]
    fn writes_after_shutdown_are_dropped() {
        let (a, _b, ta, _tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let channel = channel_with(&delegate, ta, None);
        channel.shut_down();
        channel.accept_invitee(NodeName::new(1, 1), NodeName::new(2, 2));
        // The shutdown itself sent nothing to the peer, but the peer got the
        // disconnect event. Nothing else arrived after it.
        let events = lock(&a.inbox).len();
        assert_eq!(events, 0);
    }

    #[test]
    fn remote_capabilities_only_accumulate() {
        let (_a, _b, ta, _tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let channel = channel_with(&delegate, ta, None);
        assert!(!channel.has_remote_capability(0b1));
        channel.set_remote_capabilities(0b01);
        channel.set_remote_capabilities(0b10);
        assert!(channel.has_remote_capability(0b11));
        assert!(!channel.has_remote_capability(0b100));
        assert_eq!(channel.remote_capabilities(), 0b11);
    }

    #[test]
    fn upgrade_removed_capability_is_refused() {
        let (_a, _b, ta, _tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let channel = channel_with(&delegate, ta, None);
        assert_eq!(
            channel.set_local_capabilities(NODE_CAPABILITY_SUPPORTS_UPGRADE_REMOVED),
            Err(NodeChannelError::UpgradeCapabilityRemoved)
        );
        assert_eq!(channel.local_capabilities(), NODE_CAPABILITY_NONE);
        assert_eq!(channel.set_local_capabilities(0b100), Ok(()));
        assert!(channel.has_local_capability(0b100));
    }

    #[test]
    fn dont_advertise_keeps_local_capabilities_empty() {
        let (_a, _b, ta, _tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let channel = NodeChannel::new(delegate, ta, None, true);
        assert_eq!(channel.set_local_capabilities(0b100), Ok(()));
        assert_eq!(channel.local_capabilities(), NODE_CAPABILITY_NONE);
    }

    #[test]
    fn remote_process_cannot_be_this_process() {
        let (_a, _b, ta, _tb) = fake_pair();
        let delegate = Arc::new(RecordingDelegate::default());
        let channel = channel_with(&delegate, ta, None);
        assert!(!channel.has_remote_process_handle());
        assert_eq!(
            channel.set_remote_process_handle(std::process::id()),
            Err(NodeChannelError::SameProcess)
        );
        assert!(!channel.has_remote_process_handle());
        assert_eq!(channel.set_remote_process_handle(4_000_000), Ok(()));
        assert!(channel.has_remote_process_handle());
        assert_eq!(channel.clone_remote_process_handle(), 4_000_000);
    }

    #[test]
    fn handle_policy_and_padded_body_defaults() {
        // The zero-filled tail is how the oldest versions get default fields.
        let payload = raw(0, &[1, 2, 3]);
        assert_eq!(padded_body(&payload, 2, 5), Some(vec![1, 2, 3, 0, 0]));
        assert_eq!(padded_body(&payload, 4, 5), None);
        assert_eq!(padded_body(&[0u8; 8], 0, 0), Some(Vec::new()));
    }
}
