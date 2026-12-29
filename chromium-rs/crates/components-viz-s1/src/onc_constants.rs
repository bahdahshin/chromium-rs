// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Constants for ONC properties, from `components/onc/onc_constants.h` and
//! `onc_constants.cc`.
//!
//! The C++ namespace `onc` is this module. Each C++ namespace inside it is a
//! Rust module with the same name, and each `kName` constant is `NAME`, in
//! upper case. Each constant is the string that ONC uses.
//!
//! ## Not ported
//!
//! - Nothing in the header. Its constants, the `ONCSource` enum and the four
//!   property functions are all here.
//!
//! ## Differences from the C++
//!
//! - `ONC_SOURCE_*` values are `OncSource` variants. Their numbers are kept.
//! - The C++ constant `k8021X` is `_8021X` here, because a Rust name cannot
//!   start with a digit.
//! - `base::StrCat` is `format!`.

/// Indicates from which source an ONC blob comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum OncSource {
    Unknown = 0,
    None = 1,
    UserImport = 2,
    DevicePolicy = 3,
    UserPolicy = 4,
}

// These keys are used to augment the dictionary resulting from merging the
// different settings and policies.

// The setting that Shill declared to be using. For example, if no policy and no
// user setting exists, Shill might still report a property like network
// security options or a SSID.
pub const AUGMENTATION_ACTIVE_SETTING: &str = "Active";
// The one of different setting sources (user/device policy, user/shared
// settings) that has highest priority over the others.
pub const AUGMENTATION_EFFECTIVE_SETTING: &str = "Effective";
pub const AUGMENTATION_USER_POLICY: &str = "UserPolicy";
pub const AUGMENTATION_DEVICE_POLICY: &str = "DevicePolicy";
pub const AUGMENTATION_USER_SETTING: &str = "UserSetting";
pub const AUGMENTATION_SHARED_SETTING: &str = "SharedSetting";
pub const AUGMENTATION_USER_EDITABLE: &str = "UserEditable";
pub const AUGMENTATION_DEVICE_EDITABLE: &str = "DeviceEditable";

// Special key for indicating that the Effective value is the Active value
// and was set by an extension. Used for ProxySettings.
pub const AUGMENTATION_ACTIVE_EXTENSION: &str = "ActiveExtension";

// Common keys/values.
pub const RECOMMENDED: &str = "Recommended";
pub const REMOVE: &str = "Remove";

// Top Level Configuration
pub mod toplevel_config {
    pub const ADMIN_APN_LIST: &str = "AdminAPNList";
    pub const CERTIFICATES: &str = "Certificates";
    pub const ENCRYPTED_CONFIGURATION: &str = "EncryptedConfiguration";
    pub const NETWORK_CONFIGURATIONS: &str = "NetworkConfigurations";
    pub const GLOBAL_NETWORK_CONFIGURATION: &str = "GlobalNetworkConfiguration";
    pub const TYPE: &str = "Type";
    pub const UNENCRYPTED_CONFIGURATION: &str = "UnencryptedConfiguration";
}

// NetworkConfiguration.
pub mod network_config {
    pub fn cellular_property(property: &str) -> String {
        format!("{}.{}", CELLULAR, property)
    }

    pub fn tether_property(property: &str) -> String {
        format!("{}.{}", TETHER, property)
    }

    pub fn vpn_property(property: &str) -> String {
        format!("{}.{}", VPN, property)
    }

    pub fn wifi_property(property: &str) -> String {
        format!("{}.{}", WI_FI, property)
    }

