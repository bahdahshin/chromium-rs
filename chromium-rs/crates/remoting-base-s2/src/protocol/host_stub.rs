// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The receiver of messages from the client, on the host. Ports
//! `remoting/protocol/host_stub.h`.

use chromium_proto::remoting::proto::control::{
    AudioControl, Capabilities, ClientResolution, ExtensionMessage, PairingRequest,
    PeerConnectionParameters, SelectDesktopDisplayRequest, VideoControl, VideoLayout,
};

pub trait HostStub {
    /// Notification of the client dimensions and pixel density. It may be used
    /// to resize the host display to match the client area.
    fn notify_client_resolution(&mut self, resolution: &ClientResolution);
    /// Configures the video properties. Only pausing and resuming the video
    /// channel is supported.
    fn control_video(&mut self, video_control: &VideoControl);
    /// Configures the audio properties. Only pausing and resuming the audio
    /// channel is supported.
    fn control_audio(&mut self, audio_control: &AudioControl);
    /// Configures the peer connection. It has no effect if the host does not
    /// support the parameters, or if they are invalid.
    fn control_peer_connection(&mut self, parameters: &PeerConnectionParameters);
    /// Passes the set of capabilities supported by the client to the host.
    fn set_capabilities(&mut self, capabilities: &Capabilities);
    /// Requests pairing between the host and the client for PIN-less
    /// authentication.
    fn request_pairing(&mut self, pairing_request: &PairingRequest);
    /// Delivers an extension message from the client to the host.
    fn deliver_client_message(&mut self, message: &ExtensionMessage);
    /// Selects the specified host display.
    fn select_desktop_display(&mut self, select_display: &SelectDesktopDisplayRequest);
    /// Changes the current video layout.
    fn set_video_layout(&mut self, video_layout: &VideoLayout);
}
