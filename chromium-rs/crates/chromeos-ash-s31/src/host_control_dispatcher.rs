// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/host_control_dispatcher.{h,cc}`.
//!
//! [`HostControlDispatcher`] dispatches the incoming messages of the control
//! channel to a [`HostStub`] or a [`ClipboardStub`]. It also implements
//! [`ClientStub`] for the outgoing messages.
//!
//! The C++ `ChannelDispatcherBase` owns the message pipe and calls the virtual
//! `OnIncomingMessage()`. Here the base is composed, and the incoming side is the
//! [`IncomingMessageHandler`] `HostControlIncoming`, which holds the stubs and the
//! messages that wait for the host stub. The stubs are `Rc<RefCell<dyn ...>>`
//! rather than raw pointers, and the `DCHECK`s of the C++ are not made.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_proto::remoting::proto::control::{
    ActiveDisplay, Capabilities, CursorShapeInfo, ExtensionMessage, HostCursorPosition,
    KeyboardLayout, MicrophoneControl, PairingResponse, TransportInfo, VideoLayout,
};
use chromium_proto::remoting::proto::event::ClipboardEvent;
use chromium_proto::remoting::proto::internal::ControlMessage;
use remoting_base_s1::constants::CONTROL_CHANNEL_NAME;
use remoting_base_s2::protocol::client_stub::ClientStub;
use remoting_base_s2::protocol::clipboard_stub::ClipboardStub;
use remoting_base_s2::protocol::cursor_shape_stub::CursorShapeStub;
use remoting_base_s2::protocol::host_stub::HostStub;
use remoting_base_s2::protocol::keyboard_layout_stub::KeyboardLayoutStub;
use remoting_base_s2::protocol::message_pipe::MessageLite;
use remoting_base_s2::protocol::microphone_stub::MicrophoneStub;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_protocol_s4::channel_dispatcher_base::{
    ChannelDispatcherBase, IncomingMessageHandler,
};
use remoting_protocol_s4::message_serialization::parse_message;

/// The default size of the outgoing messages, 64 KiB. It is the size expected to
/// be supported in the absence of a higher value negotiated via SDP.
const DEFAULT_MAX_MESSAGE_SIZE: usize = 64 * 1024;

/// The incoming side of the dispatcher: the stubs, and the messages that were
/// received before the host stub was set.
struct HostControlIncoming {
    state: RefCell<IncomingState>,
}

#[derive(Default)]
struct IncomingState {
    clipboard_stub: Option<Rc<RefCell<dyn ClipboardStub>>>,
    host_stub: Option<Rc<RefCell<dyn HostStub>>>,
    // Messages that have been received before `set_host_stub` is called.
    pending_messages: VecDeque<Box<CompoundBuffer>>,
}

impl IncomingMessageHandler for HostControlIncoming {
    fn on_incoming_message(&self, buffer: Box<CompoundBuffer>) {
        let host_stub = self.state.borrow().host_stub.clone();
        let Some(host_stub) = host_stub else {
            // HOST_LOG: a message that arrives before the host stub is set waits.
            self.state.borrow_mut().pending_messages.push_back(buffer);
            return;
        };

        let Some(message) = parse_message::<ControlMessage>(&buffer) else {
            return;
        };

        // The validation of each message is in its handler below, as in the C++.
        if message.has_clipboard_event() {
            let clipboard_stub = self.state.borrow().clipboard_stub.clone();
            // LOG(WARNING): the clipboard event is ignored when no clipboard stub is set.
            if let Some(clipboard_stub) = clipboard_stub {
                clipboard_stub
                    .borrow_mut()
                    .inject_clipboard_event(message.clipboard_event());
            }
        } else if message.has_client_resolution() {
            let resolution = message.client_resolution();
            if (resolution.has_width_pixels() && resolution.width_pixels() <= 0)
                || (resolution.has_height_pixels() && resolution.height_pixels() <= 0)
            {
                // LOG(ERROR): received an invalid ClientResolution message.
                return;
            }
            host_stub.borrow_mut().notify_client_resolution(resolution);
        } else if message.has_video_control() {
            host_stub
                .borrow_mut()
                .control_video(message.video_control());
        } else if message.has_audio_control() {
            host_stub
                .borrow_mut()
                .control_audio(message.audio_control());
        } else if message.has_capabilities() {
            host_stub
                .borrow_mut()
                .set_capabilities(message.capabilities());
        } else if message.has_pairing_request() {
            host_stub
                .borrow_mut()
                .request_pairing(message.pairing_request());
        } else if message.has_extension_message() {
            host_stub
                .borrow_mut()
                .deliver_client_message(message.extension_message());
        } else if message.has_select_display() {
            host_stub
                .borrow_mut()
                .select_desktop_display(message.select_display());
        } else if message.has_peer_connection_parameters() {
            host_stub
                .borrow_mut()
                .control_peer_connection(message.peer_connection_parameters());
        } else if message.has_video_layout() {
            host_stub
                .borrow_mut()
                .set_video_layout(message.video_layout());
        } else if message.has_cursor_shape() {
            // LOG(WARNING): Unexpected control message received: CursorShape
        } else if message.has_pairing_response() {
            // LOG(WARNING): Unexpected control message received: PairingResponse
        } else if message.has_keyboard_layout() {
            // LOG(WARNING): Unexpected control message received: KeyboardLayout
        } else if message.has_transport_info() {
            // LOG(WARNING): Unexpected control message received: TransportInfo
        } else if message.has_active_display_changed() {
            // LOG(WARNING): Unexpected control message received: ActiveDisplayChanged
        } else {
            // LOG(WARNING): Unknown control message received
        }
    }
}