    pub const CELLULAR: &str = "Cellular";
    pub const CHECK_CAPTIVE_PORTAL: &str = "CheckCaptivePortal";
    pub const DEVICE: &str = "Device";
    pub const ETHERNET: &str = "Ethernet";
    pub const GUID: &str = "GUID";
    pub const IP_ADDRESS_CONFIG_TYPE: &str = "IPAddressConfigType";
    pub const IP_CONFIGS: &str = "IPConfigs";
    pub const IP_CONFIG_TYPE_DHCP: &str = "DHCP";
    pub const IP_CONFIG_TYPE_STATIC: &str = "Static";
    pub const SAVED_IP_CONFIG: &str = "SavedIPConfig";
    pub const STATIC_IP_CONFIG: &str = "StaticIPConfig";
    pub const MAC_ADDRESS: &str = "MacAddress";
    pub const METERED: &str = "Metered";
    pub const NAME_SERVERS_CONFIG_TYPE: &str = "NameServersConfigType";
    pub const NAME: &str = "Name";
    pub const PRIORITY: &str = "Priority";
    pub const PROXY_SETTINGS: &str = "ProxySettings";
    pub const SOURCE: &str = "Source";
    pub const SOURCE_DEVICE: &str = "Device";
    pub const SOURCE_DEVICE_POLICY: &str = "DevicePolicy";
    pub const SOURCE_NONE: &str = "None";
    pub const SOURCE_USER: &str = "User";
    pub const SOURCE_USER_POLICY: &str = "UserPolicy";
    pub const CONNECTION_STATE: &str = "ConnectionState";
    pub const RESTRICTED_CONNECTIVITY: &str = "RestrictedConnectivity";
    pub const CONNECTABLE: &str = "Connectable";
    pub const ERROR_STATE: &str = "ErrorState";
    pub const TETHER: &str = "Tether";
    pub const TRAFFIC_COUNTER_RESET_TIME: &str = "TrafficCounterResetTime";
    pub const TYPE: &str = "Type";
    pub const VPN: &str = "VPN";
    pub const WI_FI: &str = "WiFi";
    pub const WIMAX_DEPRECATED: &str = "WiMAX";
}

pub mod network_type {
    pub const CELLULAR: &str = "Cellular";
    pub const ETHERNET: &str = "Ethernet";
    pub const TETHER: &str = "Tether";
    pub const VPN: &str = "VPN";
    pub const WI_FI: &str = "WiFi";
    pub const WIMAX_DEPRECATED: &str = "WiMAX";
    // Patterns matching multiple types, not part of the ONC spec.
    pub const ALL_TYPES: &str = "All";
    pub const WIRELESS: &str = "Wireless";
}

pub mod check_captive_portal {
    pub const FALSE: &str = "False";
    pub const HTTP_ONLY: &str = "HTTPOnly";
    pub const TRUE: &str = "True";
}

