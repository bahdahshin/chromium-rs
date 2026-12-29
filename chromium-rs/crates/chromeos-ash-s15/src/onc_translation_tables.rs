// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/onc/onc_translation_tables.h` and
//! `.cc`. Only part of it is ported, see the module documentation of
//! `lib.rs`.
//!
//! The tables of the C++ file map ONC names to Shill property names and values.
//! Every Shill name in them is a constant of `shill/dbus-constants.h`, and that
//! header is not in the source tree. So the tables are not ported, and neither
//! are the functions that return them. The ONC names in [`onc_constants`] are
//! compared with `components/onc/onc_constants.h`, which is in the tree.
//!
//! The lookup functions that take a table as an argument are ported in full.

/// `ash::onc::FieldTranslationEntry`. The C++ arrays end with a `nullptr`
/// entry, so a Rust slice is used instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldTranslationEntry<'a> {
    /// `onc_field_name`.
    pub onc_field_name: &'a str,
    /// `shill_property_name`.
    pub shill_property_name: &'a str,
}

/// `ash::onc::StringTranslationEntry`. The C++ tables end with a `nullptr`
/// entry, so a Rust slice is used instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StringTranslationEntry<'a> {
    /// `onc_value`.
    pub onc_value: &'a str,
    /// `shill_value`.
    pub shill_value: &'a str,
}

/// `GetShillPropertyName`: the Shill property name of `onc_field_name` in
/// `table`. The first matching entry wins. The C++ function returns `false`
/// and leaves its output unchanged when nothing matches; here the result is
/// `None`.
pub fn get_shill_property_name<'a>(
    onc_field_name: &str,
    table: &[FieldTranslationEntry<'a>],
) -> Option<&'a str> {
    table
        .iter()
        .find(|entry| entry.onc_field_name == onc_field_name)
        .map(|entry| entry.shill_property_name)
}

/// `TranslateStringToShill`: the Shill value of `onc_value` in `table`. The
/// first matching entry wins. The C++ function logs an error when nothing
/// matches. That log is not written here, and the result is `None`.
pub fn translate_string_to_shill<'a>(
    table: &[StringTranslationEntry<'a>],
    onc_value: &str,
) -> Option<&'a str> {
    table
        .iter()
        .find(|entry| entry.onc_value == onc_value)
        .map(|entry| entry.shill_value)
}

/// `TranslateStringToONC`: the ONC value of `shill_value` in `table`. The
/// first matching entry wins. The C++ function logs an error when nothing
/// matches. That log is not written here, and the result is `None`.
pub fn translate_string_to_onc<'a>(
    table: &[StringTranslationEntry<'a>],
    shill_value: &str,
) -> Option<&'a str> {
    table
        .iter()
        .find(|entry| entry.shill_value == shill_value)
        .map(|entry| entry.onc_value)
}

pub mod onc_constants {
    /// `onc::kAugmentationActiveSetting`: the setting that Shill declared to be using.
    pub const AUGMENTATION_ACTIVE_SETTING: &str = "Active";
    /// `onc::kAugmentationEffectiveSetting`: the setting source with the highest priority.
    pub const AUGMENTATION_EFFECTIVE_SETTING: &str = "Effective";
    /// `onc::kAugmentationUserPolicy`.
    pub const AUGMENTATION_USER_POLICY: &str = "UserPolicy";
    /// `onc::kAugmentationDevicePolicy`.
    pub const AUGMENTATION_DEVICE_POLICY: &str = "DevicePolicy";
    /// `onc::kAugmentationUserSetting`.
    pub const AUGMENTATION_USER_SETTING: &str = "UserSetting";
    /// `onc::kAugmentationSharedSetting`.
    pub const AUGMENTATION_SHARED_SETTING: &str = "SharedSetting";
    /// `onc::kAugmentationUserEditable`.
    pub const AUGMENTATION_USER_EDITABLE: &str = "UserEditable";
    /// `onc::kAugmentationDeviceEditable`.
    pub const AUGMENTATION_DEVICE_EDITABLE: &str = "DeviceEditable";
    /// `onc::kAugmentationActiveExtension`: the Effective value was set by an extension.
    pub const AUGMENTATION_ACTIVE_EXTENSION: &str = "ActiveExtension";
    /// `onc::kRecommended`.
    pub const RECOMMENDED: &str = "Recommended";
    /// `onc::kRemove`.
    pub const REMOVE: &str = "Remove";

