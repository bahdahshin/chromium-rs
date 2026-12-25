// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/network_interfaces.h` and `net/base/network_interfaces.cc`.
//!
//! The functions that ask the operating system for the interfaces, the Wi-Fi
//! name and the Wi-Fi options are in other files of Chromium. They are the
//! [`NetworkInterfaceSource`] trait, which the caller supplies.

use crate::network_change_notifier::ConnectionType;
use net_base_s1::ip_address::IPAddress;

/// The bits of `NetworkInterface::ip_address_attributes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum IpAddressAttribute {
    None = 0,
    Temporary = 1 << 0,
    Deprecated = 1 << 1,
    Anycast = 1 << 2,
    Tentative = 1 << 3,
    Duplicated = 1 << 4,
    Detached = 1 << 5,
}

/// A 48-bit MAC address.
pub type Eui48MacAddress = [u8; 6];

/// A network interface and one of its addresses.
#[derive(Clone, Debug, PartialEq)]
pub struct NetworkInterface {
    pub name: String,
    /// Same as `name` on non-Windows systems.
    pub friendly_name: String,
    /// Always 0 on Android.
    pub interface_index: u32,
    pub connection_type: ConnectionType,
    pub address: IPAddress,
    pub prefix_length: u32,
    /// A combination of the [`IpAddressAttribute`] bits.
    pub ip_address_attributes: i32,
    pub mac_address: Option<Eui48MacAddress>,
}

impl NetworkInterface {
    /// Makes an interface with the given fields.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        name: String,
        friendly_name: String,
        interface_index: u32,
        connection_type: ConnectionType,
        address: IPAddress,
        prefix_length: u32,
        ip_address_attributes: i32,
        mac_address: Option<Eui48MacAddress>,
    ) -> Self {
        Self {
            name,
            friendly_name,
            interface_index,
            connection_type,
            address,
            prefix_length,
            ip_address_attributes,
            mac_address,
        }
    }
}

impl Default for NetworkInterface {
    /// The type is `CONNECTION_UNKNOWN`, and the other fields are zero.
    fn default() -> Self {
        Self {
            name: String::new(),
            friendly_name: String::new(),
            interface_index: 0,
            connection_type: ConnectionType::Unknown,
            address: IPAddress::default(),
            prefix_length: 0,
            ip_address_attributes: 0,
            mac_address: None,
        }
    }
}

/// A list of network interfaces.
pub type NetworkInterfaceList = Vec<NetworkInterface>;

/// Whether `GetNetworkList` leaves out the interfaces that are virtual to the
/// host, such as containers and VMs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostAddressSelectionPolicy {
    IncludeHostScopeVirtualInterfaces = 0x0,
    ExcludeHostScopeVirtualInterfaces = 0x1,
}

/// The options of `SetWifiOptions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum WifiOptions {
    DisableScan = 1 << 0,
    MediaStreamingMode = 1 << 1,
}

/// The Wi-Fi options that `SetWifiOptions` set. The options are restored when
/// the value is dropped, so an implementation restores them in its `Drop`.
pub trait ScopedWifiOptions {}

/// The operating system calls of this file.
pub trait NetworkInterfaceSource {
    /// `GetNetworkList`: returns the interfaces, or `None` on failure.
    fn get_network_list(&self, policy: HostAddressSelectionPolicy) -> Option<NetworkInterfaceList>;

    /// `GetWifiSSID`: returns the name of the connected Wi-Fi network, or an
    /// empty string.
    fn get_wifi_ssid(&self) -> String;

    /// `SetWifiOptions`: sets `options` until the returned value is dropped.
    fn set_wifi_options(&self, options: i32) -> Box<dyn ScopedWifiOptions>;
}

/// `GetHostName`. `gethostname` is the operating system call: it fills the
/// buffer with a NUL-terminated name and returns 0, or returns non-zero on
/// failure. The name is at most 255 bytes, and an empty name is returned on
/// failure. The bytes are read up to the first NUL, and lossily as UTF-8.
pub fn get_host_name(gethostname: impl FnOnce(&mut [u8]) -> i32) -> String {
    // Host names are limited to 255 bytes.
    let mut buffer = [0u8; 256];
    if gethostname(&mut buffer) != 0 {
        buffer[0] = 0;
    }
    // The name ends at its NUL, and at 255 bytes if there is none.
    let limit = &buffer[..255];
    let end = limit
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(limit.len());
    String::from_utf8_lossy(&limit[..end]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_interface_has_unknown_type() {
        let interface = NetworkInterface::default();
        assert_eq!(interface.connection_type, ConnectionType::Unknown);
        assert_eq!(interface.prefix_length, 0);
        assert!(interface.name.is_empty());
    }

    #[test]
    fn new_keeps_the_fields() {
        let interface = NetworkInterface::new(
            "eth0".to_string(),
            "eth0".to_string(),
            2,
            ConnectionType::Ethernet,
            IPAddress::default(),
            24,
            IpAddressAttribute::Temporary as i32,
            Some([1, 2, 3, 4, 5, 6]),
        );
        assert_eq!(interface.name, "eth0");
        assert_eq!(interface.interface_index, 2);
        assert_eq!(interface.connection_type, ConnectionType::Ethernet);
        assert_eq!(interface.ip_address_attributes, 1);
        assert_eq!(interface.mac_address, Some([1, 2, 3, 4, 5, 6]));
        assert_eq!(interface.clone(), interface);
    }

    #[test]
    fn host_name_comes_from_the_os_call() {
        let name = get_host_name(|buffer| {
            let text = b"example-host";
            buffer[..text.len()].copy_from_slice(text);
            0
        });
        assert_eq!(name, "example-host");
    }

    #[test]
    fn host_name_is_empty_when_the_call_fails() {
        let name = get_host_name(|buffer| {
            buffer[0] = b'x';
            -1
        });
        assert_eq!(name, "");
    }

    #[test]
    fn host_name_is_at_most_255_bytes() {
        let name = get_host_name(|buffer| {
            buffer.fill(b'a');
            0
        });
        assert_eq!(name.len(), 255);
    }
}