pub mod cellular {
    pub const ACTIVATION_STATE: &str = "ActivationState";
    pub const ACTIVATED: &str = "Activated";
    pub const ACTIVATING: &str = "Activating";
    pub const AUTO_CONNECT: &str = "AutoConnect";
    pub const NOT_ACTIVATED: &str = "NotActivated";
    pub const PARTIALLY_ACTIVATED: &str = "PartiallyActivated";
    pub const ACTIVATION_TYPE: &str = "ActivationType";
    pub const ADMIN_ASSIGNED_APN_IDS: &str = "AdminAssignedAPNIds";
    pub const ALLOW_ROAMING: &str = "AllowRoaming";
    pub const APN: &str = "APN";
    pub const APN_LIST: &str = "APNList";
    pub const CUSTOM_APN_LIST: &str = "CustomAPNList";
    pub const ESN: &str = "ESN";
    pub const FAMILY: &str = "Family";
    pub const FIRMWARE_REVISION: &str = "FirmwareRevision";
    pub const FOUND_NETWORKS: &str = "FoundNetworks";
    pub const HARDWARE_REVISION: &str = "HardwareRevision";
    pub const HOME_PROVIDER: &str = "HomeProvider";
    pub const EID: &str = "EID";
    pub const ICCID: &str = "ICCID";
    pub const IMEI: &str = "IMEI";
    pub const IMSI: &str = "IMSI";
    pub const LAST_CONNECTED_ATTACH_APN_PROPERTY: &str = "LastConnectedAttachApnProperty";
    pub const LAST_CONNECTED_DEFAULT_APN_PROPERTY: &str = "LastConnectedDefaultApnProperty";
    pub const LAST_GOOD_APN: &str = "LastGoodAPN";
    pub const MANUFACTURER: &str = "Manufacturer";
    pub const MDN: &str = "MDN";
    pub const MEID: &str = "MEID";
    pub const MIN: &str = "MIN";
    pub const MODEL_ID: &str = "ModelID";
    pub const NETWORK_TECHNOLOGY: &str = "NetworkTechnology";
    pub const PAYMENT_PORTAL: &str = "PaymentPortal";
    pub const ROAMING_HOME: &str = "Home";
    pub const ROAMING_REQUIRED: &str = "Required";
    pub const ROAMING_ROAMING: &str = "Roaming";
    pub const ROAMING_STATE: &str = "RoamingState";
    pub const SCANNING: &str = "Scanning";
    pub const SERVING_OPERATOR: &str = "ServingOperator";
    pub const SIGNAL_STRENGTH: &str = "SignalStrength";
    pub const SIM_LOCK_STATUS: &str = "SIMLockStatus";
    pub const SIM_PRESENT: &str = "SIMPresent";
    pub const SMDP_ADDRESS: &str = "SMDPAddress";
    pub const SMDS_ADDRESS: &str = "SMDSAddress";
    pub const SUPPORT_NETWORK_SCAN: &str = "SupportNetworkScan";
    pub const TECHNOLOGY_CDMA1XRTT: &str = "CDMA1XRTT";
    pub const TECHNOLOGY_EDGE: &str = "EDGE";
    pub const TECHNOLOGY_EVDO: &str = "EVDO";
    pub const TECHNOLOGY_GPRS: &str = "GPRS";
    pub const TECHNOLOGY_GSM: &str = "GSM";
    pub const TECHNOLOGY_HSPA: &str = "HSPA";
    pub const TECHNOLOGY_HSPA_PLUS: &str = "HSPAPlus";
    pub const TECHNOLOGY_LTE: &str = "LTE";
    pub const TECHNOLOGY_LTE_ADVANCED: &str = "LTEAdvanced";
    pub const TECHNOLOGY_UMTS: &str = "UMTS";
    pub const TECHNOLOGY5G_NR: &str = "5GNR";
    pub const TEXT_MESSAGES_ALLOW: &str = "Allow";
    pub const TEXT_MESSAGES_SUPPRESS: &str = "Suppress";
    pub const TEXT_MESSAGES_UNSET: &str = "Unset";
}

pub mod cellular_provider {
    pub const CODE: &str = "Code";
    pub const COUNTRY: &str = "Country";
    pub const NAME: &str = "Name";
}

pub mod cellular_apn {
    pub const ACCESS_POINT_NAME: &str = "AccessPointName";
    pub const NAME: &str = "Name";
    pub const USERNAME: &str = "Username";
    pub const PASSWORD: &str = "Password";
    pub const AUTHENTICATION: &str = "Authentication";
    pub const LOCALIZED_NAME: &str = "LocalizedName";
    pub const LANGUAGE: &str = "Language";
    pub const ATTACH: &str = "Attach";
    pub const ID: &str = "Id";
    pub const STATE: &str = "State";
    pub const STATE_ENABLED: &str = "Enabled";
    pub const STATE_DISABLED: &str = "Disabled";
    pub const AUTHENTICATION_AUTOMATIC: &str = "";
    pub const AUTHENTICATION_PAP: &str = "PAP";
    pub const AUTHENTICATION_CHAP: &str = "CHAP";
    pub const IP_TYPE: &str = "IpType";
    pub const IP_TYPE_AUTOMATIC: &str = "";
    pub const IP_TYPE_IPV4: &str = "IPv4";
    pub const IP_TYPE_IPV6: &str = "IPv6";
    pub const IP_TYPE_IPV4_IPV6: &str = "IPv4orIPv6";
    pub const APN_TYPES: &str = "ApnTypes";
    pub const APN_TYPE_DEFAULT: &str = "Default";
    pub const APN_TYPE_ATTACH: &str = "Attach";
    pub const APN_TYPE_TETHER: &str = "Tether";
    pub const SOURCE: &str = "Source";
    pub const SOURCE_UI: &str = "Ui";
    pub const SOURCE_ADMIN: &str = "Admin";
    pub const SOURCE_MODB: &str = "Modb";
    pub const SOURCE_MODEM: &str = "Modem";
}

