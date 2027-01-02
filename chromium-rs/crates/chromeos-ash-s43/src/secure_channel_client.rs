// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/public/cpp/client/secure_channel_client.h`.
//!
//! An interface. The C++ `ConnectionMedium` enum of
//! `public/cpp/shared/connection_medium.h` is in no crate, so it is ported here
//! with its two values.

use std::fmt;
use std::rc::Weak;

use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromium_base::time::Time;

use crate::connection_attempt::ConnectionAttempt;
use crate::connection_priority::ConnectionPriority;
use crate::nearby_connector::NearbyConnector;
use crate::secure_channel_structured_metrics_logger::SecureChannelStructuredMetricsLogger;

/// `secure_channel::ConnectionMedium`, from `public/cpp/shared/connection_medium.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConnectionMedium {
    /// Uses BLE to create a GATT connection.
    BluetoothLowEnergy,
    /// Uses the Nearby Connections library to connect over Bluetooth Classic, then
    /// upgrades the connection to WebRTC for higher bandwidth.
    NearbyConnections,
}

/// `operator<<` for `ConnectionMedium`.
impl fmt::Display for ConnectionMedium {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BluetoothLowEnergy => "[BLE]",
            Self::NearbyConnections => "[Nearby Connections]",
        })
    }
}

/// `SecureChannelClient`: the API of SecureChannel for its clients.
pub trait SecureChannelClient {
    /// `InitiateConnectionToDevice()`. `secure_channel_structure_metrics_logger`
    /// may be `None`.
    fn initiate_connection_to_device(
        &self,
        device_to_connect: RemoteDeviceRef,
        local_device: RemoteDeviceRef,
        feature: &str,
        connection_medium: ConnectionMedium,
        connection_priority: ConnectionPriority,
        secure_channel_structure_metrics_logger: Option<&SecureChannelStructuredMetricsLogger>,
    ) -> Box<dyn ConnectionAttempt>;

    /// `ListenForConnectionFromDevice()`.
    fn listen_for_connection_from_device(
        &self,
        device_to_connect: RemoteDeviceRef,
        local_device: RemoteDeviceRef,
        feature: &str,
        connection_medium: ConnectionMedium,
        connection_priority: ConnectionPriority,
    ) -> Box<dyn ConnectionAttempt>;

    /// `SetNearbyConnector()`. The client does not own the connector, so it is
    /// passed as a `Weak`, as the C++ raw pointer is kept without ownership.
    fn set_nearby_connector(&self, nearby_connector: Weak<NearbyConnector>);

    /// `GetLastSeenTimestamp()`: the time of the last successful discovery of
    /// `remote_device_id`, or `None` if this device was not seen during the
    /// current session.
    fn get_last_seen_timestamp(
        &self,
        remote_device_id: &str,
        callback: Box<dyn FnOnce(Option<Time>)>,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_medium_has_two_values_in_order() {
        assert_ne!(
            ConnectionMedium::BluetoothLowEnergy,
            ConnectionMedium::NearbyConnections
        );
        assert_eq!(ConnectionMedium::NearbyConnections as u8, 1);
    }

    #[test]
    fn connection_medium_log_strings() {
        assert_eq!("[BLE]", ConnectionMedium::BluetoothLowEnergy.to_string());
        assert_eq!(
            "[Nearby Connections]",
            ConnectionMedium::NearbyConnections.to_string()
        );
    }
}
