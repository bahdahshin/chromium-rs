// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The receiver of messages from the host, on the client. Ports
//! `remoting/protocol/client_stub.h`.

use chromium_proto::remoting::proto::control::{
    ActiveDisplay, Capabilities, ExtensionMessage, PairingResponse, TransportInfo, VideoLayout,
};

use super::clipboard_stub::ClipboardStub;
use super::cursor_shape_stub::CursorShapeStub;
use super::keyboard_layout_stub::KeyboardLayoutStub;
use super::microphone_stub::MicrophoneStub;

/// The stub of the client. It receives the clipboard, cursor, keyboard layout
/// and microphone messages through its supertraits.
pub trait ClientStub:
    ClipboardStub + CursorShapeStub + KeyboardLayoutStub + MicrophoneStub
{
    /// Passes the set of capabilities supported by the host to the client.
    fn set_capabilities(&mut self, capabilities: &Capabilities);
    /// Passes a pairing response message to the client.
    fn set_pairing_response(&mut self, pairing_response: &PairingResponse);
    /// Delivers an extension message from the host to the client.
    fn deliver_host_message(&mut self, message: &ExtensionMessage);
    /// Sets the video layout.
    fn set_video_layout(&mut self, video_layout: &VideoLayout);
    /// Passes the host's transport info to the client.
    fn set_transport_info(&mut self, transport_info: &TransportInfo);
    /// Sends the host's active display to the client. This is sent whenever the
    /// screen id of the active window changes.
    fn set_active_display(&mut self, active_display: &ActiveDisplay);
}