pub mod cellular_found_network {
    pub const STATUS: &str = "Status";
    pub const NETWORK_ID: &str = "NetworkId";
    pub const SHORT_NAME: &str = "ShortName";
    pub const LONG_NAME: &str = "LongName";
    pub const TECHNOLOGY: &str = "Technology";
}

pub mod cellular_payment_portal {
    pub const METHOD: &str = "Method";
    pub const POST_DATA: &str = "PostData";
    pub const URL: &str = "Url";
}

pub mod sim_lock_status {
    pub const LOCK_ENABLED: &str = "LockEnabled";
    pub const LOCK_TYPE: &str = "LockType";
    pub const RETRIES_LEFT: &str = "RetriesLeft";
}

pub mod connection_state {
    pub const CONNECTED: &str = "Connected";
    pub const CONNECTING: &str = "Connecting";
    pub const NOT_CONNECTED: &str = "NotConnected";
}

pub mod ipconfig {
    pub const GATEWAY: &str = "Gateway";
    pub const IP_ADDRESS: &str = "IPAddress";
    pub const I_PV4: &str = "IPv4";
    pub const I_PV6: &str = "IPv6";
    pub const NAME_SERVERS: &str = "NameServers";
    pub const ROUTING_PREFIX: &str = "RoutingPrefix";
    pub const SEARCH_DOMAINS: &str = "SearchDomains";
    pub const INCLUDED_ROUTES: &str = "IncludedRoutes";
    pub const EXCLUDED_ROUTES: &str = "ExcludedRoutes";
    pub const TYPE: &str = "Type";
    pub const WEB_PROXY_AUTO_DISCOVERY_URL: &str = "WebProxyAutoDiscoveryUrl";
    pub const MTU: &str = "MTU";
}

pub mod ethernet {
    pub const AUTHENTICATION: &str = "Authentication";
    pub const AUTHENTICATION_NONE: &str = "None";
    pub const EAP: &str = "EAP";
    pub const _8021X: &str = "8021X";
}

pub mod tether {
    pub const BATTERY_PERCENTAGE: &str = "BatteryPercentage";
    pub const CARRIER: &str = "Carrier";
    pub const HAS_CONNECTED_TO_HOST: &str = "HasConnectedToHost";
    pub const SIGNAL_STRENGTH: &str = "SignalStrength";
}

pub mod wifi {
    pub const ALLOW_GATEWAY_ARP_POLLING: &str = "AllowGatewayARPPolling";
    pub const AUTO_CONNECT: &str = "AutoConnect";
    pub const BSSID: &str = "BSSID";
    pub const BSSID_ALLOWLIST: &str = "BSSIDAllowlist";
    pub const BSSID_REQUESTED: &str = "BSSIDRequested";
    pub const EAP: &str = "EAP";
    pub const FREQUENCY: &str = "Frequency";
    pub const FREQUENCY_LIST: &str = "FrequencyList";
    pub const HEX_SSID: &str = "HexSSID";
    pub const HIDDEN_SSID: &str = "HiddenSSID";
    pub const PASSPHRASE: &str = "Passphrase";
    pub const SSID: &str = "SSID";
    pub const SECURITY: &str = "Security";
    pub const SECURITY_NONE: &str = "None";
    pub const SIGNAL_STRENGTH: &str = "SignalStrength";
    pub const SIGNAL_STRENGTH_RSSI: &str = "SignalStrengthRssi";
    pub const WEP_PSK: &str = "WEP-PSK";
    pub const WEP_8021X: &str = "WEP-8021X";
    pub const WPA_PSK: &str = "WPA-PSK";
    pub const WPA2_PSK: &str = "WPA2-PSK";
    pub const WPA_EAP: &str = "WPA-EAP";
    pub const PASSPOINT_ID: &str = "PasspointId";
    pub const PASSPOINT_MATCH_TYPE: &str = "PasspointMatchType";
}

