// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/nearby/public/cpp/nearby_process_manager.h` and
//! `.cc`.
//!
//! `KeyedService` is a base class of another slice, so it is not ported here.
//! The remotes that a reference gives out (`NearbyConnections`, the sharing and
//! Quick Start decoders) are associated types of the traits.

use std::fmt;

/// `NearbyProcessManager::NearbyProcessShutdownReason`. The numbers are the
/// values of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NearbyProcessShutdownReason {
    /// `kNormal`.
    Normal = 0,
    /// `kCrash`.
    Crash = 1,
    /// `kDecoderMojoPipeDisconnection`.
    DecoderMojoPipeDisconnection = 3,
    /// `kConnectionsMojoPipeDisconnection`. Also `kMaxValue`.
    ConnectionsMojoPipeDisconnection = 4,
}

impl fmt::Display for NearbyProcessShutdownReason {
    /// `operator<<`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            NearbyProcessShutdownReason::Normal => "Normal",
            NearbyProcessShutdownReason::Crash => "Crash",
            NearbyProcessShutdownReason::ConnectionsMojoPipeDisconnection => {
                "Connections Mojo Pipe Disconnection"
            }
            NearbyProcessShutdownReason::DecoderMojoPipeDisconnection => {
                "Decoder Mojo Pipe Disconnection"
            }
        };
        f.write_str(text)
    }
}

/// `NearbyProcessManager::NearbyProcessReference`.
pub trait NearbyProcessReference {
    /// `mojo::SharedRemote<NearbyConnections>`.
    type NearbyConnections;
    /// `mojo::SharedRemote<sharing::NearbySharingDecoder>`.
    type NearbySharingDecoder;
    /// `mojo::SharedRemote<quick_start::QuickStartDecoder>`.
    type QuickStartDecoder;

    /// `GetNearbyConnections`.
    fn get_nearby_connections(&self) -> &Self::NearbyConnections;

    /// `GetNearbySharingDecoder`.
    fn get_nearby_sharing_decoder(&self) -> &Self::NearbySharingDecoder;

    /// `GetQuickStartDecoder`.
    fn get_quick_start_decoder(&self) -> &Self::QuickStartDecoder;
}

/// `NearbyProcessManager`: the pure virtual methods of the keyed service.
pub trait NearbyProcessManager {
    /// The reference that [`Self::get_nearby_process_reference`] gives out.
    type Reference: NearbyProcessReference;

    /// `GetNearbyProcessReference`. `on_process_stopped_callback` is invoked
    /// with the reason when the process stops. Returns `None` while the user
    /// session is initializing or shutting down, as the C++ returns null.
    fn get_nearby_process_reference(
        &self,
        on_process_stopped_callback: Box<dyn FnOnce(NearbyProcessShutdownReason)>,
    ) -> Option<Box<Self::Reference>>;

    /// `ShutDownProcess`.
    fn shut_down_process(&self);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_reasons_have_their_numbers_and_text() {
        assert_eq!(NearbyProcessShutdownReason::Normal as i32, 0);
        assert_eq!(NearbyProcessShutdownReason::Crash as i32, 1);
        assert_eq!(
            NearbyProcessShutdownReason::DecoderMojoPipeDisconnection as i32,
            3
        );
        assert_eq!(
            NearbyProcessShutdownReason::ConnectionsMojoPipeDisconnection as i32,
            4
        );
        assert_eq!(NearbyProcessShutdownReason::Normal.to_string(), "Normal");
        assert_eq!(
            NearbyProcessShutdownReason::ConnectionsMojoPipeDisconnection.to_string(),
            "Connections Mojo Pipe Disconnection"
        );
        assert_eq!(
            NearbyProcessShutdownReason::DecoderMojoPipeDisconnection.to_string(),
            "Decoder Mojo Pipe Disconnection"
        );
    }
}
