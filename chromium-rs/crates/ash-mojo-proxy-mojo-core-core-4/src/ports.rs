// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of the ports layer (core/ports/name.h, core/ports/node.h, the
//! node controller and the watcher set) that the dispatchers call.
//!
//! None of these files are in this slice. The caller supplies a `NodeHost`
//! that wraps the real node. The dispatchers in this crate only see the
//! types and calls below. The names and result codes are the C++ ones.

use std::sync::Arc;

use crate::handle_signals_state::HandleSignalsState;
use crate::types::{MojoHandle, MojoResult};

/// `ports::Name`, the 128-bit identifier of a port or node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PortName {
    pub v1: u64,
    pub v2: u64,
}

impl PortName {
    pub const fn new(v1: u64, v2: u64) -> Self {
        Self { v1, v2 }
    }
}

/// `ports::NodeName`, the 128-bit identifier of a node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeName {
    pub v1: u64,
    pub v2: u64,
}

impl NodeName {
    pub const fn new(v1: u64, v2: u64) -> Self {
        Self { v1, v2 }
    }
}

/// `ports::PortRef`. In C++ it is a reference to a port, and it keeps the
/// port alive. Here a port is only its name, and the `NodeHost` finds the
/// port by that name. The dispatchers never use the lifetime of the port
/// directly, so this loses nothing they depend on.
pub type PortRef = PortName;

/// `ports::PortStatus`: what a dispatcher reads about its port.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PortStatus {
    pub has_messages: bool,
    pub receiving_messages: bool,
    pub peer_closed: bool,
    pub peer_remote: bool,
    pub queued_message_count: usize,
    pub queued_num_bytes: usize,
    pub unacknowledged_message_count: usize,
}

/// `ports::Result`, an `int`. Zero is success.
pub type PortsResult = i32;

pub const PORTS_OK: PortsResult = 0;
pub const ERROR_PORT_UNKNOWN: PortsResult = -10;
pub const ERROR_PORT_EXISTS: PortsResult = -11;
pub const ERROR_PORT_STATE_UNEXPECTED: PortsResult = -12;
pub const ERROR_PORT_CANNOT_SEND_SELF: PortsResult = -13;
pub const ERROR_PORT_PEER_CLOSED: PortsResult = -14;
pub const ERROR_PORT_CANNOT_SEND_PEER: PortsResult = -15;

/// `PortObserver` from `NodeController`. The node calls it when a port's
/// status changes. It may run on any thread.
pub trait PortObserver: Send + Sync {
    fn on_port_status_changed(&self);
}

/// The watchers of one handle (`WatcherSet`). Its code is not in this slice.
pub trait WatcherSet<W>: Send {
    /// Adds a watch. `state` is the current signal state of the handle.
    fn add(&mut self, watcher: W, context: usize, state: HandleSignalsState) -> MojoResult;

    /// Removes the watch for `watcher` and `context`.
    fn remove(&mut self, watcher: &W, context: usize) -> MojoResult;

    /// Tells the watches that the signal state changed.
    fn notify_state(&mut self, state: HandleSignalsState);

    /// Tells the watches that the handle is closed.
    fn notify_closed(&mut self);
}

/// What the message-pipe and invitation dispatchers need from the node.
///
/// The C++ code calls `Core::Get()->GetNodeController()` and then
/// `->node()` for these. The Rust code takes them through this trait.
pub trait NodeHost: Send + Sync + Sized + 'static {
    /// `ports::UserMessageEvent`, the message that a port sends.
    type Message: Send;
    /// `scoped_refptr<WatcherDispatcher>`.
    type Watcher: Send + Sync;
    /// The watch set of each message pipe.
    type Watchers: WatcherSet<Self::Watcher>;

    fn new_watcher_set(&self) -> Self::Watchers;

    /// `Node::SendUserMessage`.
    fn send_user_message(&self, port: PortRef, message: Self::Message) -> PortsResult;

    /// `Node::GetMessage` with no filter. Returns the result, and the message
    /// if there is one.
    fn get_message(&self, port: PortRef) -> (PortsResult, Option<Self::Message>);

    /// `Node::GetStatus`. Returns `None` if the port is unknown.
    fn get_status(&self, port: PortRef) -> Option<PortStatus>;

    /// `Node::SetAcknowledgeRequestInterval`.
    fn set_acknowledge_request_interval(&self, port: PortRef, interval: u64);

    /// `NodeController::SetPortObserver`. `None` clears the observer.
    fn set_port_observer(&self, port: PortRef, observer: Option<Arc<dyn PortObserver>>);

    /// `NodeController::MergeLocalPorts`.
    fn merge_local_ports(&self, port0: PortRef, port1: PortRef) -> PortsResult;

    /// `NodeController::ClosePort`.
    fn close_port(&self, port: PortRef);

    /// `Node::GetPort`. Returns `None` if the name is not a known port.
    fn get_port(&self, name: PortName) -> Option<PortRef>;

    /// `Core::CreatePartialMessagePipe`. Returns `MOJO_HANDLE_INVALID` on
    /// failure.
    fn create_partial_message_pipe(&self, port: PortRef) -> MojoHandle;
}