// Deprecated, properties exist for ignoring old ONC config entries.
pub mod wimax_deprecated {
    pub const AUTO_CONNECT: &str = "AutoConnect";
    pub const EAP: &str = "EAP";
}

pub mod client_cert {
    pub const CLIENT_CERT_PROVISIONING_PROFILE_ID: &str = "ClientCertProvisioningProfileId";
    pub const CLIENT_CERT_PATTERN: &str = "ClientCertPattern";
    pub const CLIENT_CERT_PKCS11_ID: &str = "ClientCertPKCS11Id";
    pub const CLIENT_CERT_REF: &str = "ClientCertRef";
    pub const CLIENT_CERT_TYPE: &str = "ClientCertType";
    pub const CLIENT_CERT_TYPE_NONE: &str = "None";
    pub const COMMON_NAME: &str = "CommonName";
    pub const EMAIL_ADDRESS: &str = "EmailAddress";
    pub const ENROLLMENT_URI: &str = "EnrollmentURI";
    pub const ISSUER_CA_REF: &str = "IssuerCARef";
    pub const ISSUER_CAPE_MS: &str = "IssuerCAPEMs";
    pub const ISSUER: &str = "Issuer";
    pub const LOCALITY: &str = "Locality";
    pub const ORGANIZATION: &str = "Organization";
    pub const ORGANIZATIONAL_UNIT: &str = "OrganizationalUnit";
    pub const PATTERN: &str = "Pattern";
    pub const PROVISIONING_PROFILE_ID: &str = "ProvisioningProfileId";
    pub const PKCS11_ID: &str = "PKCS11Id";
    pub const REF: &str = "Ref";
    pub const SUBJECT: &str = "Subject";
}

pub mod certificate {
    pub const AUTHORITY: &str = "Authority";
    pub const CLIENT: &str = "Client";
    pub const GUID: &str = "GUID";
    pub const PKCS12: &str = "PKCS12";
    pub const SCOPE: &str = "Scope";
    pub const SERVER: &str = "Server";
    pub const TRUST_BITS: &str = "TrustBits";
    pub const TYPE: &str = "Type";
    pub const WEB: &str = "Web";
    pub const X509: &str = "X509";
}

pub mod scope {
    pub const DEFAULT: &str = "Default";
    pub const EXTENSION: &str = "Extension";
    pub const ID: &str = "Id";
    pub const TYPE: &str = "Type";
}

pub mod encrypted {
    pub const AES256: &str = "AES256";
    pub const CIPHER: &str = "Cipher";
    pub const CIPHERTEXT: &str = "Ciphertext";
    pub const HMAC_METHOD: &str = "HMACMethod";
    pub const HMAC: &str = "HMAC";
    pub const IV: &str = "IV";
    pub const ITERATIONS: &str = "Iterations";
    pub const PBKDF2: &str = "PBKDF2";
    pub const SHA1: &str = "SHA1";
    pub const SALT: &str = "Salt";
    pub const STRETCH: &str = "Stretch";
}

