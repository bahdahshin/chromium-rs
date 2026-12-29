// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/connection_to_client.h`, which is an interface.
//!
//! `Buffer` is the buffer type of the message pipes (`CompoundBuffer` in C++,
//! which is not ported). The associated types are the classes of the C++
//! interface that are not ported in this slice: the transport and the event
//! log of the connection.
//!
//! ## Not ported
//!
//! - `ConnectionToClient::GetWeakPtr`: a Rust trait object cannot make a weak
//!   pointer to itself. The owner of the connection makes the `Weak` pointer
//!   with `Rc::downgrade`.

use std::cell::RefCell;
use std::rc::Weak;

use remoting_base_s1::fifo_buffer::FifoBufferWriter;
use remoting_base_s2::protocol::audio_sample_info::AudioSampleInfo;
use remoting_base_s2::protocol::audio_source::AudioSource;
use remoting_base_s2::protocol::client_stub::ClientStub;
use remoting_base_s2::protocol::clipboard_stub::ClipboardStub;
use remoting_base_s2::protocol::desktop_capturer::DesktopCapturer;
use remoting_base_s2::protocol::errors::ErrorCode;
use remoting_base_s2::protocol::host_stub::HostStub;
use remoting_base_s2::protocol::input_stub::InputStub;
use remoting_base_s2::protocol::message_pipe::MessagePipe;
use remoting_base_s2::protocol::network_settings::NetworkSettings;
use remoting_base_s2::protocol::peer_connection_controls::PeerConnectionControls;
use remoting_base_s2::protocol::transport::{Transport, TransportRoute};
use remoting_base_s2::session_options::SessionOptions;
use remoting_base_s2::source_location::SourceLocation;

use crate::audio_stream::AudioStream;
use crate::video_stream::VideoStream;

/// Receives the events of a connection. The methods take `&self`, since the
/// connection keeps only a weak pointer to the handler.
pub trait ConnectionToClientEventHandler<Buffer: ?Sized> {
    /// Called to request creation of video streams. May be called before or
    /// after `on_connection_channels_connected`.
    fn create_media_streams(&self);

    /// Called when the network connection is authenticated and all channels are
    /// connected.
    fn on_connection_channels_connected(&self);

    /// Called when the transport protocol (TCP/UDP) changes and all channels are
    /// connected.
    fn on_transport_protocol_change(&self, protocol: &str);

    /// Called on notification of a route change event, which happens when a
    /// channel is connected.
    fn on_route_change(&self, channel_name: &str, route: &TransportRoute);

    /// Called when a new data channel has been created by the client.
    fn on_incoming_data_channel(&self, channel_name: &str, pipe: Box<dyn MessagePipe<Buffer>>);

    /// Called when the format of the incoming audio stream changes. `done` is
    /// called with whether the change was accepted.
    fn on_incoming_audio_format_changed(&self, info: &AudioSampleInfo, done: Box<dyn FnOnce(bool)>);

    /// Called when the connection is closed or fails.
    fn on_connection_closed(
        &self,
        error: ErrorCode,
        error_details: &str,
        error_location: &SourceLocation,
    );
}

/// A connection to a client of the host.
pub trait ConnectionToClient<Buffer: ?Sized> {
    /// The transport of the connection.
    type Transport: Transport + ?Sized;
    /// The RTC event log of the connection, if the connection has one.
    type WebrtcEventLogData: ?Sized;
    /// The capturer of the screen that a video stream sends.
    type DesktopCapturer: DesktopCapturer + ?Sized;

    /// Sets the event handler for connection events. Must be called once when
    /// the object is created. The connection keeps only a weak pointer.
    fn set_event_handler(
        &mut self,
        event_handler: Weak<dyn ConnectionToClientEventHandler<Buffer>>,
    );

    /// Returns the transport of the connection.
    fn transport(&mut self) -> &mut Self::Transport;

    /// Starts the client connection and media streams after authentication.
    fn start(&mut self);

    /// Disconnects the client connection.
    fn disconnect(
        &mut self,
        error: ErrorCode,
        error_details: &str,
        error_location: &SourceLocation,
    );

    /// Starts a video stream that sends the screen content from
    /// `desktop_capturer` to the client. `screen_id` is the full desktop in
    /// single-stream mode, or the screen being captured in multi-stream mode.
    fn start_video_stream(
        &mut self,
        screen_id: i64,
        desktop_capturer: Box<Self::DesktopCapturer>,
    ) -> Box<dyn VideoStream>;

    /// Starts an audio stream. Returns `None` if audio is not supported by the
    /// client.
    fn start_audio_stream(
        &mut self,
        audio_source: Box<dyn AudioSource>,
    ) -> Option<Box<dyn AudioStream>>;

    /// Sets the SPSC audio writer to inject low-latency playout PCM audio.
    fn set_audio_writer(&mut self, writer: Box<dyn FifoBufferWriter>);

    /// The client stub that the host uses to send control messages to the
    /// client. It must not be used before the connection is authenticated, or
    /// after it is closed.
    fn client_stub(&mut self) -> Option<&mut dyn ClientStub>;

    /// Creates an outgoing data channel and returns its message pipe.
    fn create_outgoing_data_channel(&mut self, name: &str) -> Box<dyn MessagePipe<Buffer>>;

    /// Sets the clipboard stub that handles the messages from the client. It
    /// must be called in `on_connection_authenticated`.
    fn set_clipboard_stub(&mut self, clipboard_stub: Option<Weak<RefCell<dyn ClipboardStub>>>);

    /// Sets the host stub that handles the messages from the client.
    fn set_host_stub(&mut self, host_stub: Option<Weak<RefCell<dyn HostStub>>>);

    /// Sets the input stub that handles the input events from the client.
    fn set_input_stub(&mut self, input_stub: Option<Weak<RefCell<dyn InputStub>>>);

    /// Applies `options` to the current session. The C++ default does nothing,
    /// and so does this one.
    fn apply_session_options(&mut self, options: &SessionOptions) {
        let _ = options;
    }

    /// Applies the network settings. The connection may be blocked until this
    /// method is called.
    fn apply_network_settings(&mut self, settings: &NetworkSettings);

    /// Returns an interface for changing the connection parameters after the
    /// connection is established. `None` if the connection cannot change them.
    fn peer_connection_controls(&mut self) -> Option<&mut dyn PeerConnectionControls>;

    /// Returns the RTC event logs, if this kind of connection supports them.
    fn rtc_event_log(&self) -> Option<&Self::WebrtcEventLogData>;
}
