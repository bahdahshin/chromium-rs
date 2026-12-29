// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/client_control_dispatcher.{h,cc}`.
//!
//! [`ClientControlDispatcher`] dispatches the incoming messages of the control
//! channel to a [`ClientStub`] or a [`ClipboardStub`]. It also implements
//! [`ClipboardStub`] and [`HostStub`] for the outgoing messages.
//!
//! As in `host_control_dispatcher`, the base [`ChannelDispatcherBase`] is composed,
//! and the incoming side is the [`IncomingMessageHandler`]
//! `ClientControlIncoming`, which holds the stubs as `Rc<RefCell<dyn ...>>`.
//! The `DCHECK`s of the C++ are not made. A message whose stub is not set is
//! dropped.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_proto::remoting::proto::control::{
    AudioControl, Capabilities, ClientResolution, CursorShapeInfo, ExtensionMessage,
    PairingRequest, PeerConnectionParameters, SelectDesktopDisplayRequest, VideoControl,
    VideoLayout,
};
use chromium_proto::remoting::proto::event::ClipboardEvent;
use chromium_proto::remoting::proto::internal::ControlMessage;
use remoting_base_s1::constants::CONTROL_CHANNEL_NAME;
use remoting_base_s2::protocol::client_stub::ClientStub;
use remoting_base_s2::protocol::clipboard_stub::ClipboardStub;
use remoting_base_s2::protocol::host_stub::HostStub;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_protocol_s4::channel_dispatcher_base::{
    ChannelDispatcherBase, IncomingMessageHandler,
};
use remoting_protocol_s4::message_serialization::parse_message;

/// 32-bit BGRA is 4 bytes per pixel.
const BYTES_PER_PIXEL: u64 = 4;

/// The largest width and height of a cursor, `SHRT_MAX / 2`. The limit keeps the
/// size of the cursor data from overflowing.
const MAX_CURSOR_DIMENSION: i32 = i16::MAX as i32 / 2;

/// The incoming side of the dispatcher: the stubs that the messages go to.
struct ClientControlIncoming {
    state: RefCell<IncomingState>,
}

#[derive(Default)]
struct IncomingState {
    client_stub: Option<Rc<RefCell<dyn ClientStub>>>,
    clipboard_stub: Option<Rc<RefCell<dyn ClipboardStub>>>,
}

impl IncomingMessageHandler for ClientControlIncoming {
    /// `OnIncomingMessage()`.
    fn on_incoming_message(&self, buffer: Box<CompoundBuffer>) {
        let Some(message) = parse_message::<ControlMessage>(&buffer) else {
            return;
        };
        let (client_stub, clipboard_stub) = {
            let state = self.state.borrow();
            (state.client_stub.clone(), state.clipboard_stub.clone())
        };

        if message.has_clipboard_event() {
            if let Some(clipboard_stub) = clipboard_stub {
                clipboard_stub
                    .borrow_mut()
                    .inject_clipboard_event(message.clipboard_event());
            }
            return;
        }

        // Every other message goes to the client stub.
        let Some(client_stub) = client_stub else {
            return;
        };
        let mut client = client_stub.borrow_mut();

        if message.has_capabilities() {
            client.set_capabilities(message.capabilities());
        } else if message.has_cursor_shape() {
            if cursor_shape_is_valid(message.cursor_shape()) {
                client.set_cursor_shape(message.cursor_shape());
            }
        } else if message.has_pairing_response() {
            client.set_pairing_response(message.pairing_response());
        } else if message.has_extension_message() {
            client.deliver_host_message(message.extension_message());
        } else if message.has_video_layout() {
            client.set_video_layout(message.video_layout());
        } else if message.has_microphone_control() {
            client.control_microphone(message.microphone_control());
        } else {
            // LOG(WARNING): unknown control message received.
        }
    }
}

/// `CursorShapeIsValid()`. A cursor has all of its fields, its dimensions are in
/// range, and its data holds all of its pixels.
fn cursor_shape_is_valid(cursor_shape: &CursorShapeInfo) -> bool {
    if !cursor_shape.has_data()
        || !cursor_shape.has_width()
        || !cursor_shape.has_height()
        || !cursor_shape.has_hotspot_x()
        || !cursor_shape.has_hotspot_y()
    {
        // LOG(ERROR): the cursor shape is missing required fields.
        return false;
    }

    let width = cursor_shape.width();
    let height = cursor_shape.height();

    // Verify that the width and height are within sane limits. Otherwise integer
    // overflow can occur while calculating the total size of the cursor.
    if !(0..=MAX_CURSOR_DIMENSION).contains(&width) || !(0..=MAX_CURSOR_DIMENSION).contains(&height)
    {
        // LOG(ERROR): the cursor dimensions are out of bounds for SetCursor.
        return false;
    }

    let cursor_total_bytes =
        u64::from(width.unsigned_abs()) * u64::from(height.unsigned_abs()) * BYTES_PER_PIXEL;
    if (cursor_shape.data().len() as u64) < cursor_total_bytes {
        // LOG(ERROR): the cursor data is shorter than the cursor.
        return false;
    }
    true
}