pub mod eap {
    pub const ANONYMOUS_IDENTITY: &str = "AnonymousIdentity";
    pub const AUTOMATIC: &str = "Automatic";
    pub const CHAP: &str = "CHAP";
    pub const DOMAIN_SUFFIX_MATCH: &str = "DomainSuffixMatch";
    pub const EAP_AKA: &str = "EAP-AKA";
    pub const EAP_FAST: &str = "EAP-FAST";
    pub const EAP_SIM: &str = "EAP-SIM";
    pub const EAP_TLS: &str = "EAP-TLS";
    pub const EAP_TTLS: &str = "EAP-TTLS";
    pub const GTC: &str = "GTC";
    pub const IDENTITY: &str = "Identity";
    pub const INNER: &str = "Inner";
    pub const LEAP: &str = "LEAP";
    pub const MD5: &str = "MD5";
    pub const MSCHAP: &str = "MSCHAP";
    pub const MSCHA_PV2: &str = "MSCHAPv2";
    pub const OUTER: &str = "Outer";
    pub const PAP: &str = "PAP";
    pub const PEAP: &str = "PEAP";
    pub const PASSWORD: &str = "Password";
    pub const SAVE_CREDENTIALS: &str = "SaveCredentials";
    pub const SERVER_CAPE_MS: &str = "ServerCAPEMs";
    pub const SERVER_CA_REF: &str = "ServerCARef";
    pub const SERVER_CA_REFS: &str = "ServerCARefs";
    pub const SUBJECT_MATCH: &str = "SubjectMatch";
    pub const SUBJECT_ALTERNATIVE_NAME_MATCH: &str = "SubjectAlternativeNameMatch";
    pub const TLS_VERSION_MAX: &str = "TLSVersionMax";
    pub const USE_SYSTEM_C_AS: &str = "UseSystemCAs";
    pub const USE_PROACTIVE_KEY_CACHING: &str = "UseProactiveKeyCaching";
}

pub mod eap_subject_alternative_name_match {
    pub const TYPE: &str = "Type";
    pub const VALUE: &str = "Value";
    pub const EMAIL: &str = "EMAIL";
    pub const DNS: &str = "DNS";
    pub const URI: &str = "URI";
}

pub mod vpn {
    pub const ARC_VPN: &str = "ARCVPN";
    pub const AUTO_CONNECT: &str = "AutoConnect";
    pub const HOST: &str = "Host";
    pub const I_PSEC: &str = "IPsec";
    pub const L2_TP: &str = "L2TP";
    pub const OPEN_VPN: &str = "OpenVPN";
    pub const PASSWORD: &str = "Password";
    pub const SAVE_CREDENTIALS: &str = "SaveCredentials";
    pub const THIRD_PARTY_VPN: &str = "ThirdPartyVPN";
    pub const TYPE_L2_TP_I_PSEC: &str = "L2TP-IPsec";
    pub const TYPE: &str = "Type";
    pub const USERNAME: &str = "Username";
    pub const WIRE_GUARD: &str = "WireGuard";
}

pub mod ipsec {
    pub const AUTHENTICATION_TYPE: &str = "AuthenticationType";
    pub const CERT: &str = "Cert";
    pub const EAP: &str = "EAP";
    pub const GROUP: &str = "Group";
    pub const IKE_VERSION: &str = "IKEVersion";
    pub const LOCAL_IDENTITY: &str = "LocalIdentity";
    pub const PSK: &str = "PSK";
    pub const REMOTE_IDENTITY: &str = "RemoteIdentity";
    pub const SERVER_CAPE_MS: &str = "ServerCAPEMs";
    pub const SERVER_CA_REF: &str = "ServerCARef";
    pub const SERVER_CA_REFS: &str = "ServerCARefs";
    pub const XAUTH: &str = "XAUTH";
}

pub mod l2tp {
    pub const LCP_ECHO_DISABLED: &str = "LcpEchoDisabled";
    pub const PASSWORD: &str = "Password";
    pub const SAVE_CREDENTIALS: &str = "SaveCredentials";
    pub const USERNAME: &str = "Username";
}

