// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Controls of the peer connection. Ports
//! `remoting/protocol/peer_connection_controls.h`.

pub trait PeerConnectionControls {
    /// Sets the preferred minimum and maximum bitrates of the peer connection.
    /// `None` means no preference.
    fn set_preferred_bitrates(
        &mut self,
        min_bitrate_bps: Option<i32>,
        max_bitrate_bps: Option<i32>,
    );
    /// Performs an ICE restart. The host starts a new SDP offer and answer
    /// exchange, and restarts the ICE gathering and connection. This re-establishes
    /// a connection without authenticating the user again.
    fn request_ice_restart(&mut self);
    /// Requests a new SDP offer and answer exchange, without restarting ICE. It
    /// changes the SDP configuration (for example the codec) without a full
    /// reconnection.
    fn request_sdp_restart(&mut self);
}