/// `HostControlDispatcher`.
pub struct HostControlDispatcher {
    base: ChannelDispatcherBase,
    incoming: Rc<HostControlIncoming>,
    // The maximum size of outgoing messages. It is used so that the clipboard and
    // cursor messages that the client cannot receive are not sent.
    max_message_size: usize,
}

impl Default for HostControlDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl HostControlDispatcher {
    pub fn new() -> Self {
        let incoming = Rc::new(HostControlIncoming {
            state: RefCell::new(IncomingState::default()),
        });
        let handler: Rc<dyn IncomingMessageHandler> = incoming.clone();
        Self {
            base: ChannelDispatcherBase::new(CONTROL_CHANNEL_NAME, handler),
            incoming,
            max_message_size: DEFAULT_MAX_MESSAGE_SIZE,
        }
    }

    /// The channel dispatcher base, which owns the message pipe.
    pub fn base(&self) -> &ChannelDispatcherBase {
        &self.base
    }

    /// `set_clipboard_stub()`. The stub receives each incoming clipboard message.
    pub fn set_clipboard_stub(&self, clipboard_stub: Rc<RefCell<dyn ClipboardStub>>) {
        self.incoming.state.borrow_mut().clipboard_stub = Some(clipboard_stub);
    }

    /// `set_host_stub()`. The stub receives each incoming control message. The
    /// messages that were received before this call are delivered now, in order.
    pub fn set_host_stub(&self, host_stub: Rc<RefCell<dyn HostStub>>) {
        self.incoming.state.borrow_mut().host_stub = Some(host_stub);
        loop {
            // The state is not borrowed while the message is handled.
            let next = self
                .incoming
                .state
                .borrow_mut()
                .pending_messages
                .pop_front();
            match next {
                Some(buffer) => self.incoming.on_incoming_message(buffer),
                None => break,
            }
        }
    }

    /// `set_max_message_size()`. Clipboard updates and cursor shapes that are larger
    /// than the maximum message size are dropped.
    pub fn set_max_message_size(&mut self, max_message_size: usize) {
        // LOG(INFO): the maximum message size is set.
        self.max_message_size = max_message_size;
    }

    /// Sends `control_message` unless it is larger than the maximum message size.
    fn send_if_fits(&self, control_message: ControlMessage) {
        let mut encoded = Vec::new();
        control_message.serialize_to(&mut encoded);
        let message_size = encoded.len();
        if message_size > self.max_message_size {
            // Better to drop the event than drop the connection, which can happen if
            // the browser receives a message larger than it can handle.
            // LOG(WARNING): the message is dropped, as it is larger than the maximum.
            return;
        }
        self.send(control_message);
    }

    /// Sends `control_message` on the control channel.
    fn send(&self, control_message: ControlMessage) {
        self.base.send(&control_message, Box::new(|| {}));
    }
}

impl ClientStub for HostControlDispatcher {
    /// `SetCapabilities()`.
    fn set_capabilities(&mut self, capabilities: &Capabilities) {
        self.send(ControlMessage {
            capabilities: Some(capabilities.clone()),
            ..ControlMessage::default()
        });
    }

    /// `SetPairingResponse()`.
    fn set_pairing_response(&mut self, pairing_response: &PairingResponse) {
        self.send(ControlMessage {
            pairing_response: Some(pairing_response.clone()),
            ..ControlMessage::default()
        });
    }

    /// `DeliverHostMessage()`.
    fn deliver_host_message(&mut self, message: &ExtensionMessage) {
        self.send(ControlMessage {
            extension_message: Some(message.clone()),
            ..ControlMessage::default()
        });
    }

    /// `SetVideoLayout()`.
    fn set_video_layout(&mut self, layout: &VideoLayout) {
        self.send(ControlMessage {
            video_layout: Some(layout.clone()),
            ..ControlMessage::default()
        });
    }

    /// `SetTransportInfo()`.
    fn set_transport_info(&mut self, transport_info: &TransportInfo) {
        self.send(ControlMessage {
            transport_info: Some(transport_info.clone()),
            ..ControlMessage::default()
        });
    }

    /// `SetActiveDisplay()`.
    fn set_active_display(&mut self, active_display: &ActiveDisplay) {
        self.send(ControlMessage {
            active_display_changed: Some(active_display.clone()),
            ..ControlMessage::default()
        });
    }
}

impl MicrophoneStub for HostControlDispatcher {
    /// `ControlMicrophone()`.
    fn control_microphone(&mut self, control: &MicrophoneControl) {
        self.send(ControlMessage {
            microphone_control: Some(control.clone()),
            ..ControlMessage::default()
        });
    }
}

impl ClipboardStub for HostControlDispatcher {
    /// `InjectClipboardEvent()`. The event is dropped when it is too large.
    fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
        self.send_if_fits(ControlMessage {
            clipboard_event: Some(event.clone()),
            ..ControlMessage::default()
        });
    }
}

impl CursorShapeStub for HostControlDispatcher {
    /// `SetCursorShape()`. The cursor is dropped when it is too large.
    fn set_cursor_shape(&mut self, cursor_shape: &CursorShapeInfo) {
        self.send_if_fits(ControlMessage {
            cursor_shape: Some(cursor_shape.clone()),
            ..ControlMessage::default()
        });
    }

    /// `SetHostCursorPosition()`.
    fn set_host_cursor_position(&mut self, position: &HostCursorPosition) {
        self.send(ControlMessage {
            host_cursor_position: Some(position.clone()),
            ..ControlMessage::default()
        });
    }
}

impl KeyboardLayoutStub for HostControlDispatcher {
    /// `SetKeyboardLayout()`.
    fn set_keyboard_layout(&mut self, layout: &KeyboardLayout) {
        self.send(ControlMessage {
            keyboard_layout: Some(layout.clone()),
            ..ControlMessage::default()
        });
    }
}
