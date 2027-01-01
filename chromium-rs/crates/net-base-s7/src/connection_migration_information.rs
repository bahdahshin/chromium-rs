// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/connection_migration_information.{h,cc}`.

/// `ConnectionMigrationInformation::NetworkEventCount`: how many times each
/// network event was seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetworkEventCount {
    pub default_network_changed_num: u32,
    pub network_disconnected_num: u32,
    pub network_connected_num: u32,
    pub path_degrading_num: u32,
}

impl NetworkEventCount {
    /// The constructor with four counts.
    pub fn new(
        default_network_change: u32,
        network_disconnected: u32,
        network_connected: u32,
        path_degrading: u32,
    ) -> Self {
        NetworkEventCount {
            default_network_changed_num: default_network_change,
            network_disconnected_num: network_disconnected,
            network_connected_num: network_connected,
            path_degrading_num: path_degrading,
        }
    }
}

/// `NetworkEventCount::operator-`. Like the unsigned C++ arithmetic, each
/// count wraps around.
impl std::ops::Sub for NetworkEventCount {
    type Output = NetworkEventCount;

    fn sub(self, other: NetworkEventCount) -> NetworkEventCount {
        NetworkEventCount::new(
            self.default_network_changed_num
                .wrapping_sub(other.default_network_changed_num),
            self.network_disconnected_num
                .wrapping_sub(other.network_disconnected_num),
            self.network_connected_num
                .wrapping_sub(other.network_connected_num),
            self.path_degrading_num
                .wrapping_sub(other.path_degrading_num),
        )
    }
}

/// `net::ConnectionMigrationInformation`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConnectionMigrationInformation {
    pub event_count: NetworkEventCount,
}

impl ConnectionMigrationInformation {
    /// The explicit constructor from an event count.
    pub fn new(event: NetworkEventCount) -> Self {
        ConnectionMigrationInformation { event_count: event }
    }
}

/// `ConnectionMigrationInformation::operator-`: subtracts the event counts.
impl std::ops::Sub for ConnectionMigrationInformation {
    type Output = ConnectionMigrationInformation;

    fn sub(self, other: ConnectionMigrationInformation) -> ConnectionMigrationInformation {
        ConnectionMigrationInformation::new(self.event_count - other.event_count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_all_zero() {
        let info = ConnectionMigrationInformation::default();
        assert_eq!(info.event_count, NetworkEventCount::new(0, 0, 0, 0));
    }

    #[test]
    fn subtraction_is_per_field() {
        let a = ConnectionMigrationInformation::new(NetworkEventCount::new(5, 4, 3, 2));
        let b = ConnectionMigrationInformation::new(NetworkEventCount::new(1, 2, 3, 0));
        assert_eq!((a - b).event_count, NetworkEventCount::new(4, 2, 0, 2));
    }

    #[test]
    fn subtraction_wraps_like_unsigned_arithmetic() {
        let a = NetworkEventCount::new(0, 1, 2, 3);
        let b = NetworkEventCount::new(1, 0, 2, 4);
        assert_eq!(a - b, NetworkEventCount::new(u32::MAX, 1, 0, u32::MAX));
    }
}