pub mod openvpn {
    pub const AUTH_NO_CACHE: &str = "AuthNoCache";
    pub const AUTH_RETRY: &str = "AuthRetry";
    pub const AUTH: &str = "Auth";
    pub const CIPHER: &str = "Cipher";
    pub const COMP_LZO: &str = "CompLZO";
    pub const COMP_NO_ADAPT: &str = "CompNoAdapt";
    pub const COMPRESSION_ALGORITHM: &str = "CompressionAlgorithm";
    pub const EXTRA_HOSTS: &str = "ExtraHosts";
    pub const IGNORE_DEFAULT_ROUTE: &str = "IgnoreDefaultRoute";
    pub const INTERACT: &str = "interact";
    pub const KEY_DIRECTION: &str = "KeyDirection";
    pub const NO_INTERACT: &str = "nointeract";
    pub const NONE: &str = "none";
    pub const NS_CERT_TYPE: &str = "NsCertType";
    pub const OTP: &str = "OTP";
    pub const PASSWORD: &str = "Password";
    pub const PORT: &str = "Port";
    pub const PROTO: &str = "Proto";
    pub const PUSH_PEER_INFO: &str = "PushPeerInfo";
    pub const REMOTE_CERT_EKU: &str = "RemoteCertEKU";
    pub const REMOTE_CERT_KU: &str = "RemoteCertKU";
    pub const REMOTE_CERT_TLS: &str = "RemoteCertTLS";
    pub const RENEG_SEC: &str = "RenegSec";
    pub const SERVER_CAPE_MS: &str = "ServerCAPEMs";
    pub const SERVER_CA_REF: &str = "ServerCARef";
    pub const SERVER_CA_REFS: &str = "ServerCARefs";
    pub const SERVER_CERT_PEM: &str = "ServerCertPEM";
    pub const SERVER_CERT_REF: &str = "ServerCertRef";
    pub const SERVER_POLL_TIMEOUT: &str = "ServerPollTimeout";
    pub const SERVER: &str = "server";
    pub const SHAPER: &str = "Shaper";
    pub const STATIC_CHALLENGE: &str = "StaticChallenge";
    pub const TLS_AUTH_CONTENTS: &str = "TLSAuthContents";
    pub const TLS_REMOTE: &str = "TLSRemote";
    pub const TLS_VERSION_MIN: &str = "TLSVersionMin";
    pub const USER_AUTHENTICATION_TYPE: &str = "UserAuthenticationType";
    pub const VERB: &str = "Verb";
    pub const VERIFY_HASH: &str = "VerifyHash";
    pub const VERIFY_X509: &str = "VerifyX509";
}

pub mod wireguard {
    pub const ALLOWED_I_PS: &str = "AllowedIPs";
    pub const ENDPOINT: &str = "Endpoint";
    pub const IP_ADDRESSES: &str = "IPAddresses";
    pub const PEERS: &str = "Peers";
    pub const PERSISTENT_KEEPALIVE: &str = "PersistentKeepalive";
    pub const PRESHARED_KEY: &str = "PresharedKey";
    pub const PRIVATE_KEY: &str = "PrivateKey";
    pub const PUBLIC_KEY: &str = "PublicKey";
}

pub mod openvpn_compression_algorithm {
    pub const FRAMING_ONLY: &str = "FramingOnly";
    pub const LZ4: &str = "LZ4";
    pub const LZ4_V2: &str = "LZ4-V2";
    pub const LZO: &str = "LZO";
    pub const NONE: &str = "None";
}

pub mod openvpn_user_auth_type {
    pub const NONE: &str = "None";
    pub const OTP: &str = "OTP";
    pub const PASSWORD: &str = "Password";
    pub const PASSWORD_AND_OTP: &str = "PasswordAndOTP";
}

pub mod third_party_vpn {
    pub const EXTENSION_ID: &str = "ExtensionID";
    pub const PROVIDER_NAME: &str = "ProviderName";
}

pub mod arc_vpn {
    // Deprecated. Property left here for ONC backward compatibility. See
    // b/185202698 for details.
    pub const TUNNEL_CHROME: &str = "TunnelChrome";
}

pub mod verify_x509 {
    pub const NAME: &str = "Name";
    pub const TYPE: &str = "Type";

    pub mod types {
        pub const NAME: &str = "name";
        pub const NAME_PREFIX: &str = "name-prefix";
        pub const SUBJECT: &str = "subject";
    }
}

