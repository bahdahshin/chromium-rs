// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/client_session_control.h`.

use chromium_proto::remoting::proto::control::{MicrophoneControl, VideoLayout};
use remoting_base_s2::protocol::errors::ErrorCode;
use remoting_base_s2::source_location::SourceLocation;
use remoting_host_s1::webrtc_types::DesktopVector;

/// `ClientSessionControl`: lets the desktop environment disconnect the client
/// session, and control the remote input handling (disable, enable, and pause
/// it temporarily when local mouse movements are detected).
pub trait ClientSessionControl {
    /// `ui::EventType`, from `ui/events/event.h`, which no crate ports yet. The
    /// implementation names the type that it receives.
    type EventType: Copy;

    /// Returns the authenticated JID of the client session.
    fn client_jid(&self) -> &str;

    /// Disconnects the client session, tears down transport resources and stops
    /// scheduler components.
    fn disconnect_session(
        &mut self,
        error: ErrorCode,
        error_details: &str,
        error_location: &SourceLocation,
    );

    /// Called when local mouse or touch movement is detected.
    fn on_local_pointer_moved(&mut self, position: &DesktopVector, event_type: Self::EventType);

    /// Called when a local key press or release is detected.
    fn on_local_key_pressed(&mut self, usb_keycode: u32);

    /// Disables or enables the remote input in the client session.
    fn set_disable_inputs(&mut self, disable_inputs: bool);

    /// Called when the host desktop displays are changed.
    fn on_desktop_display_changed(&mut self, layout: Box<VideoLayout>);

    /// Notifies the client session that the virtual microphone state has
    /// changed.
    fn on_microphone_control(&mut self, control: &MicrophoneControl);
}