/// `ClientControlDispatcher`. A clone is another handle to the same dispatcher,
/// so that one object can hold the dispatcher as a [`HostStub`] and another as
/// a [`ClipboardStub`]. The dispatcher is destroyed with its last handle.
#[derive(Clone)]
pub struct ClientControlDispatcher {
    base: Rc<ChannelDispatcherBase>,
    incoming: Rc<ClientControlIncoming>,
}

impl Default for ClientControlDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl ClientControlDispatcher {
    pub fn new() -> Self {
        let incoming = Rc::new(ClientControlIncoming {
            state: RefCell::new(IncomingState::default()),
        });
        let handler: Rc<dyn IncomingMessageHandler> = incoming.clone();
        Self {
            base: Rc::new(ChannelDispatcherBase::new(CONTROL_CHANNEL_NAME, handler)),
            incoming,
        }
    }

    /// The channel dispatcher base, which owns the message pipe.
    pub fn base(&self) -> &ChannelDispatcherBase {
        &self.base
    }

    /// `set_client_stub()`. The stub receives each incoming control message.
    pub fn set_client_stub(&self, client_stub: Rc<RefCell<dyn ClientStub>>) {
        self.incoming.state.borrow_mut().client_stub = Some(client_stub);
    }

    /// `set_clipboard_stub()`. The stub receives each incoming clipboard message.
    pub fn set_clipboard_stub(&self, clipboard_stub: Rc<RefCell<dyn ClipboardStub>>) {
        self.incoming.state.borrow_mut().clipboard_stub = Some(clipboard_stub);
    }

    /// Sends `control_message` on the control channel.
    fn send(&self, control_message: ControlMessage) {
        self.base.send(&control_message, Box::new(|| {}));
    }
}

impl ClipboardStub for ClientControlDispatcher {
    /// `InjectClipboardEvent()`.
    fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
        self.send(ControlMessage {
            clipboard_event: Some(event.clone()),
            ..ControlMessage::default()
        });
    }
}

impl HostStub for ClientControlDispatcher {
    /// `NotifyClientResolution()`.
    fn notify_client_resolution(&mut self, resolution: &ClientResolution) {
        self.send(ControlMessage {
            client_resolution: Some(resolution.clone()),
            ..ControlMessage::default()
        });
    }

    /// `ControlVideo()`.
    fn control_video(&mut self, video_control: &VideoControl) {
        self.send(ControlMessage {
            video_control: Some(video_control.clone()),
            ..ControlMessage::default()
        });
    }

    /// `ControlAudio()`.
    fn control_audio(&mut self, audio_control: &AudioControl) {
        self.send(ControlMessage {
            audio_control: Some(audio_control.clone()),
            ..ControlMessage::default()
        });
    }

    /// `SetCapabilities()`.
    fn set_capabilities(&mut self, capabilities: &Capabilities) {
        self.send(ControlMessage {
            capabilities: Some(capabilities.clone()),
            ..ControlMessage::default()
        });
    }

    /// `RequestPairing()`.
    fn request_pairing(&mut self, pairing_request: &PairingRequest) {
        self.send(ControlMessage {
            pairing_request: Some(pairing_request.clone()),
            ..ControlMessage::default()
        });
    }

    /// `DeliverClientMessage()`.
    fn deliver_client_message(&mut self, message: &ExtensionMessage) {
        self.send(ControlMessage {
            extension_message: Some(message.clone()),
            ..ControlMessage::default()
        });
    }

    /// `SelectDesktopDisplay()`.
    fn select_desktop_display(&mut self, select_display: &SelectDesktopDisplayRequest) {
        self.send(ControlMessage {
            select_display: Some(select_display.clone()),
            ..ControlMessage::default()
        });
    }

    /// `ControlPeerConnection()`.
    fn control_peer_connection(&mut self, parameters: &PeerConnectionParameters) {
        self.send(ControlMessage {
            peer_connection_parameters: Some(parameters.clone()),
            ..ControlMessage::default()
        });
    }

    /// `SetVideoLayout()`.
    fn set_video_layout(&mut self, video_layout: &VideoLayout) {
        self.send(ControlMessage {
            video_layout: Some(video_layout.clone()),
            ..ControlMessage::default()
        });
    }
}