pub mod substitutes {
    pub const LOGIN_EMAIL: &str = "LOGIN_EMAIL";
    pub const LOGIN_ID: &str = "LOGIN_ID";
    pub const CERT_SAN_EMAIL: &str = "CERT_SAN_EMAIL";
    pub const CERT_SANUPN: &str = "CERT_SAN_UPN";
    pub const CERT_SUBJECT_COMMON_NAME: &str = "CERT_SUBJECT_COMMON_NAME";
    pub const DEVICE_SERIAL_NUMBER: &str = "DEVICE_SERIAL_NUMBER";
    pub const DEVICE_ASSET_ID: &str = "DEVICE_ASSET_ID";
    // The password placeholder is defined as ${PASSWORD} because it's compared
    // verbatim against the policy-specified password field, and if it matches,
    // another bool (|shill::kEapUseLoginPasswordProperty|) is set, which makes
    // shill replace the whole password field.
    // The other placeholders above on the other hand are replaced using
    // VariableExpander.
    pub const PASSWORD_PLACEHOLDER_VERBATIM: &str = "${PASSWORD}";
}

pub mod proxy {
    pub const DIRECT: &str = "Direct";
    pub const EXCLUDE_DOMAINS: &str = "ExcludeDomains";
    pub const FTP: &str = "FTPProxy";
    pub const HOST: &str = "Host";
    pub const HTTP: &str = "HTTPProxy";
    pub const HTTPS: &str = "SecureHTTPProxy";
    pub const MANUAL: &str = "Manual";
    pub const PAC: &str = "PAC";
    pub const PORT: &str = "Port";
    pub const SOCKS: &str = "SOCKS";
    pub const TYPE: &str = "Type";
    pub const WPAD: &str = "WPAD";
}

pub mod global_network_config {
    pub const ALLOW_APN_MODIFICATION: &str = "AllowAPNModification";
    pub const ALLOW_CELLULAR_SIM_LOCK: &str = "AllowCellularSimLock";
    pub const ALLOW_CELLULAR_HOTSPOT: &str = "AllowCellularHotspot";
    pub const ALLOW_ONLY_POLICY_CELLULAR_NETWORKS: &str = "AllowOnlyPolicyCellularNetworks";
    pub const ALLOW_ONLY_POLICY_NETWORKS_TO_AUTOCONNECT: &str =
        "AllowOnlyPolicyNetworksToAutoconnect";
    // AllowOnlyPolicyNetworksToConnect and
    // AllowOnlyPolicyNetworksToConnectIfAvailable field are currently only applied
    // to WiFi networks. See crbug.com/1234561: fix this when the ONC field is
    // updated.
    pub const ALLOW_ONLY_POLICY_WI_FI_TO_CONNECT: &str = "AllowOnlyPolicyNetworksToConnect";
    pub const ALLOW_ONLY_POLICY_WI_FI_TO_CONNECT_IF_AVAILABLE: &str =
        "AllowOnlyPolicyNetworksToConnectIfAvailable";
    pub const ALLOW_TEXT_MESSAGES: &str = "AllowTextMessages";
    // Deprecated
    pub const BLACKLISTED_HEX_SSIDS: &str = "BlacklistedHexSSIDs";
    pub const BLOCKED_HEX_SSIDS: &str = "BlockedHexSSIDs";
    pub const DISABLE_NETWORK_TYPES: &str = "DisableNetworkTypes";
    pub const RECOMMENDED_VALUES_ARE_EPHEMERAL: &str = "RecommendedValuesAreEphemeral";
    pub const PSIM_ADMIN_ASSIGNED_APN_IDS: &str = "PSIMAdminAssignedAPNIds";
    pub const PSIM_ADMIN_ASSIGNED_APNS: &str = "PSIMAdminAssignedAPNs";
    pub const USER_CREATED_NETWORK_CONFIGURATIONS_ARE_EPHEMERAL: &str =
        "UserCreatedNetworkConfigurationsAreEphemeral";
    pub const DISCONNECT_WI_FI_ON_ETHERNET: &str = "DisconnectWiFiOnEthernet";
    pub const DISCONNECT_WI_FI_ON_ETHERNET_WHEN_CONNECTED: &str = "WhenConnected";
    pub const DISCONNECT_WI_FI_ON_ETHERNET_WHEN_ONLINE: &str = "WhenOnline";
}

pub mod device_state {
    pub const UNINITIALIZED: &str = "Uninitialized";
    pub const DISABLED: &str = "Disabled";
    pub const ENABLING: &str = "Enabling";
    pub const ENABLED: &str = "Enabled";
}
