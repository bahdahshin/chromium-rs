// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The shill names that the ported files use.
//!
//! This is not a port of a C++ file. The C++ names come from
//! `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//! source tree of this port, so the string values below were NOT compared with
//! that header. Each value is what the port assumes. The network files only
//! compare these names with each other, except where the values reach shill.

/// `shill::kTypeWifi`.
pub const TYPE_WIFI: &str = "wifi";
/// `shill::kTypeEthernet`.
pub const TYPE_ETHERNET: &str = "ethernet";
/// `shill::kTypeEthernetEap`.
pub const TYPE_ETHERNET_EAP: &str = "ethernetEap";
/// `shill::kTypeCellular`.
pub const TYPE_CELLULAR: &str = "cellular";
/// `shill::kTypeVPN`.
pub const TYPE_VPN: &str = "vpn";

/// `shill::kTypeProperty`.
pub const TYPE_PROPERTY: &str = "Type";
/// `shill::kNameProperty`.
pub const NAME_PROPERTY: &str = "Name";
/// `shill::kGuidProperty`.
pub const GUID_PROPERTY: &str = "GUID";
/// `shill::kSecurityClassProperty`.
pub const SECURITY_CLASS_PROPERTY: &str = "SecurityClass";
/// `shill::kWifiHexSsid`.
pub const WIFI_HEX_SSID: &str = "WiFi.HexSSID";
/// `shill::kModeProperty`.
pub const MODE_PROPERTY: &str = "Mode";
/// `shill::kCountryProperty`.
pub const COUNTRY_PROPERTY: &str = "Country";
/// `shill::kProviderProperty`.
pub const PROVIDER_PROPERTY: &str = "Provider";
/// `shill::kProviderTypeProperty`.
pub const PROVIDER_TYPE_PROPERTY: &str = "Provider.Type";
/// `shill::kProviderHostProperty`.
pub const PROVIDER_HOST_PROPERTY: &str = "Provider.Host";
/// `shill::kHostProperty`.
pub const HOST_PROPERTY: &str = "Host";
/// `shill::kUIDataProperty`.
pub const UI_DATA_PROPERTY: &str = "UIData";
/// `shill::kONCSourceProperty`.
pub const ONC_SOURCE_PROPERTY: &str = "ONCSource";
/// `shill::kONCSourceUnknown`.
pub const ONC_SOURCE_UNKNOWN: &str = "unknown";
/// `shill::kONCSourceNone`.
pub const ONC_SOURCE_NONE: &str = "none";
/// `shill::kONCSourceUserImport`.
pub const ONC_SOURCE_USER_IMPORT: &str = "user_import";
/// `shill::kONCSourceDevicePolicy`.
pub const ONC_SOURCE_DEVICE_POLICY: &str = "device_policy";
/// `shill::kONCSourceUserPolicy`.
pub const ONC_SOURCE_USER_POLICY: &str = "user_policy";
/// `shill::kWifiRandomMACPolicy`.
pub const WIFI_RANDOM_MAC_POLICY: &str = "WiFi.RandomMACPolicy";
/// `shill::kWifiRandomMacPolicyHardware`.
pub const WIFI_RANDOM_MAC_POLICY_HARDWARE: &str = "Hardware";
/// `shill::kWifiRandomMacPolicyPersistentRandom`.
pub const WIFI_RANDOM_MAC_POLICY_PERSISTENT_RANDOM: &str = "Persistent-Random";

/// The credential properties that `IsLoggableShillProperty` skips, and the
/// other properties that the tests name.
pub const APN_PASSWORD_PROPERTY: &str = "Cellular.APN.Password";
pub const EAP_CA_CERT_PEM_PROPERTY: &str = "EAP.CACertPEM";
pub const EAP_CA_CERT_PROPERTY: &str = "EAP.CACert";
pub const EAP_PASSWORD_PROPERTY: &str = "EAP.Password";
pub const EAP_PIN_PROPERTY: &str = "EAP.PIN";
pub const IKEV2_CA_CERT_PEM_PROPERTY: &str = "IKEv2.CACertPEM";
pub const IKEV2_PSK_PROPERTY: &str = "IKEv2.PSK";
pub const L2TP_IPSEC_CA_CERT_PEM_PROPERTY: &str = "L2TPIPsec.CACertPEM";
pub const L2TP_IPSEC_PASSWORD_PROPERTY: &str = "L2TPIPsec.Password";
pub const L2TP_IPSEC_PIN_PROPERTY: &str = "L2TPIPsec.PIN";
pub const L2TP_IPSEC_PSK_PROPERTY: &str = "L2TPIPsec.PSK";
pub const OPENVPN_AUTH_USER_PASS_PROPERTY: &str = "OpenVPN.AuthUserPass";
pub const OPENVPN_CA_CERT_PEM_PROPERTY: &str = "OpenVPN.CACertPEM";
pub const OPENVPN_EXTRA_CERT_PEM_PROPERTY: &str = "OpenVPN.ExtraCertPEM";
pub const OPENVPN_OTP_PROPERTY: &str = "OpenVPN.OTP";
pub const OPENVPN_PASSWORD_PROPERTY: &str = "OpenVPN.Password";
pub const OPENVPN_PIN_PROPERTY: &str = "OpenVPN.PIN";
pub const OPENVPN_TLS_AUTH_CONTENTS_PROPERTY: &str = "OpenVPN.TLSAuthContents";
pub const PASSPHRASE_PROPERTY: &str = "Passphrase";
pub const WIREGUARD_PEERS: &str = "WireGuard.Peers";
pub const WIREGUARD_PRIVATE_KEY: &str = "WireGuard.PrivateKey";