    /// `onc::toplevel_config`.
    pub mod toplevel_config {
        /// `onc::toplevel_config::kAdminAPNList`.
        pub const ADMIN_APN_LIST: &str = "AdminAPNList";
        /// `onc::toplevel_config::kCertificates`.
        pub const CERTIFICATES: &str = "Certificates";
        /// `onc::toplevel_config::kEncryptedConfiguration`.
        pub const ENCRYPTED_CONFIGURATION: &str = "EncryptedConfiguration";
        /// `onc::toplevel_config::kNetworkConfigurations`.
        pub const NETWORK_CONFIGURATIONS: &str = "NetworkConfigurations";
        /// `onc::toplevel_config::kGlobalNetworkConfiguration`.
        pub const GLOBAL_NETWORK_CONFIGURATION: &str = "GlobalNetworkConfiguration";
        /// `onc::toplevel_config::kType`.
        pub const TYPE: &str = "Type";
        /// `onc::toplevel_config::kUnencryptedConfiguration`.
        pub const UNENCRYPTED_CONFIGURATION: &str = "UnencryptedConfiguration";
    }
    /// `onc::network_config`.
    pub mod network_config {
        /// `onc::network_config::kCellular`.
        pub const CELLULAR: &str = "Cellular";
        /// `onc::network_config::kCheckCaptivePortal`.
        pub const CHECK_CAPTIVE_PORTAL: &str = "CheckCaptivePortal";
        /// `onc::network_config::kDevice`.
        pub const DEVICE: &str = "Device";
        /// `onc::network_config::kEthernet`.
        pub const ETHERNET: &str = "Ethernet";
        /// `onc::network_config::kGUID`.
        pub const GUID: &str = "GUID";
        /// `onc::network_config::kIPAddressConfigType`.
        pub const IP_ADDRESS_CONFIG_TYPE: &str = "IPAddressConfigType";
        /// `onc::network_config::kIPConfigs`.
        pub const IP_CONFIGS: &str = "IPConfigs";
        /// `onc::network_config::kIPConfigTypeDHCP`.
        pub const IP_CONFIG_TYPE_DHCP: &str = "DHCP";
        /// `onc::network_config::kIPConfigTypeStatic`.
        pub const IP_CONFIG_TYPE_STATIC: &str = "Static";
        /// `onc::network_config::kSavedIPConfig`.
        pub const SAVED_IP_CONFIG: &str = "SavedIPConfig";
        /// `onc::network_config::kStaticIPConfig`.
        pub const STATIC_IP_CONFIG: &str = "StaticIPConfig";
        /// `onc::network_config::kMacAddress`.
        pub const MAC_ADDRESS: &str = "MacAddress";
        /// `onc::network_config::kMetered`.
        pub const METERED: &str = "Metered";
        /// `onc::network_config::kNameServersConfigType`.
        pub const NAME_SERVERS_CONFIG_TYPE: &str = "NameServersConfigType";
        /// `onc::network_config::kName`.
        pub const NAME: &str = "Name";
        /// `onc::network_config::kPriority`.
        pub const PRIORITY: &str = "Priority";
        /// `onc::network_config::kProxySettings`.
        pub const PROXY_SETTINGS: &str = "ProxySettings";
        /// `onc::network_config::kSource`.
        pub const SOURCE: &str = "Source";
        /// `onc::network_config::kSourceDevice`.
        pub const SOURCE_DEVICE: &str = "Device";
        /// `onc::network_config::kSourceDevicePolicy`.
        pub const SOURCE_DEVICE_POLICY: &str = "DevicePolicy";
        /// `onc::network_config::kSourceNone`.
        pub const SOURCE_NONE: &str = "None";
        /// `onc::network_config::kSourceUser`.
        pub const SOURCE_USER: &str = "User";
        /// `onc::network_config::kSourceUserPolicy`.
        pub const SOURCE_USER_POLICY: &str = "UserPolicy";
        /// `onc::network_config::kConnectionState`.
        pub const CONNECTION_STATE: &str = "ConnectionState";
        /// `onc::network_config::kRestrictedConnectivity`.
        pub const RESTRICTED_CONNECTIVITY: &str = "RestrictedConnectivity";
        /// `onc::network_config::kConnectable`.
        pub const CONNECTABLE: &str = "Connectable";
        /// `onc::network_config::kErrorState`.
        pub const ERROR_STATE: &str = "ErrorState";
        /// `onc::network_config::kTether`.
        pub const TETHER: &str = "Tether";
        /// `onc::network_config::kTrafficCounterResetTime`.
        pub const TRAFFIC_COUNTER_RESET_TIME: &str = "TrafficCounterResetTime";
        /// `onc::network_config::kType`.
        pub const TYPE: &str = "Type";
        /// `onc::network_config::kVPN`.
        pub const VPN: &str = "VPN";
        /// `onc::network_config::kWiFi`.
        pub const WI_FI: &str = "WiFi";
        /// `onc::network_config::kWimaxDeprecated`.
        pub const WIMAX_DEPRECATED: &str = "WiMAX";
    }
    /// `onc::network_type`.
    pub mod network_type {
        /// `onc::network_type::kCellular`.
        pub const CELLULAR: &str = "Cellular";
        /// `onc::network_type::kEthernet`.
        pub const ETHERNET: &str = "Ethernet";
        /// `onc::network_type::kTether`.
        pub const TETHER: &str = "Tether";
        /// `onc::network_type::kVPN`.
        pub const VPN: &str = "VPN";
        /// `onc::network_type::kWiFi`.
        pub const WI_FI: &str = "WiFi";
        /// `onc::network_type::kWimaxDeprecated`.
        pub const WIMAX_DEPRECATED: &str = "WiMAX";
        /// `onc::network_type::kAllTypes`.
        pub const ALL_TYPES: &str = "All";
        /// `onc::network_type::kWireless`.
        pub const WIRELESS: &str = "Wireless";
    }
    /// `onc::check_captive_portal`.
    pub mod check_captive_portal {
        /// `onc::check_captive_portal::kFalse`.
        pub const FALSE: &str = "False";
        /// `onc::check_captive_portal::kHTTPOnly`.
        pub const HTTP_ONLY: &str = "HTTPOnly";
        /// `onc::check_captive_portal::kTrue`.
        pub const TRUE: &str = "True";
    }
    /// `onc::cellular`.
    pub mod cellular {
        /// `onc::cellular::kActivationState`.
        pub const ACTIVATION_STATE: &str = "ActivationState";
        /// `onc::cellular::kActivated`.
        pub const ACTIVATED: &str = "Activated";
        /// `onc::cellular::kActivating`.
        pub const ACTIVATING: &str = "Activating";
        /// `onc::cellular::kAutoConnect`.
        pub const AUTO_CONNECT: &str = "AutoConnect";
        /// `onc::cellular::kNotActivated`.
        pub const NOT_ACTIVATED: &str = "NotActivated";
        /// `onc::cellular::kPartiallyActivated`.
        pub const PARTIALLY_ACTIVATED: &str = "PartiallyActivated";
        /// `onc::cellular::kActivationType`.
        pub const ACTIVATION_TYPE: &str = "ActivationType";
        /// `onc::cellular::kAdminAssignedAPNIds`.
        pub const ADMIN_ASSIGNED_APN_IDS: &str = "AdminAssignedAPNIds";
        /// `onc::cellular::kAllowRoaming`.
        pub const ALLOW_ROAMING: &str = "AllowRoaming";
        /// `onc::cellular::kAPN`.
        pub const APN: &str = "APN";
        /// `onc::cellular::kAPNList`.
        pub const APN_LIST: &str = "APNList";
        /// `onc::cellular::kCustomAPNList`.
        pub const CUSTOM_APN_LIST: &str = "CustomAPNList";
        /// `onc::cellular::kESN`.
        pub const ESN: &str = "ESN";
        /// `onc::cellular::kFamily`.
        pub const FAMILY: &str = "Family";
        /// `onc::cellular::kFirmwareRevision`.
        pub const FIRMWARE_REVISION: &str = "FirmwareRevision";
        /// `onc::cellular::kFoundNetworks`.
        pub const FOUND_NETWORKS: &str = "FoundNetworks";
        /// `onc::cellular::kHardwareRevision`.
        pub const HARDWARE_REVISION: &str = "HardwareRevision";
        /// `onc::cellular::kHomeProvider`.
        pub const HOME_PROVIDER: &str = "HomeProvider";
        /// `onc::cellular::kEID`.
        pub const EID: &str = "EID";
        /// `onc::cellular::kICCID`.
        pub const ICCID: &str = "ICCID";
        /// `onc::cellular::kIMEI`.
        pub const IMEI: &str = "IMEI";
        /// `onc::cellular::kIMSI`.
        pub const IMSI: &str = "IMSI";
        /// `onc::cellular::kLastConnectedAttachApnProperty`.
        pub const LAST_CONNECTED_ATTACH_APN_PROPERTY: &str = "LastConnectedAttachApnProperty";
        /// `onc::cellular::kLastConnectedDefaultApnProperty`.
        pub const LAST_CONNECTED_DEFAULT_APN_PROPERTY: &str = "LastConnectedDefaultApnProperty";
        /// `onc::cellular::kLastGoodAPN`.
        pub const LAST_GOOD_APN: &str = "LastGoodAPN";
        /// `onc::cellular::kManufacturer`.
        pub const MANUFACTURER: &str = "Manufacturer";
        /// `onc::cellular::kMDN`.
        pub const MDN: &str = "MDN";
        /// `onc::cellular::kMEID`.
        pub const MEID: &str = "MEID";
        /// `onc::cellular::kMIN`.
        pub const MIN: &str = "MIN";
        /// `onc::cellular::kModelID`.
        pub const MODEL_ID: &str = "ModelID";
        /// `onc::cellular::kNetworkTechnology`.
        pub const NETWORK_TECHNOLOGY: &str = "NetworkTechnology";
        /// `onc::cellular::kPaymentPortal`.
        pub const PAYMENT_PORTAL: &str = "PaymentPortal";
        /// `onc::cellular::kRoamingHome`.
        pub const ROAMING_HOME: &str = "Home";
        /// `onc::cellular::kRoamingRequired`.
        pub const ROAMING_REQUIRED: &str = "Required";
        /// `onc::cellular::kRoamingRoaming`.
        pub const ROAMING_ROAMING: &str = "Roaming";
        /// `onc::cellular::kRoamingState`.
        pub const ROAMING_STATE: &str = "RoamingState";
        /// `onc::cellular::kScanning`.
        pub const SCANNING: &str = "Scanning";
        /// `onc::cellular::kServingOperator`.
        pub const SERVING_OPERATOR: &str = "ServingOperator";
        /// `onc::cellular::kSignalStrength`.
        pub const SIGNAL_STRENGTH: &str = "SignalStrength";
        /// `onc::cellular::kSIMLockStatus`.
        pub const SIM_LOCK_STATUS: &str = "SIMLockStatus";
        /// `onc::cellular::kSIMPresent`.
        pub const SIM_PRESENT: &str = "SIMPresent";
        /// `onc::cellular::kSMDPAddress`.
        pub const SMDP_ADDRESS: &str = "SMDPAddress";
        /// `onc::cellular::kSMDSAddress`.
        pub const SMDS_ADDRESS: &str = "SMDSAddress";
        /// `onc::cellular::kSupportNetworkScan`.
        pub const SUPPORT_NETWORK_SCAN: &str = "SupportNetworkScan";
        /// `onc::cellular::kTechnologyCdma1Xrtt`.
        pub const TECHNOLOGY_CDMA1_XRTT: &str = "CDMA1XRTT";
        /// `onc::cellular::kTechnologyEdge`.
        pub const TECHNOLOGY_EDGE: &str = "EDGE";
        /// `onc::cellular::kTechnologyEvdo`.
        pub const TECHNOLOGY_EVDO: &str = "EVDO";
        /// `onc::cellular::kTechnologyGprs`.
        pub const TECHNOLOGY_GPRS: &str = "GPRS";
        /// `onc::cellular::kTechnologyGsm`.
        pub const TECHNOLOGY_GSM: &str = "GSM";
        /// `onc::cellular::kTechnologyHspa`.
        pub const TECHNOLOGY_HSPA: &str = "HSPA";
        /// `onc::cellular::kTechnologyHspaPlus`.
        pub const TECHNOLOGY_HSPA_PLUS: &str = "HSPAPlus";
        /// `onc::cellular::kTechnologyLte`.
        pub const TECHNOLOGY_LTE: &str = "LTE";
        /// `onc::cellular::kTechnologyLteAdvanced`.
        pub const TECHNOLOGY_LTE_ADVANCED: &str = "LTEAdvanced";
        /// `onc::cellular::kTechnologyUmts`.
        pub const TECHNOLOGY_UMTS: &str = "UMTS";
        /// `onc::cellular::kTechnology5gNr`.
        pub const TECHNOLOGY5G_NR: &str = "5GNR";
        /// `onc::cellular::kTextMessagesAllow`.
        pub const TEXT_MESSAGES_ALLOW: &str = "Allow";
        /// `onc::cellular::kTextMessagesSuppress`.
        pub const TEXT_MESSAGES_SUPPRESS: &str = "Suppress";
        /// `onc::cellular::kTextMessagesUnset`.
        pub const TEXT_MESSAGES_UNSET: &str = "Unset";
    }
    /// `onc::cellular_provider`.
    pub mod cellular_provider {
        /// `onc::cellular_provider::kCode`.
        pub const CODE: &str = "Code";
        /// `onc::cellular_provider::kCountry`.
        pub const COUNTRY: &str = "Country";
        /// `onc::cellular_provider::kName`.
        pub const NAME: &str = "Name";
    }
    /// `onc::cellular_apn`.
    pub mod cellular_apn {
        /// `onc::cellular_apn::kAccessPointName`.
        pub const ACCESS_POINT_NAME: &str = "AccessPointName";
        /// `onc::cellular_apn::kName`.
        pub const NAME: &str = "Name";
        /// `onc::cellular_apn::kUsername`.
        pub const USERNAME: &str = "Username";
        /// `onc::cellular_apn::kPassword`.
        pub const PASSWORD: &str = "Password";
        /// `onc::cellular_apn::kAuthentication`.
        pub const AUTHENTICATION: &str = "Authentication";
        /// `onc::cellular_apn::kLocalizedName`.
        pub const LOCALIZED_NAME: &str = "LocalizedName";
        /// `onc::cellular_apn::kLanguage`.
        pub const LANGUAGE: &str = "Language";
        /// `onc::cellular_apn::kAttach`.
        pub const ATTACH: &str = "Attach";
        /// `onc::cellular_apn::kId`.
        pub const ID: &str = "Id";
        /// `onc::cellular_apn::kState`.
        pub const STATE: &str = "State";
        /// `onc::cellular_apn::kStateEnabled`.
        pub const STATE_ENABLED: &str = "Enabled";
        /// `onc::cellular_apn::kStateDisabled`.
        pub const STATE_DISABLED: &str = "Disabled";
        /// `onc::cellular_apn::kAuthenticationAutomatic`.
        pub const AUTHENTICATION_AUTOMATIC: &str = "";
        /// `onc::cellular_apn::kAuthenticationPap`.
        pub const AUTHENTICATION_PAP: &str = "PAP";
        /// `onc::cellular_apn::kAuthenticationChap`.
        pub const AUTHENTICATION_CHAP: &str = "CHAP";
        /// `onc::cellular_apn::kIpType`.
        pub const IP_TYPE: &str = "IpType";
        /// `onc::cellular_apn::kIpTypeAutomatic`.
        pub const IP_TYPE_AUTOMATIC: &str = "";
        /// `onc::cellular_apn::kIpTypeIpv4`.
        pub const IP_TYPE_IPV4: &str = "IPv4";
        /// `onc::cellular_apn::kIpTypeIpv6`.
        pub const IP_TYPE_IPV6: &str = "IPv6";
        /// `onc::cellular_apn::kIpTypeIpv4Ipv6`.
        pub const IP_TYPE_IPV4_IPV6: &str = "IPv4orIPv6";
        /// `onc::cellular_apn::kApnTypes`.
        pub const APN_TYPES: &str = "ApnTypes";
        /// `onc::cellular_apn::kApnTypeDefault`.
        pub const APN_TYPE_DEFAULT: &str = "Default";
        /// `onc::cellular_apn::kApnTypeAttach`.
        pub const APN_TYPE_ATTACH: &str = "Attach";
        /// `onc::cellular_apn::kApnTypeTether`.
        pub const APN_TYPE_TETHER: &str = "Tether";
        /// `onc::cellular_apn::kSource`.
        pub const SOURCE: &str = "Source";
        /// `onc::cellular_apn::kSourceUi`.
        pub const SOURCE_UI: &str = "Ui";
        /// `onc::cellular_apn::kSourceAdmin`.
        pub const SOURCE_ADMIN: &str = "Admin";
        /// `onc::cellular_apn::kSourceModb`.
        pub const SOURCE_MODB: &str = "Modb";
        /// `onc::cellular_apn::kSourceModem`.
        pub const SOURCE_MODEM: &str = "Modem";
    }
    /// `onc::cellular_found_network`.
    pub mod cellular_found_network {
        /// `onc::cellular_found_network::kStatus`.
        pub const STATUS: &str = "Status";
        /// `onc::cellular_found_network::kNetworkId`.
        pub const NETWORK_ID: &str = "NetworkId";
        /// `onc::cellular_found_network::kShortName`.
        pub const SHORT_NAME: &str = "ShortName";
        /// `onc::cellular_found_network::kLongName`.
        pub const LONG_NAME: &str = "LongName";
        /// `onc::cellular_found_network::kTechnology`.
        pub const TECHNOLOGY: &str = "Technology";
    }
    /// `onc::cellular_payment_portal`.
    pub mod cellular_payment_portal {
        /// `onc::cellular_payment_portal::kMethod`.
        pub const METHOD: &str = "Method";
        /// `onc::cellular_payment_portal::kPostData`.
        pub const POST_DATA: &str = "PostData";
        /// `onc::cellular_payment_portal::kUrl`.
        pub const URL: &str = "Url";
    }
    /// `onc::sim_lock_status`.
    pub mod sim_lock_status {
        /// `onc::sim_lock_status::kLockEnabled`.
        pub const LOCK_ENABLED: &str = "LockEnabled";
        /// `onc::sim_lock_status::kLockType`.
        pub const LOCK_TYPE: &str = "LockType";
        /// `onc::sim_lock_status::kRetriesLeft`.
        pub const RETRIES_LEFT: &str = "RetriesLeft";
    }
    /// `onc::connection_state`.
    pub mod connection_state {
        /// `onc::connection_state::kConnected`.
        pub const CONNECTED: &str = "Connected";
        /// `onc::connection_state::kConnecting`.
        pub const CONNECTING: &str = "Connecting";
        /// `onc::connection_state::kNotConnected`.
        pub const NOT_CONNECTED: &str = "NotConnected";
    }
    /// `onc::ipconfig`.
    pub mod ipconfig {
        /// `onc::ipconfig::kGateway`.
        pub const GATEWAY: &str = "Gateway";
        /// `onc::ipconfig::kIPAddress`.
        pub const IP_ADDRESS: &str = "IPAddress";
        /// `onc::ipconfig::kIPv4`.
        pub const I_PV4: &str = "IPv4";
        /// `onc::ipconfig::kIPv6`.
        pub const I_PV6: &str = "IPv6";
        /// `onc::ipconfig::kNameServers`.
        pub const NAME_SERVERS: &str = "NameServers";
        /// `onc::ipconfig::kRoutingPrefix`.
        pub const ROUTING_PREFIX: &str = "RoutingPrefix";
        /// `onc::ipconfig::kSearchDomains`.
        pub const SEARCH_DOMAINS: &str = "SearchDomains";
        /// `onc::ipconfig::kIncludedRoutes`.
        pub const INCLUDED_ROUTES: &str = "IncludedRoutes";
        /// `onc::ipconfig::kExcludedRoutes`.
        pub const EXCLUDED_ROUTES: &str = "ExcludedRoutes";
        /// `onc::ipconfig::kType`.
        pub const TYPE: &str = "Type";
        /// `onc::ipconfig::kWebProxyAutoDiscoveryUrl`.
        pub const WEB_PROXY_AUTO_DISCOVERY_URL: &str = "WebProxyAutoDiscoveryUrl";
        /// `onc::ipconfig::kMTU`.
        pub const MTU: &str = "MTU";
    }
    /// `onc::ethernet`.
    pub mod ethernet {
        /// `onc::ethernet::kAuthentication`.
        pub const AUTHENTICATION: &str = "Authentication";
        /// `onc::ethernet::kAuthenticationNone`.
        pub const AUTHENTICATION_NONE: &str = "None";
        /// `onc::ethernet::kEAP`.
        pub const EAP: &str = "EAP";
        /// `onc::ethernet::k8021X`.
        pub const N8021_X: &str = "8021X";
    }
    /// `onc::tether`.
    pub mod tether {
        /// `onc::tether::kBatteryPercentage`.
        pub const BATTERY_PERCENTAGE: &str = "BatteryPercentage";
        /// `onc::tether::kCarrier`.
        pub const CARRIER: &str = "Carrier";
        /// `onc::tether::kHasConnectedToHost`.
        pub const HAS_CONNECTED_TO_HOST: &str = "HasConnectedToHost";
        /// `onc::tether::kSignalStrength`.
        pub const SIGNAL_STRENGTH: &str = "SignalStrength";
    }
    /// `onc::wifi`.
    pub mod wifi {
        /// `onc::wifi::kAllowGatewayARPPolling`.
        pub const ALLOW_GATEWAY_ARP_POLLING: &str = "AllowGatewayARPPolling";
        /// `onc::wifi::kAutoConnect`.
        pub const AUTO_CONNECT: &str = "AutoConnect";
        /// `onc::wifi::kBSSID`.
        pub const BSSID: &str = "BSSID";
        /// `onc::wifi::kBSSIDAllowlist`.
        pub const BSSID_ALLOWLIST: &str = "BSSIDAllowlist";
        /// `onc::wifi::kBSSIDRequested`.
        pub const BSSID_REQUESTED: &str = "BSSIDRequested";
        /// `onc::wifi::kEAP`.
        pub const EAP: &str = "EAP";
        /// `onc::wifi::kFrequency`.
        pub const FREQUENCY: &str = "Frequency";
        /// `onc::wifi::kFrequencyList`.
        pub const FREQUENCY_LIST: &str = "FrequencyList";
        /// `onc::wifi::kHexSSID`.
        pub const HEX_SSID: &str = "HexSSID";
        /// `onc::wifi::kHiddenSSID`.
        pub const HIDDEN_SSID: &str = "HiddenSSID";
        /// `onc::wifi::kPassphrase`.
        pub const PASSPHRASE: &str = "Passphrase";
        /// `onc::wifi::kSSID`.
        pub const SSID: &str = "SSID";
        /// `onc::wifi::kSecurity`.
        pub const SECURITY: &str = "Security";
        /// `onc::wifi::kSecurityNone`.
        pub const SECURITY_NONE: &str = "None";
        /// `onc::wifi::kSignalStrength`.
        pub const SIGNAL_STRENGTH: &str = "SignalStrength";
        /// `onc::wifi::kSignalStrengthRssi`.
        pub const SIGNAL_STRENGTH_RSSI: &str = "SignalStrengthRssi";
        /// `onc::wifi::kWEP_PSK`.
        pub const WEP_PSK: &str = "WEP-PSK";
        /// `onc::wifi::kWEP_8021X`.
        pub const WEP_8021_X: &str = "WEP-8021X";
        /// `onc::wifi::kWPA_PSK`.
        pub const WPA_PSK: &str = "WPA-PSK";
        /// `onc::wifi::kWPA2_PSK`.
        pub const WPA2_PSK: &str = "WPA2-PSK";
        /// `onc::wifi::kWPA_EAP`.
        pub const WPA_EAP: &str = "WPA-EAP";
        /// `onc::wifi::kPasspointId`.
        pub const PASSPOINT_ID: &str = "PasspointId";
        /// `onc::wifi::kPasspointMatchType`.
        pub const PASSPOINT_MATCH_TYPE: &str = "PasspointMatchType";
    }
    /// `onc::wimax_deprecated`.
    pub mod wimax_deprecated {
        /// `onc::wimax_deprecated::kAutoConnect`.
        pub const AUTO_CONNECT: &str = "AutoConnect";
        /// `onc::wimax_deprecated::kEAP`.
        pub const EAP: &str = "EAP";
    }
    /// `onc::client_cert`.
    pub mod client_cert {
        /// `onc::client_cert::kClientCertProvisioningProfileId`.
        pub const CLIENT_CERT_PROVISIONING_PROFILE_ID: &str = "ClientCertProvisioningProfileId";
        /// `onc::client_cert::kClientCertPattern`.
        pub const CLIENT_CERT_PATTERN: &str = "ClientCertPattern";
        /// `onc::client_cert::kClientCertPKCS11Id`.
        pub const CLIENT_CERT_PKCS11_ID: &str = "ClientCertPKCS11Id";
        /// `onc::client_cert::kClientCertRef`.
        pub const CLIENT_CERT_REF: &str = "ClientCertRef";
        /// `onc::client_cert::kClientCertType`.
        pub const CLIENT_CERT_TYPE: &str = "ClientCertType";
        /// `onc::client_cert::kClientCertTypeNone`.
        pub const CLIENT_CERT_TYPE_NONE: &str = "None";
        /// `onc::client_cert::kCommonName`.
        pub const COMMON_NAME: &str = "CommonName";
        /// `onc::client_cert::kEmailAddress`.
        pub const EMAIL_ADDRESS: &str = "EmailAddress";
        /// `onc::client_cert::kEnrollmentURI`.
        pub const ENROLLMENT_URI: &str = "EnrollmentURI";
        /// `onc::client_cert::kIssuerCARef`.
        pub const ISSUER_CA_REF: &str = "IssuerCARef";
        /// `onc::client_cert::kIssuerCAPEMs`.
        pub const ISSUER_CAPE_MS: &str = "IssuerCAPEMs";
        /// `onc::client_cert::kIssuer`.
        pub const ISSUER: &str = "Issuer";
        /// `onc::client_cert::kLocality`.
        pub const LOCALITY: &str = "Locality";
        /// `onc::client_cert::kOrganization`.
        pub const ORGANIZATION: &str = "Organization";
        /// `onc::client_cert::kOrganizationalUnit`.
        pub const ORGANIZATIONAL_UNIT: &str = "OrganizationalUnit";
        /// `onc::client_cert::kPattern`.
        pub const PATTERN: &str = "Pattern";
        /// `onc::client_cert::kProvisioningProfileId`.
        pub const PROVISIONING_PROFILE_ID: &str = "ProvisioningProfileId";
        /// `onc::client_cert::kPKCS11Id`.
        pub const PKCS11_ID: &str = "PKCS11Id";
        /// `onc::client_cert::kRef`.
        pub const REF: &str = "Ref";
        /// `onc::client_cert::kSubject`.
        pub const SUBJECT: &str = "Subject";
    }
    /// `onc::certificate`.
    pub mod certificate {
        /// `onc::certificate::kAuthority`.
        pub const AUTHORITY: &str = "Authority";
        /// `onc::certificate::kClient`.
        pub const CLIENT: &str = "Client";
        /// `onc::certificate::kGUID`.
        pub const GUID: &str = "GUID";
        /// `onc::certificate::kPKCS12`.
        pub const PKCS12: &str = "PKCS12";
        /// `onc::certificate::kScope`.
        pub const SCOPE: &str = "Scope";
        /// `onc::certificate::kServer`.
        pub const SERVER: &str = "Server";
        /// `onc::certificate::kTrustBits`.
        pub const TRUST_BITS: &str = "TrustBits";
        /// `onc::certificate::kType`.
        pub const TYPE: &str = "Type";
        /// `onc::certificate::kWeb`.
        pub const WEB: &str = "Web";
        /// `onc::certificate::kX509`.
        pub const X509: &str = "X509";
    }
    /// `onc::scope`.
    pub mod scope {
        /// `onc::scope::kDefault`.
        pub const DEFAULT: &str = "Default";
        /// `onc::scope::kExtension`.
        pub const EXTENSION: &str = "Extension";
        /// `onc::scope::kId`.
        pub const ID: &str = "Id";
        /// `onc::scope::kType`.
        pub const TYPE: &str = "Type";
    }
    /// `onc::encrypted`.
    pub mod encrypted {
        /// `onc::encrypted::kAES256`.
        pub const AES256: &str = "AES256";
        /// `onc::encrypted::kCipher`.
        pub const CIPHER: &str = "Cipher";
        /// `onc::encrypted::kCiphertext`.
        pub const CIPHERTEXT: &str = "Ciphertext";
        /// `onc::encrypted::kHMACMethod`.
        pub const HMAC_METHOD: &str = "HMACMethod";
        /// `onc::encrypted::kHMAC`.
        pub const HMAC: &str = "HMAC";
        /// `onc::encrypted::kIV`.
        pub const IV: &str = "IV";
        /// `onc::encrypted::kIterations`.
        pub const ITERATIONS: &str = "Iterations";
        /// `onc::encrypted::kPBKDF2`.
        pub const PBKDF2: &str = "PBKDF2";
        /// `onc::encrypted::kSHA1`.
        pub const SHA1: &str = "SHA1";
        /// `onc::encrypted::kSalt`.
        pub const SALT: &str = "Salt";
        /// `onc::encrypted::kStretch`.
        pub const STRETCH: &str = "Stretch";
    }
    /// `onc::eap`.
    pub mod eap {
        /// `onc::eap::kAnonymousIdentity`.
        pub const ANONYMOUS_IDENTITY: &str = "AnonymousIdentity";
        /// `onc::eap::kAutomatic`.
        pub const AUTOMATIC: &str = "Automatic";
        /// `onc::eap::kCHAP`.
        pub const CHAP: &str = "CHAP";
        /// `onc::eap::kDomainSuffixMatch`.
        pub const DOMAIN_SUFFIX_MATCH: &str = "DomainSuffixMatch";
        /// `onc::eap::kEAP_AKA`.
        pub const EAP_AKA: &str = "EAP-AKA";
        /// `onc::eap::kEAP_FAST`.
        pub const EAP_FAST: &str = "EAP-FAST";
        /// `onc::eap::kEAP_SIM`.
        pub const EAP_SIM: &str = "EAP-SIM";
        /// `onc::eap::kEAP_TLS`.
        pub const EAP_TLS: &str = "EAP-TLS";
        /// `onc::eap::kEAP_TTLS`.
        pub const EAP_TTLS: &str = "EAP-TTLS";
        /// `onc::eap::kGTC`.
        pub const GTC: &str = "GTC";
        /// `onc::eap::kIdentity`.
        pub const IDENTITY: &str = "Identity";
        /// `onc::eap::kInner`.
        pub const INNER: &str = "Inner";
        /// `onc::eap::kLEAP`.
        pub const LEAP: &str = "LEAP";
        /// `onc::eap::kMD5`.
        pub const MD5: &str = "MD5";
        /// `onc::eap::kMSCHAP`.
        pub const MSCHAP: &str = "MSCHAP";
        /// `onc::eap::kMSCHAPv2`.
        pub const MSCHA_PV2: &str = "MSCHAPv2";
        /// `onc::eap::kOuter`.
        pub const OUTER: &str = "Outer";
        /// `onc::eap::kPAP`.
        pub const PAP: &str = "PAP";
        /// `onc::eap::kPEAP`.
        pub const PEAP: &str = "PEAP";
        /// `onc::eap::kPassword`.
        pub const PASSWORD: &str = "Password";
        /// `onc::eap::kSaveCredentials`.
        pub const SAVE_CREDENTIALS: &str = "SaveCredentials";
        /// `onc::eap::kServerCAPEMs`.
        pub const SERVER_CAPE_MS: &str = "ServerCAPEMs";
        /// `onc::eap::kServerCARef`.
        pub const SERVER_CA_REF: &str = "ServerCARef";
        /// `onc::eap::kServerCARefs`.
        pub const SERVER_CA_REFS: &str = "ServerCARefs";
        /// `onc::eap::kSubjectMatch`.
        pub const SUBJECT_MATCH: &str = "SubjectMatch";
        /// `onc::eap::kSubjectAlternativeNameMatch`.
        pub const SUBJECT_ALTERNATIVE_NAME_MATCH: &str = "SubjectAlternativeNameMatch";
        /// `onc::eap::kTLSVersionMax`.
        pub const TLS_VERSION_MAX: &str = "TLSVersionMax";
        /// `onc::eap::kUseSystemCAs`.
        pub const USE_SYSTEM_C_AS: &str = "UseSystemCAs";
        /// `onc::eap::kUseProactiveKeyCaching`.
        pub const USE_PROACTIVE_KEY_CACHING: &str = "UseProactiveKeyCaching";
    }
    /// `onc::eap_subject_alternative_name_match`.
    pub mod eap_subject_alternative_name_match {
        /// `onc::eap_subject_alternative_name_match::kType`.
        pub const TYPE: &str = "Type";
        /// `onc::eap_subject_alternative_name_match::kValue`.
        pub const VALUE: &str = "Value";
        /// `onc::eap_subject_alternative_name_match::kEMAIL`.
        pub const EMAIL: &str = "EMAIL";
        /// `onc::eap_subject_alternative_name_match::kDNS`.
        pub const DNS: &str = "DNS";
        /// `onc::eap_subject_alternative_name_match::kURI`.
        pub const URI: &str = "URI";
    }
    /// `onc::vpn`.
    pub mod vpn {
        /// `onc::vpn::kArcVpn`.
        pub const ARC_VPN: &str = "ARCVPN";
        /// `onc::vpn::kAutoConnect`.
        pub const AUTO_CONNECT: &str = "AutoConnect";
        /// `onc::vpn::kHost`.
        pub const HOST: &str = "Host";
        /// `onc::vpn::kIPsec`.
        pub const I_PSEC: &str = "IPsec";
        /// `onc::vpn::kL2TP`.
        pub const L2_TP: &str = "L2TP";
        /// `onc::vpn::kOpenVPN`.
        pub const OPEN_VPN: &str = "OpenVPN";
        /// `onc::vpn::kPassword`.
        pub const PASSWORD: &str = "Password";
        /// `onc::vpn::kSaveCredentials`.
        pub const SAVE_CREDENTIALS: &str = "SaveCredentials";
        /// `onc::vpn::kThirdPartyVpn`.
        pub const THIRD_PARTY_VPN: &str = "ThirdPartyVPN";
        /// `onc::vpn::kTypeL2TP_IPsec`.
        pub const TYPE_L2TP_IPSEC: &str = "L2TP-IPsec";
        /// `onc::vpn::kType`.
        pub const TYPE: &str = "Type";
        /// `onc::vpn::kUsername`.
        pub const USERNAME: &str = "Username";
        /// `onc::vpn::kWireGuard`.
        pub const WIRE_GUARD: &str = "WireGuard";
    }
    /// `onc::ipsec`.
    pub mod ipsec {
        /// `onc::ipsec::kAuthenticationType`.
        pub const AUTHENTICATION_TYPE: &str = "AuthenticationType";
        /// `onc::ipsec::kCert`.
        pub const CERT: &str = "Cert";
        /// `onc::ipsec::kEAP`.
        pub const EAP: &str = "EAP";
        /// `onc::ipsec::kGroup`.
        pub const GROUP: &str = "Group";
        /// `onc::ipsec::kIKEVersion`.
        pub const IKE_VERSION: &str = "IKEVersion";
        /// `onc::ipsec::kLocalIdentity`.
        pub const LOCAL_IDENTITY: &str = "LocalIdentity";
        /// `onc::ipsec::kPSK`.
        pub const PSK: &str = "PSK";
        /// `onc::ipsec::kRemoteIdentity`.
        pub const REMOTE_IDENTITY: &str = "RemoteIdentity";
        /// `onc::ipsec::kServerCAPEMs`.
        pub const SERVER_CAPE_MS: &str = "ServerCAPEMs";
        /// `onc::ipsec::kServerCARef`.
        pub const SERVER_CA_REF: &str = "ServerCARef";
        /// `onc::ipsec::kServerCARefs`.
        pub const SERVER_CA_REFS: &str = "ServerCARefs";
        /// `onc::ipsec::kXAUTH`.
        pub const XAUTH: &str = "XAUTH";
    }
    /// `onc::l2tp`.
    pub mod l2tp {
        /// `onc::l2tp::kLcpEchoDisabled`.
        pub const LCP_ECHO_DISABLED: &str = "LcpEchoDisabled";
        /// `onc::l2tp::kPassword`.
        pub const PASSWORD: &str = "Password";
        /// `onc::l2tp::kSaveCredentials`.
        pub const SAVE_CREDENTIALS: &str = "SaveCredentials";
        /// `onc::l2tp::kUsername`.
        pub const USERNAME: &str = "Username";
    }
    /// `onc::openvpn`.
    pub mod openvpn {
        /// `onc::openvpn::kAuthNoCache`.
        pub const AUTH_NO_CACHE: &str = "AuthNoCache";
        /// `onc::openvpn::kAuthRetry`.
        pub const AUTH_RETRY: &str = "AuthRetry";
        /// `onc::openvpn::kAuth`.
        pub const AUTH: &str = "Auth";
        /// `onc::openvpn::kCipher`.
        pub const CIPHER: &str = "Cipher";
        /// `onc::openvpn::kCompLZO`.
        pub const COMP_LZO: &str = "CompLZO";
        /// `onc::openvpn::kCompNoAdapt`.
        pub const COMP_NO_ADAPT: &str = "CompNoAdapt";
        /// `onc::openvpn::kCompressionAlgorithm`.
        pub const COMPRESSION_ALGORITHM: &str = "CompressionAlgorithm";
        /// `onc::openvpn::kExtraHosts`.
        pub const EXTRA_HOSTS: &str = "ExtraHosts";
        /// `onc::openvpn::kIgnoreDefaultRoute`.
        pub const IGNORE_DEFAULT_ROUTE: &str = "IgnoreDefaultRoute";
        /// `onc::openvpn::kInteract`.
        pub const INTERACT: &str = "interact";
        /// `onc::openvpn::kKeyDirection`.
        pub const KEY_DIRECTION: &str = "KeyDirection";
        /// `onc::openvpn::kNoInteract`.
        pub const NO_INTERACT: &str = "nointeract";
        /// `onc::openvpn::kNone`.
        pub const NONE: &str = "none";
        /// `onc::openvpn::kNsCertType`.
        pub const NS_CERT_TYPE: &str = "NsCertType";
        /// `onc::openvpn::kOTP`.
        pub const OTP: &str = "OTP";
        /// `onc::openvpn::kPassword`.
        pub const PASSWORD: &str = "Password";
        /// `onc::openvpn::kPort`.
        pub const PORT: &str = "Port";
        /// `onc::openvpn::kProto`.
        pub const PROTO: &str = "Proto";
        /// `onc::openvpn::kPushPeerInfo`.
        pub const PUSH_PEER_INFO: &str = "PushPeerInfo";
        /// `onc::openvpn::kRemoteCertEKU`.
        pub const REMOTE_CERT_EKU: &str = "RemoteCertEKU";
        /// `onc::openvpn::kRemoteCertKU`.
        pub const REMOTE_CERT_KU: &str = "RemoteCertKU";
        /// `onc::openvpn::kRemoteCertTLS`.
        pub const REMOTE_CERT_TLS: &str = "RemoteCertTLS";
        /// `onc::openvpn::kRenegSec`.
        pub const RENEG_SEC: &str = "RenegSec";
        /// `onc::openvpn::kServerCAPEMs`.
        pub const SERVER_CAPE_MS: &str = "ServerCAPEMs";
        /// `onc::openvpn::kServerCARef`.
        pub const SERVER_CA_REF: &str = "ServerCARef";
        /// `onc::openvpn::kServerCARefs`.
        pub const SERVER_CA_REFS: &str = "ServerCARefs";
        /// `onc::openvpn::kServerCertPEM`.
        pub const SERVER_CERT_PEM: &str = "ServerCertPEM";
        /// `onc::openvpn::kServerCertRef`.
        pub const SERVER_CERT_REF: &str = "ServerCertRef";
        /// `onc::openvpn::kServerPollTimeout`.
        pub const SERVER_POLL_TIMEOUT: &str = "ServerPollTimeout";
        /// `onc::openvpn::kServer`.
        pub const SERVER: &str = "server";
        /// `onc::openvpn::kShaper`.
        pub const SHAPER: &str = "Shaper";
        /// `onc::openvpn::kStaticChallenge`.
        pub const STATIC_CHALLENGE: &str = "StaticChallenge";
        /// `onc::openvpn::kTLSAuthContents`.
        pub const TLS_AUTH_CONTENTS: &str = "TLSAuthContents";
        /// `onc::openvpn::kTLSRemote`.
        pub const TLS_REMOTE: &str = "TLSRemote";
        /// `onc::openvpn::kTLSVersionMin`.
        pub const TLS_VERSION_MIN: &str = "TLSVersionMin";
        /// `onc::openvpn::kUserAuthenticationType`.
        pub const USER_AUTHENTICATION_TYPE: &str = "UserAuthenticationType";
        /// `onc::openvpn::kVerb`.
        pub const VERB: &str = "Verb";
        /// `onc::openvpn::kVerifyHash`.
        pub const VERIFY_HASH: &str = "VerifyHash";
        /// `onc::openvpn::kVerifyX509`.
        pub const VERIFY_X509: &str = "VerifyX509";
    }
    /// `onc::wireguard`.
    pub mod wireguard {
        /// `onc::wireguard::kAllowedIPs`.
        pub const ALLOWED_I_PS: &str = "AllowedIPs";
        /// `onc::wireguard::kEndpoint`.
        pub const ENDPOINT: &str = "Endpoint";
        /// `onc::wireguard::kIPAddresses`.
        pub const IP_ADDRESSES: &str = "IPAddresses";
        /// `onc::wireguard::kPeers`.
        pub const PEERS: &str = "Peers";
        /// `onc::wireguard::kPersistentKeepalive`.
        pub const PERSISTENT_KEEPALIVE: &str = "PersistentKeepalive";
        /// `onc::wireguard::kPresharedKey`.
        pub const PRESHARED_KEY: &str = "PresharedKey";
        /// `onc::wireguard::kPrivateKey`.
        pub const PRIVATE_KEY: &str = "PrivateKey";
        /// `onc::wireguard::kPublicKey`.
        pub const PUBLIC_KEY: &str = "PublicKey";
    }
    /// `onc::openvpn_compression_algorithm`.
    pub mod openvpn_compression_algorithm {
        /// `onc::openvpn_compression_algorithm::kFramingOnly`.
        pub const FRAMING_ONLY: &str = "FramingOnly";
        /// `onc::openvpn_compression_algorithm::kLz4`.
        pub const LZ4: &str = "LZ4";
        /// `onc::openvpn_compression_algorithm::kLz4V2`.
        pub const LZ4_V2: &str = "LZ4-V2";
        /// `onc::openvpn_compression_algorithm::kLzo`.
        pub const LZO: &str = "LZO";
        /// `onc::openvpn_compression_algorithm::kNone`.
        pub const NONE: &str = "None";
    }
    /// `onc::openvpn_user_auth_type`.
    pub mod openvpn_user_auth_type {
        /// `onc::openvpn_user_auth_type::kNone`.
        pub const NONE: &str = "None";
        /// `onc::openvpn_user_auth_type::kOTP`.
        pub const OTP: &str = "OTP";
        /// `onc::openvpn_user_auth_type::kPassword`.
        pub const PASSWORD: &str = "Password";
        /// `onc::openvpn_user_auth_type::kPasswordAndOTP`.
        pub const PASSWORD_AND_OTP: &str = "PasswordAndOTP";
    }
    /// `onc::third_party_vpn`.
    pub mod third_party_vpn {
        /// `onc::third_party_vpn::kExtensionID`.
        pub const EXTENSION_ID: &str = "ExtensionID";
        /// `onc::third_party_vpn::kProviderName`.
        pub const PROVIDER_NAME: &str = "ProviderName";
    }
    /// `onc::arc_vpn`.
    pub mod arc_vpn {
        /// `onc::arc_vpn::kTunnelChrome`.
        pub const TUNNEL_CHROME: &str = "TunnelChrome";
    }
    /// `onc::verify_x509`.
    pub mod verify_x509 {
        /// `onc::verify_x509::kName`.
        pub const NAME: &str = "Name";
        /// `onc::verify_x509::kType`.
        pub const TYPE: &str = "Type";
        /// `onc::verify_x509::kNamePrefix`.
        pub const NAME_PREFIX: &str = "name-prefix";
        /// `onc::verify_x509::kSubject`.
        pub const SUBJECT: &str = "subject";
    }
    /// `onc::types`.
    pub mod types {
        /// `onc::types::kName`.
        pub const NAME: &str = "name";
        /// `onc::types::kNamePrefix`.
        pub const NAME_PREFIX: &str = "name-prefix";
        /// `onc::types::kSubject`.
        pub const SUBJECT: &str = "subject";
    }
    /// `onc::substitutes`.
    pub mod substitutes {
        /// `onc::substitutes::kLoginEmail`.
        pub const LOGIN_EMAIL: &str = "LOGIN_EMAIL";
        /// `onc::substitutes::kLoginID`.
        pub const LOGIN_ID: &str = "LOGIN_ID";
        /// `onc::substitutes::kCertSANEmail`.
        pub const CERT_SAN_EMAIL: &str = "CERT_SAN_EMAIL";
        /// `onc::substitutes::kCertSANUPN`.
        pub const CERT_SANUPN: &str = "CERT_SAN_UPN";
        /// `onc::substitutes::kCertSubjectCommonName`.
        pub const CERT_SUBJECT_COMMON_NAME: &str = "CERT_SUBJECT_COMMON_NAME";
        /// `onc::substitutes::kDeviceSerialNumber`.
        pub const DEVICE_SERIAL_NUMBER: &str = "DEVICE_SERIAL_NUMBER";
        /// `onc::substitutes::kDeviceAssetId`.
        pub const DEVICE_ASSET_ID: &str = "DEVICE_ASSET_ID";
        /// `onc::substitutes::kPasswordPlaceholderVerbatim`.
        pub const PASSWORD_PLACEHOLDER_VERBATIM: &str = "${PASSWORD}";
    }
    /// `onc::proxy`.
    pub mod proxy {
        /// `onc::proxy::kDirect`.
        pub const DIRECT: &str = "Direct";
        /// `onc::proxy::kExcludeDomains`.
        pub const EXCLUDE_DOMAINS: &str = "ExcludeDomains";
        /// `onc::proxy::kFtp`.
        pub const FTP: &str = "FTPProxy";
        /// `onc::proxy::kHost`.
        pub const HOST: &str = "Host";
        /// `onc::proxy::kHttp`.
        pub const HTTP: &str = "HTTPProxy";
        /// `onc::proxy::kHttps`.
        pub const HTTPS: &str = "SecureHTTPProxy";
        /// `onc::proxy::kManual`.
        pub const MANUAL: &str = "Manual";
        /// `onc::proxy::kPAC`.
        pub const PAC: &str = "PAC";
        /// `onc::proxy::kPort`.
        pub const PORT: &str = "Port";
        /// `onc::proxy::kSocks`.
        pub const SOCKS: &str = "SOCKS";
        /// `onc::proxy::kType`.
        pub const TYPE: &str = "Type";
        /// `onc::proxy::kWPAD`.
        pub const WPAD: &str = "WPAD";
    }
    /// `onc::global_network_config`.
    pub mod global_network_config {
        /// `onc::global_network_config::kAllowAPNModification`.
        pub const ALLOW_APN_MODIFICATION: &str = "AllowAPNModification";
        /// `onc::global_network_config::kAllowCellularSimLock`.
        pub const ALLOW_CELLULAR_SIM_LOCK: &str = "AllowCellularSimLock";
        /// `onc::global_network_config::kAllowCellularHotspot`.
        pub const ALLOW_CELLULAR_HOTSPOT: &str = "AllowCellularHotspot";
        /// `onc::global_network_config::kAllowOnlyPolicyCellularNetworks`.
        pub const ALLOW_ONLY_POLICY_CELLULAR_NETWORKS: &str = "AllowOnlyPolicyCellularNetworks";
        /// `onc::global_network_config::kAllowOnlyPolicyNetworksToAutoconnect`.
        pub const ALLOW_ONLY_POLICY_NETWORKS_TO_AUTOCONNECT: &str =
            "AllowOnlyPolicyNetworksToAutoconnect";
        /// `onc::global_network_config::kAllowOnlyPolicyWiFiToConnect`.
        pub const ALLOW_ONLY_POLICY_WI_FI_TO_CONNECT: &str = "AllowOnlyPolicyNetworksToConnect";
        /// `onc::global_network_config::kAllowOnlyPolicyWiFiToConnectIfAvailable`.
        pub const ALLOW_ONLY_POLICY_WI_FI_TO_CONNECT_IF_AVAILABLE: &str =
            "AllowOnlyPolicyNetworksToConnectIfAvailable";
        /// `onc::global_network_config::kAllowTextMessages`.
        pub const ALLOW_TEXT_MESSAGES: &str = "AllowTextMessages";
        /// `onc::global_network_config::kBlacklistedHexSSIDs`.
        pub const BLACKLISTED_HEX_SSI_DS: &str = "BlacklistedHexSSIDs";
        /// `onc::global_network_config::kBlockedHexSSIDs`.
        pub const BLOCKED_HEX_SSI_DS: &str = "BlockedHexSSIDs";
        /// `onc::global_network_config::kDisableNetworkTypes`.
        pub const DISABLE_NETWORK_TYPES: &str = "DisableNetworkTypes";
        /// `onc::global_network_config::kRecommendedValuesAreEphemeral`.
        pub const RECOMMENDED_VALUES_ARE_EPHEMERAL: &str = "RecommendedValuesAreEphemeral";
        /// `onc::global_network_config::kPSIMAdminAssignedAPNIds`.
        pub const PSIM_ADMIN_ASSIGNED_APN_IDS: &str = "PSIMAdminAssignedAPNIds";
        /// `onc::global_network_config::kPSIMAdminAssignedAPNs`.
        pub const PSIM_ADMIN_ASSIGNED_AP_NS: &str = "PSIMAdminAssignedAPNs";
        /// `onc::global_network_config::kUserCreatedNetworkConfigurationsAreEphemeral`.
        pub const USER_CREATED_NETWORK_CONFIGURATIONS_ARE_EPHEMERAL: &str =
            "UserCreatedNetworkConfigurationsAreEphemeral";
        /// `onc::global_network_config::kDisconnectWiFiOnEthernet`.
        pub const DISCONNECT_WI_FI_ON_ETHERNET: &str = "DisconnectWiFiOnEthernet";
        /// `onc::global_network_config::kDisconnectWiFiOnEthernetWhenConnected`.
        pub const DISCONNECT_WI_FI_ON_ETHERNET_WHEN_CONNECTED: &str = "WhenConnected";
        /// `onc::global_network_config::kDisconnectWiFiOnEthernetWhenOnline`.
        pub const DISCONNECT_WI_FI_ON_ETHERNET_WHEN_ONLINE: &str = "WhenOnline";
    }
    /// `onc::device_state`.
    pub mod device_state {
        /// `onc::device_state::kUninitialized`.
        pub const UNINITIALIZED: &str = "Uninitialized";
        /// `onc::device_state::kDisabled`.
        pub const DISABLED: &str = "Disabled";
        /// `onc::device_state::kEnabling`.
        pub const ENABLING: &str = "Enabling";
        /// `onc::device_state::kEnabled`.
        pub const ENABLED: &str = "Enabled";
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn augmentation_and_common_constants_match_the_header() {
        // Values of `components/onc/onc_constants.h`, namespace `onc`.
        assert_eq!(onc_constants::AUGMENTATION_ACTIVE_SETTING, "Active");
        assert_eq!(onc_constants::AUGMENTATION_EFFECTIVE_SETTING, "Effective");
        assert_eq!(onc_constants::AUGMENTATION_USER_POLICY, "UserPolicy");
        assert_eq!(onc_constants::AUGMENTATION_DEVICE_POLICY, "DevicePolicy");
        assert_eq!(onc_constants::AUGMENTATION_USER_SETTING, "UserSetting");
        assert_eq!(onc_constants::AUGMENTATION_SHARED_SETTING, "SharedSetting");
        assert_eq!(onc_constants::AUGMENTATION_USER_EDITABLE, "UserEditable");
        assert_eq!(
            onc_constants::AUGMENTATION_DEVICE_EDITABLE,
            "DeviceEditable"
        );
        assert_eq!(
            onc_constants::AUGMENTATION_ACTIVE_EXTENSION,
            "ActiveExtension"
        );
        assert_eq!(onc_constants::RECOMMENDED, "Recommended");
        assert_eq!(onc_constants::REMOVE, "Remove");
    }

    #[test]
    fn get_shill_property_name_takes_the_first_match() {
        let table = [
            FieldTranslationEntry {
                onc_field_name: "Type",
                shill_property_name: "Type",
            },
            FieldTranslationEntry {
                onc_field_name: "Type",
                shill_property_name: "Second",
            },
        ];
        assert_eq!(get_shill_property_name("Type", &table), Some("Type"));
        assert_eq!(get_shill_property_name("Missing", &table), None);
        assert_eq!(get_shill_property_name("", &table), None);
    }

    #[test]
    fn translate_string_functions_map_both_ways() {
        let table = [
            StringTranslationEntry {
                onc_value: "WPA-PSK",
                shill_value: "psk",
            },
            StringTranslationEntry {
                onc_value: "None",
                shill_value: "none",
            },
        ];
        assert_eq!(translate_string_to_shill(&table, "WPA-PSK"), Some("psk"));
        assert_eq!(translate_string_to_shill(&table, "psk"), None);
        assert_eq!(translate_string_to_onc(&table, "none"), Some("None"));
        assert_eq!(translate_string_to_onc(&table, "None"), None);
        assert_eq!(translate_string_to_onc(&[], "none"), None);
    }
}
