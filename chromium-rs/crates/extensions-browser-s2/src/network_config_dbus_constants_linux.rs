// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/api/networking_private/network_config_dbus_constants_linux.h`
//! and `.cc`: the D-Bus names of NetworkManager that the networkingPrivate API
//! uses on Linux.

pub const NETWORK_MANAGER_PATH: &str = "/org/freedesktop/NetworkManager";
pub const NETWORK_MANAGER_NAMESPACE: &str = "org.freedesktop.NetworkManager";
pub const NETWORK_MANAGER_ACCESS_POINT_NAMESPACE: &str =
    "org.freedesktop.NetworkManager.AccessPoint";
pub const NETWORK_MANAGER_ACTIVE_CONNECTION_NAMESPACE: &str =
    "org.freedesktop.NetworkManager.Connection.Active";
pub const NETWORK_MANAGER_DEVICE_NAMESPACE: &str = "org.freedesktop.NetworkManager.Device";
pub const NETWORK_MANAGER_WIRELESS_DEVICE_NAMESPACE: &str =
    "org.freedesktop.NetworkManager.Device.Wireless";
pub const NETWORK_MANAGER_ACTIVE_CONNECTIONS: &str = "ActiveConnections";
pub const NETWORK_MANAGER_SPECIFIC_OBJECT: &str = "SpecificObject";
pub const NETWORK_MANAGER_DEVICE_TYPE: &str = "DeviceType";
pub const NETWORK_MANAGER_GET_DEVICES_METHOD: &str = "GetDevices";
pub const NETWORK_MANAGER_GET_ACCESS_POINTS_METHOD: &str = "GetAccessPoints";
pub const NETWORK_MANAGER_DISCONNECT_METHOD: &str = "Disconnect";
pub const NETWORK_MANAGER_ADD_AND_ACTIVATE_CONNECTION_METHOD: &str = "AddAndActivateConnection";
pub const NETWORK_MANAGER_GET_METHOD: &str = "Get";
pub const NETWORK_MANAGER_SSID_PROPERTY: &str = "Ssid";
pub const NETWORK_MANAGER_STRENGTH_PROPERTY: &str = "Strength";
pub const NETWORK_MANAGER_RSN_FLAGS_PROPERTY: &str = "RsnFlags";
pub const NETWORK_MANAGER_WPA_FLAGS_PROPERTY: &str = "WpaFlags";
pub const NETWORK_MANAGER_CONNECTION_CONFIG_80211_WIRELESS: &str = "802-11-wireless";
pub const NETWORK_MANAGER_CONNECTION_CONFIG_SSID: &str = "ssid";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_networkmanager() {
        assert_eq!(NETWORK_MANAGER_PATH, "/org/freedesktop/NetworkManager");
        assert_eq!(NETWORK_MANAGER_NAMESPACE, "org.freedesktop.NetworkManager");
        assert_eq!(
            NETWORK_MANAGER_WIRELESS_DEVICE_NAMESPACE,
            "org.freedesktop.NetworkManager.Device.Wireless"
        );
        assert_eq!(NETWORK_MANAGER_GET_METHOD, "Get");
        assert_eq!(
            NETWORK_MANAGER_CONNECTION_CONFIG_80211_WIRELESS,
            "802-11-wireless"
        );
        assert_eq!(NETWORK_MANAGER_CONNECTION_CONFIG_SSID, "ssid");
    }
}
