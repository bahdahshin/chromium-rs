// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/connection_to_host.{h,cc}`.
//!
//! The stubs, the renderer and the callback belong to the caller, and the
//! connection keeps only a weak pointer to them, as the C++ header asks. The
//! caller must keep them alive, so a weak pointer that has expired is not used.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_lens_s1::thread_wrapper::SingleThreadTaskRunner;
use remoting_base_s2::protocol::client_stub::ClientStub;
use remoting_base_s2::protocol::clipboard_stub::ClipboardStub;
use remoting_base_s2::protocol::errors::ErrorCode;
use remoting_base_s2::protocol::host_stub::HostStub;
use remoting_base_s2::protocol::input_stub::InputStub;
use remoting_base_s2::protocol::network_settings::NetworkSettings;
use remoting_base_s2::protocol::session::Session;
use remoting_base_s2::protocol::transport::TransportRoute;

use crate::audio_stub::AudioStub;

/// `ConnectionToHost::State`. The values are the C++ order, which the user
/// interfaces depend on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Initializing = 0,
    Connecting = 1,
    Authenticated = 2,
    Connected = 3,
    Failed = 4,
    Closed = 5,
}

/// `ConnectionToHost::StateToString()`: the name of `state`, such as
/// `"INITIALIZING"`.
pub fn state_to_string(state: State) -> &'static str {
    match state {
        State::Initializing => "INITIALIZING",
        State::Connecting => "CONNECTING",
        State::Authenticated => "AUTHENTICATED",
        State::Connected => "CONNECTED",
        State::Closed => "CLOSED",
        State::Failed => "FAILED",
    }
}

/// `ConnectionToHost::HostEventCallback`: told about the state of a connection.
pub trait HostEventCallback {
    /// Called when the state of the connection changes.
    fn on_connection_state(&mut self, state: State, error: ErrorCode);

    /// Called when the ready state of the connection changes. When `ready` is
    /// false, some data from the peers may be delayed, which the UI shows as a
    /// temporarily broken connection.
    fn on_connection_ready(&mut self, ready: bool);

    /// Called when the route type (direct, STUN or relayed) changes.
    fn on_route_changed(&mut self, channel_name: &str, route: &TransportRoute);
}

/// `ConnectionToHost`: a connection to a host.
pub trait ConnectionToHost {
    /// The session that `connect` takes.
    type Session: Session + ?Sized;
    /// `TransportContext`, which is not ported.
    type TransportContext: ?Sized;
    /// The renderer of the video stream (`VideoRenderer`).
    type VideoRenderer: crate::video_renderer::VideoRenderer + ?Sized;

    /// Sets the stub that handles the messages from the host.
    fn set_client_stub(&mut self, client_stub: Weak<RefCell<dyn ClientStub>>);

    /// Sets the stub that handles the clipboard events from the host.
    fn set_clipboard_stub(&mut self, clipboard_stub: Weak<RefCell<dyn ClipboardStub>>);

    /// Sets the renderer of the video stream.
    fn set_video_renderer(&mut self, video_renderer: Weak<RefCell<Self::VideoRenderer>>);

    /// Initializes the audio stream. Must be called before `connect`.
    /// `audio_decode_task_runner` does the audio decoding, and `audio_stub`
    /// receives the packets on the main thread.
    fn initialize_audio(
        &mut self,
        audio_decode_task_runner: Rc<dyn SingleThreadTaskRunner>,
        audio_stub: Weak<RefCell<dyn AudioStub>>,
    );

    /// Starts a connection with `session`. `event_callback` is told about the
    /// state of the connection, and must outlive the connection. The stubs must
    /// be set before this call.
    fn connect(
        &mut self,
        session: Box<Self::Session>,
        transport_context: Rc<Self::TransportContext>,
        event_callback: Weak<RefCell<dyn HostEventCallback>>,
    );

    /// Disconnects from the host with `error`.
    fn disconnect(&mut self, error: ErrorCode);

    /// Applies the network settings. The connection may be blocked until this
    /// is called.
    fn apply_network_settings(&mut self, settings: &NetworkSettings);

    /// The stub that forwards clipboard events to the host.
    fn clipboard_forwarder(&mut self) -> &mut dyn ClipboardStub;

    /// The stub that sends host messages to the host.
    fn host_stub(&mut self) -> &mut dyn HostStub;

    /// The stub that sends input events to the host.
    fn input_stub(&mut self) -> &mut dyn InputStub;

    /// The current state of the connection.
    fn state(&self) -> State;
}
