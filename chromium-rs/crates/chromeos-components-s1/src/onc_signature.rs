// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Signatures of ONC objects, from `chromeos/components/onc/onc_signature.h`
//! and `onc_signature.cc`.
//!
//! A signature says which ONC fields an object may have, what type each field
//! has, and what the default value of a field is. The C++ signatures are
//! static tables that refer to each other. The Rust ones are `static` items
//! that refer to each other by reference, so `std::ptr::eq` on two signatures
//! means the same thing as `&a == &b` in C++.

use chromium_base::value::Value;
use components_viz_s1::onc_constants as onc;

/// `base::Value::Type`, without the binary and none types. The `base::Value`
/// of this crate has no type tag of its own, so signatures keep this one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    Boolean,
    Integer,
    Double,
    String,
    List,
    Dict,
}

/// Generates a default value for a field. This is a function and not a static
/// `Value`, because a `Value` with a heap allocation cannot be static.
pub type DefaultValueSetterFunc = fn() -> Value;

/// The signature of one field of a dictionary.
#[derive(Clone, Copy, Debug)]
pub struct OncFieldSignature {
    pub onc_field_name: &'static str,
    pub value_signature: &'static OncValueSignature,
    /// If this is set, it is called if the field has no value after the
    /// shill-to-ONC translation, and the returned value is assigned to the
    /// field.
    pub default_value_setter: Option<DefaultValueSetterFunc>,
}

/// The signature of an ONC value: a dictionary, a list or a scalar.
#[derive(Clone, Copy, Debug)]
pub struct OncValueSignature {
    pub onc_type: ValueType,
    /// The fields of a dictionary. Empty for other types.
    pub fields: &'static [OncFieldSignature],
    /// The signature of each entry of a list.
    pub onc_array_entry_signature: Option<&'static OncValueSignature>,
    /// A signature whose fields are also fields of this one.
    pub base_signature: Option<&'static OncValueSignature>,
}

/// Returns the field signature of `onc_field_name` in `signature`, or in its
/// base signature. Returns `None` if there is no such field.
pub fn get_field_signature(
    signature: &OncValueSignature,
    onc_field_name: &str,
) -> Option<&'static OncFieldSignature> {
    if let Some(field) = signature
        .fields
        .iter()
        .find(|field| field.onc_field_name == onc_field_name)
    {
        return Some(field);
    }
    match signature.base_signature {
        Some(base) => get_field_signature(base, onc_field_name),
        None => None,
    }
}

/// Returns true if the field is a credential, such as a password. Only some
/// fields of some signatures are credentials.
pub fn field_is_credential(signature: &OncValueSignature, onc_field_name: &str) -> bool {
    CREDENTIALS.iter().any(|entry| {
        std::ptr::eq(signature, entry.value_signature) && onc_field_name == entry.field_name
    })
}

const fn field(
    onc_field_name: &'static str,
    value_signature: &'static OncValueSignature,
) -> OncFieldSignature {
    OncFieldSignature {
        onc_field_name,
        value_signature,
        default_value_setter: None,
    }
}

const fn field_with_default(
    onc_field_name: &'static str,
    value_signature: &'static OncValueSignature,
    default_value_setter: DefaultValueSetterFunc,
) -> OncFieldSignature {
    OncFieldSignature {
        onc_field_name,
        value_signature,
        default_value_setter: Some(default_value_setter),
    }
}

fn default_ip_config_type_ipv4() -> Value {
    Value::from(onc::ipconfig::I_PV4)
}

fn default_ip_address_config_type_dhcp() -> Value {
    Value::from(onc::network_config::IP_CONFIG_TYPE_DHCP)
}

fn default_true() -> Value {
    Value::Bool(true)
}

static BOOL_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::Boolean,
    fields: &[],
    onc_array_entry_signature: None,
    base_signature: None,
};
static STRING_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::String,
    fields: &[],
    onc_array_entry_signature: None,
    base_signature: None,
};
static INTEGER_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::Integer,
    fields: &[],
    onc_array_entry_signature: None,
    base_signature: None,
};
static DOUBLE_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::Double,
    fields: &[],
    onc_array_entry_signature: None,
    base_signature: None,
};
static STRING_LIST_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::List,
    fields: &[],
    onc_array_entry_signature: Some(&STRING_SIGNATURE),
    base_signature: None,
};
static INTEGER_LIST_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::List,
    fields: &[],
    onc_array_entry_signature: Some(&INTEGER_SIGNATURE),
    base_signature: None,
};
static IP_CONFIG_LIST_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::List,
    fields: &[],
    onc_array_entry_signature: Some(&IP_CONFIG_SIGNATURE),
    base_signature: None,
};
static CELLULAR_APN_LIST_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::List,
    fields: &[],
    onc_array_entry_signature: Some(&CELLULAR_APN_SIGNATURE),
    base_signature: None,
};
static CELLULAR_FOUND_NETWORK_LIST_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::List,
    fields: &[],
    onc_array_entry_signature: Some(&CELLULAR_FOUND_NETWORK_SIGNATURE),
    base_signature: None,
};
pub static EAP_SUBJECT_ALTERNATIVE_NAME_MATCH_LIST_SIGNATURE: OncValueSignature =
    OncValueSignature {
        onc_type: ValueType::List,
        fields: &[],
        onc_array_entry_signature: Some(&EAP_SUBJECT_ALTERNATIVE_NAME_MATCH_SIGNATURE),
        base_signature: None,
    };

static ISSUER_SUBJECT_PATTERN_FIELDS: &[OncFieldSignature] = &[
    field(onc::client_cert::COMMON_NAME, &STRING_SIGNATURE),
    field(onc::client_cert::LOCALITY, &STRING_SIGNATURE),
    field(onc::client_cert::ORGANIZATION, &STRING_SIGNATURE),
    field(onc::client_cert::ORGANIZATIONAL_UNIT, &STRING_SIGNATURE),
];

static CERTIFICATE_PATTERN_FIELDS: &[OncFieldSignature] = &[
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    field(onc::client_cert::ENROLLMENT_URI, &STRING_LIST_SIGNATURE),
    field(onc::client_cert::ISSUER, &ISSUER_SUBJECT_PATTERN_SIGNATURE),
    field(onc::client_cert::ISSUER_CA_REF, &STRING_LIST_SIGNATURE),
    // Used internally. Not officially supported.
    field(onc::client_cert::ISSUER_CAPE_MS, &STRING_LIST_SIGNATURE),
    field(onc::client_cert::SUBJECT, &ISSUER_SUBJECT_PATTERN_SIGNATURE),
];

static EAP_FIELDS: &[OncFieldSignature] = &[
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    field(onc::eap::ANONYMOUS_IDENTITY, &STRING_SIGNATURE),
    field(onc::client_cert::CLIENT_CERT_PKCS11_ID, &STRING_SIGNATURE),
    field(
        onc::client_cert::CLIENT_CERT_PATTERN,
        &CERTIFICATE_PATTERN_SIGNATURE,
    ),
    field(
        onc::client_cert::CLIENT_CERT_PROVISIONING_PROFILE_ID,
        &STRING_SIGNATURE,
    ),
    field(onc::client_cert::CLIENT_CERT_REF, &STRING_SIGNATURE),
    field(onc::client_cert::CLIENT_CERT_TYPE, &STRING_SIGNATURE),
    field(onc::eap::DOMAIN_SUFFIX_MATCH, &STRING_LIST_SIGNATURE),
    field(onc::eap::IDENTITY, &STRING_SIGNATURE),
    field(onc::eap::INNER, &STRING_SIGNATURE),
    field(onc::eap::OUTER, &STRING_SIGNATURE),
    field(onc::eap::PASSWORD, &STRING_SIGNATURE),
    field(onc::eap::SAVE_CREDENTIALS, &BOOL_SIGNATURE),
    // Used internally. Not officially supported.
    field(onc::eap::SERVER_CAPE_MS, &STRING_LIST_SIGNATURE),
    // Deprecated.
    field(onc::eap::SERVER_CA_REF, &STRING_SIGNATURE),
    field(onc::eap::SERVER_CA_REFS, &STRING_LIST_SIGNATURE),
    field(onc::eap::SUBJECT_MATCH, &STRING_SIGNATURE),
    field(
        onc::eap::SUBJECT_ALTERNATIVE_NAME_MATCH,
        &EAP_SUBJECT_ALTERNATIVE_NAME_MATCH_LIST_SIGNATURE,
    ),
    field(onc::eap::TLS_VERSION_MAX, &STRING_SIGNATURE),
    field(onc::eap::USE_PROACTIVE_KEY_CACHING, &BOOL_SIGNATURE),
    field(crate::onc_extra::eap::USE_SYSTEM_CAS, &BOOL_SIGNATURE),
];

static IPSEC_FIELDS: &[OncFieldSignature] = &[
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    field(onc::ipsec::AUTHENTICATION_TYPE, &STRING_SIGNATURE),
    field(onc::client_cert::CLIENT_CERT_PKCS11_ID, &STRING_SIGNATURE),
    field(
        onc::client_cert::CLIENT_CERT_PATTERN,
        &CERTIFICATE_PATTERN_SIGNATURE,
    ),
    field(
        onc::client_cert::CLIENT_CERT_PROVISIONING_PROFILE_ID,
        &STRING_SIGNATURE,
    ),
    field(onc::client_cert::CLIENT_CERT_REF, &STRING_SIGNATURE),
    field(onc::client_cert::CLIENT_CERT_TYPE, &STRING_SIGNATURE),
    field(onc::ipsec::GROUP, &STRING_SIGNATURE),
    field(onc::ipsec::IKE_VERSION, &INTEGER_SIGNATURE),
    field(onc::ipsec::LOCAL_IDENTITY, &STRING_SIGNATURE),
    field(onc::ipsec::PSK, &STRING_SIGNATURE),
    field(onc::ipsec::REMOTE_IDENTITY, &STRING_SIGNATURE),
    field(onc::vpn::SAVE_CREDENTIALS, &BOOL_SIGNATURE),
    // Used internally. Not officially supported.
    field(onc::ipsec::SERVER_CAPE_MS, &STRING_LIST_SIGNATURE),
    field(onc::ipsec::SERVER_CA_REF, &STRING_SIGNATURE),
    field(onc::ipsec::SERVER_CA_REFS, &STRING_LIST_SIGNATURE),
    field(onc::ipsec::XAUTH, &XAUTH_SIGNATURE),
    field(onc::ipsec::EAP, &EAP_SIGNATURE),
];

static XAUTH_FIELDS: &[OncFieldSignature] = &[
    field(onc::vpn::PASSWORD, &STRING_SIGNATURE),
    field(onc::vpn::USERNAME, &STRING_SIGNATURE),
];

static L2TP_FIELDS: &[OncFieldSignature] = &[
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    field(onc::l2tp::PASSWORD, &STRING_SIGNATURE),
    field(onc::l2tp::SAVE_CREDENTIALS, &BOOL_SIGNATURE),
    field(onc::l2tp::USERNAME, &STRING_SIGNATURE),
    field(onc::l2tp::LCP_ECHO_DISABLED, &BOOL_SIGNATURE),
];

static OPENVPN_FIELDS: &[OncFieldSignature] = &[
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    field(onc::openvpn::AUTH, &STRING_SIGNATURE),
    field(onc::openvpn::AUTH_NO_CACHE, &BOOL_SIGNATURE),
    field(onc::openvpn::AUTH_RETRY, &STRING_SIGNATURE),
    field(onc::openvpn::CIPHER, &STRING_SIGNATURE),
    field(onc::client_cert::CLIENT_CERT_PKCS11_ID, &STRING_SIGNATURE),
    field(
        onc::client_cert::CLIENT_CERT_PATTERN,
        &CERTIFICATE_PATTERN_SIGNATURE,
    ),
    field(
        onc::client_cert::CLIENT_CERT_PROVISIONING_PROFILE_ID,
        &STRING_SIGNATURE,
    ),
    field(onc::client_cert::CLIENT_CERT_REF, &STRING_SIGNATURE),
    field(onc::client_cert::CLIENT_CERT_TYPE, &STRING_SIGNATURE),
    field(onc::openvpn::COMP_LZO, &STRING_SIGNATURE),
    field(onc::openvpn::COMP_NO_ADAPT, &BOOL_SIGNATURE),
    field(onc::openvpn::COMPRESSION_ALGORITHM, &STRING_SIGNATURE),
    field(onc::openvpn::EXTRA_HOSTS, &STRING_LIST_SIGNATURE),
    field(onc::openvpn::IGNORE_DEFAULT_ROUTE, &BOOL_SIGNATURE),
    field(onc::openvpn::KEY_DIRECTION, &STRING_SIGNATURE),
    field(onc::openvpn::NS_CERT_TYPE, &STRING_SIGNATURE),
    field(onc::openvpn::OTP, &STRING_SIGNATURE),
    field(onc::openvpn::PASSWORD, &STRING_SIGNATURE),
    field(onc::openvpn::PORT, &INTEGER_SIGNATURE),
    field(onc::openvpn::PROTO, &STRING_SIGNATURE),
    field(onc::openvpn::PUSH_PEER_INFO, &BOOL_SIGNATURE),
    field(onc::openvpn::REMOTE_CERT_EKU, &STRING_SIGNATURE),
    field(onc::openvpn::REMOTE_CERT_KU, &STRING_LIST_SIGNATURE),
    field(onc::openvpn::REMOTE_CERT_TLS, &STRING_SIGNATURE),
    field(onc::openvpn::RENEG_SEC, &INTEGER_SIGNATURE),
    field(onc::vpn::SAVE_CREDENTIALS, &BOOL_SIGNATURE),
    // Used internally. Not officially supported.
    field(onc::openvpn::SERVER_CAPE_MS, &STRING_LIST_SIGNATURE),
    field(onc::openvpn::SERVER_CA_REF, &STRING_SIGNATURE),
    field(onc::openvpn::SERVER_CA_REFS, &STRING_LIST_SIGNATURE),
    // Not supported, yet.
    field(onc::openvpn::SERVER_CERT_PEM, &STRING_SIGNATURE),
    field(onc::openvpn::SERVER_CERT_REF, &STRING_SIGNATURE),
    field(onc::openvpn::SERVER_POLL_TIMEOUT, &INTEGER_SIGNATURE),
    field(onc::openvpn::SHAPER, &INTEGER_SIGNATURE),
    field(onc::openvpn::STATIC_CHALLENGE, &STRING_SIGNATURE),
    field(onc::openvpn::TLS_AUTH_CONTENTS, &STRING_SIGNATURE),
    field(onc::openvpn::TLS_REMOTE, &STRING_SIGNATURE),
    field(onc::openvpn::TLS_VERSION_MIN, &STRING_SIGNATURE),
    field(onc::openvpn::USER_AUTHENTICATION_TYPE, &STRING_SIGNATURE),
    field(onc::vpn::USERNAME, &STRING_SIGNATURE),
    field(onc::openvpn::VERB, &STRING_SIGNATURE),
    field(onc::openvpn::VERIFY_HASH, &STRING_SIGNATURE),
    field(onc::openvpn::VERIFY_X509, &VERIFY_X509_SIGNATURE),
];

static WIREGUARD_FIELDS: &[OncFieldSignature] = &[
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    field(onc::wireguard::IP_ADDRESSES, &STRING_LIST_SIGNATURE),
    field(onc::wireguard::PRIVATE_KEY, &STRING_SIGNATURE),
    field(onc::wireguard::PUBLIC_KEY, &STRING_SIGNATURE),
    field(onc::wireguard::PEERS, &WIREGUARD_PEER_LIST_SIGNATURE),
];

static WIREGUARD_PEER_FIELDS: &[OncFieldSignature] = &[
    field(onc::wireguard::PUBLIC_KEY, &STRING_SIGNATURE),
    field(onc::wireguard::PRESHARED_KEY, &STRING_SIGNATURE),
    field(onc::wireguard::ALLOWED_I_PS, &STRING_SIGNATURE),
    field(onc::wireguard::ENDPOINT, &STRING_SIGNATURE),
    field(onc::wireguard::PERSISTENT_KEEPALIVE, &STRING_SIGNATURE),
];

static THIRD_PARTY_VPN_FIELDS: &[OncFieldSignature] = &[
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    field(onc::third_party_vpn::EXTENSION_ID, &STRING_SIGNATURE),
];

static ARC_VPN_FIELDS: &[OncFieldSignature] = &[
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    // Deprecated. Keeping the signature for ONC backward compatibility. See
    // b/185202698 for details.
    field(onc::arc_vpn::TUNNEL_CHROME, &STRING_SIGNATURE),
];

static VERIFY_X509_FIELDS: &[OncFieldSignature] = &[
    field(onc::verify_x509::NAME, &STRING_SIGNATURE),
    field(onc::verify_x509::TYPE, &STRING_SIGNATURE),
];

static VPN_FIELDS: &[OncFieldSignature] = &[
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    field(onc::vpn::AUTO_CONNECT, &BOOL_SIGNATURE),
    field(onc::vpn::HOST, &STRING_SIGNATURE),
    field(onc::vpn::I_PSEC, &IPSEC_SIGNATURE),
    field(onc::vpn::L2_TP, &L2TP_SIGNATURE),
    field(onc::vpn::OPEN_VPN, &OPENVPN_SIGNATURE),
    field(onc::vpn::WIRE_GUARD, &WIREGUARD_SIGNATURE),
    field(onc::vpn::THIRD_PARTY_VPN, &THIRD_PARTY_VPN_SIGNATURE),
    field(onc::vpn::ARC_VPN, &ARC_VPN_SIGNATURE),
    field(onc::vpn::TYPE, &STRING_SIGNATURE),
];

static ETHERNET_FIELDS: &[OncFieldSignature] = &[
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    field(onc::ethernet::AUTHENTICATION, &STRING_SIGNATURE),
    field(onc::ethernet::EAP, &EAP_SIGNATURE),
];

static TETHER_FIELDS: &[OncFieldSignature] = &[];

static TETHER_WITH_STATE_FIELDS: &[OncFieldSignature] = &[
    field(onc::tether::BATTERY_PERCENTAGE, &INTEGER_SIGNATURE),
    field(onc::tether::CARRIER, &STRING_SIGNATURE),
    field(onc::tether::HAS_CONNECTED_TO_HOST, &BOOL_SIGNATURE),
    field(onc::tether::SIGNAL_STRENGTH, &INTEGER_SIGNATURE),
];

static IPCONFIG_FIELDS: &[OncFieldSignature] = &[
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    field(onc::ipconfig::GATEWAY, &STRING_SIGNATURE),
    field(onc::ipconfig::IP_ADDRESS, &STRING_SIGNATURE),
    field(onc::ipconfig::NAME_SERVERS, &STRING_LIST_SIGNATURE),
    field(onc::ipconfig::ROUTING_PREFIX, &INTEGER_SIGNATURE),
    field(onc::ipconfig::SEARCH_DOMAINS, &STRING_LIST_SIGNATURE),
    field(onc::ipconfig::INCLUDED_ROUTES, &STRING_LIST_SIGNATURE),
    field(onc::ipconfig::EXCLUDED_ROUTES, &STRING_LIST_SIGNATURE),
    field_with_default(
        onc::ipconfig::TYPE,
        &STRING_SIGNATURE,
        default_ip_config_type_ipv4,
    ),
    field(
        onc::ipconfig::WEB_PROXY_AUTO_DISCOVERY_URL,
        &STRING_SIGNATURE,
    ),
    field(onc::ipconfig::MTU, &INTEGER_SIGNATURE),
];

static PROXY_LOCATION_FIELDS: &[OncFieldSignature] = &[
    field(onc::proxy::HOST, &STRING_SIGNATURE),
    field(onc::proxy::PORT, &INTEGER_SIGNATURE),
];

static PROXY_MANUAL_FIELDS: &[OncFieldSignature] = &[
    field(onc::proxy::FTP, &PROXY_LOCATION_SIGNATURE),
    field(onc::proxy::HTTP, &PROXY_LOCATION_SIGNATURE),
    field(onc::proxy::HTTPS, &PROXY_LOCATION_SIGNATURE),
    field(onc::proxy::SOCKS, &PROXY_LOCATION_SIGNATURE),
];

static PROXY_SETTINGS_FIELDS: &[OncFieldSignature] = &[
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    field(onc::proxy::EXCLUDE_DOMAINS, &STRING_LIST_SIGNATURE),
    field(onc::proxy::MANUAL, &PROXY_MANUAL_SIGNATURE),
    field(onc::proxy::PAC, &STRING_SIGNATURE),
    field(onc::proxy::TYPE, &STRING_SIGNATURE),
];

static WIFI_FIELDS: &[OncFieldSignature] = &[
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    field(onc::wifi::ALLOW_GATEWAY_ARP_POLLING, &BOOL_SIGNATURE),
    field(onc::wifi::AUTO_CONNECT, &BOOL_SIGNATURE),
    field(onc::wifi::BSSID_ALLOWLIST, &STRING_LIST_SIGNATURE),
    field(onc::wifi::BSSID_REQUESTED, &STRING_SIGNATURE),
    field(onc::wifi::EAP, &EAP_SIGNATURE),
    field(onc::wifi::HEX_SSID, &STRING_SIGNATURE),
    field(onc::wifi::HIDDEN_SSID, &BOOL_SIGNATURE),
    field(onc::wifi::PASSPHRASE, &STRING_SIGNATURE),
    field(onc::wifi::SSID, &STRING_SIGNATURE),
    field(onc::wifi::SECURITY, &STRING_SIGNATURE),
];

static WIFI_WITH_STATE_FIELDS: &[OncFieldSignature] = &[
    field(onc::wifi::BSSID, &STRING_SIGNATURE),
    field(onc::wifi::FREQUENCY, &INTEGER_SIGNATURE),
    field(onc::wifi::FREQUENCY_LIST, &INTEGER_LIST_SIGNATURE),
    field(onc::wifi::SIGNAL_STRENGTH, &INTEGER_SIGNATURE),
    field(onc::wifi::SIGNAL_STRENGTH_RSSI, &INTEGER_SIGNATURE),
    field(onc::wifi::PASSPOINT_ID, &STRING_SIGNATURE),
    field(onc::wifi::PASSPOINT_MATCH_TYPE, &STRING_SIGNATURE),
];

static CELLULAR_PAYMENT_PORTAL_FIELDS: &[OncFieldSignature] = &[
    field(onc::cellular_payment_portal::METHOD, &STRING_SIGNATURE),
    field(onc::cellular_payment_portal::POST_DATA, &STRING_SIGNATURE),
    field(onc::cellular_payment_portal::URL, &STRING_SIGNATURE),
];

static CELLULAR_PROVIDER_FIELDS: &[OncFieldSignature] = &[
    field(onc::cellular_provider::CODE, &STRING_SIGNATURE),
    field(onc::cellular_provider::COUNTRY, &STRING_SIGNATURE),
    field(onc::cellular_provider::NAME, &STRING_SIGNATURE),
];

static CELLULAR_APN_FIELDS: &[OncFieldSignature] = &[
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    field(onc::cellular_apn::ACCESS_POINT_NAME, &STRING_SIGNATURE),
    field(onc::cellular_apn::NAME, &STRING_SIGNATURE),
    field(onc::cellular_apn::USERNAME, &STRING_SIGNATURE),
    field(onc::cellular_apn::PASSWORD, &STRING_SIGNATURE),
    field(onc::cellular_apn::AUTHENTICATION, &STRING_SIGNATURE),
    field(onc::cellular_apn::LOCALIZED_NAME, &STRING_SIGNATURE),
    field(onc::cellular_apn::LANGUAGE, &STRING_SIGNATURE),
    field(onc::cellular_apn::ATTACH, &STRING_SIGNATURE),
    field(onc::cellular_apn::ID, &STRING_SIGNATURE),
    field(onc::cellular_apn::STATE, &STRING_SIGNATURE),
    field(onc::cellular_apn::IP_TYPE, &STRING_SIGNATURE),
    field(onc::cellular_apn::APN_TYPES, &STRING_LIST_SIGNATURE),
];

static CELLULAR_FOUND_NETWORK_FIELDS: &[OncFieldSignature] = &[
    field(onc::cellular_found_network::STATUS, &STRING_SIGNATURE),
    field(onc::cellular_found_network::NETWORK_ID, &STRING_SIGNATURE),
    field(onc::cellular_found_network::SHORT_NAME, &STRING_SIGNATURE),
    field(onc::cellular_found_network::LONG_NAME, &STRING_SIGNATURE),
    field(onc::cellular_found_network::TECHNOLOGY, &STRING_SIGNATURE),
];

static SIM_LOCK_STATUS_FIELDS: &[OncFieldSignature] = &[
    field(onc::sim_lock_status::LOCK_ENABLED, &BOOL_SIGNATURE),
    field(onc::sim_lock_status::LOCK_TYPE, &STRING_SIGNATURE),
    field(onc::sim_lock_status::RETRIES_LEFT, &INTEGER_SIGNATURE),
];

static CELLULAR_FIELDS: &[OncFieldSignature] = &[
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    field(onc::cellular::ALLOW_ROAMING, &BOOL_SIGNATURE),
    field(onc::cellular::APN, &CELLULAR_APN_SIGNATURE),
    field(onc::cellular::APN_LIST, &CELLULAR_APN_LIST_SIGNATURE),
    field(
        onc::cellular::ADMIN_ASSIGNED_APN_IDS,
        &STRING_LIST_SIGNATURE,
    ),
    field(onc::cellular::AUTO_CONNECT, &BOOL_SIGNATURE),
    field(onc::cellular::CUSTOM_APN_LIST, &CELLULAR_APN_LIST_SIGNATURE),
    field(onc::cellular::ICCID, &STRING_SIGNATURE),
    field(onc::cellular::SMDP_ADDRESS, &STRING_SIGNATURE),
    field(onc::cellular::SMDS_ADDRESS, &STRING_SIGNATURE),
];

static CELLULAR_WITH_STATE_FIELDS: &[OncFieldSignature] = &[
    field(onc::cellular::ACTIVATION_TYPE, &STRING_SIGNATURE),
    field(onc::cellular::ACTIVATION_STATE, &STRING_SIGNATURE),
    field(onc::cellular::ESN, &STRING_SIGNATURE),
    field(onc::cellular::FAMILY, &STRING_SIGNATURE),
    field(onc::cellular::FIRMWARE_REVISION, &STRING_SIGNATURE),
    field(
        onc::cellular::FOUND_NETWORKS,
        &CELLULAR_FOUND_NETWORK_LIST_SIGNATURE,
    ),
    field(onc::cellular::HARDWARE_REVISION, &STRING_SIGNATURE),
    field(onc::cellular::HOME_PROVIDER, &CELLULAR_PROVIDER_SIGNATURE),
    field(onc::cellular::EID, &STRING_SIGNATURE),
    field(onc::cellular::IMEI, &STRING_SIGNATURE),
    field(onc::cellular::IMSI, &STRING_SIGNATURE),
    field(
        onc::cellular::LAST_CONNECTED_ATTACH_APN_PROPERTY,
        &CELLULAR_APN_SIGNATURE,
    ),
    field(
        onc::cellular::LAST_CONNECTED_DEFAULT_APN_PROPERTY,
        &CELLULAR_APN_SIGNATURE,
    ),
    field(onc::cellular::LAST_GOOD_APN, &CELLULAR_APN_SIGNATURE),
    field(onc::cellular::MANUFACTURER, &STRING_SIGNATURE),
    field(onc::cellular::MDN, &STRING_SIGNATURE),
    field(onc::cellular::MEID, &STRING_SIGNATURE),
    field(onc::cellular::MIN, &STRING_SIGNATURE),
    field(onc::cellular::MODEL_ID, &STRING_SIGNATURE),
    field(onc::cellular::NETWORK_TECHNOLOGY, &STRING_SIGNATURE),
    field(
        onc::cellular::PAYMENT_PORTAL,
        &CELLULAR_PAYMENT_PORTAL_SIGNATURE,
    ),
    field(onc::cellular::ROAMING_STATE, &STRING_SIGNATURE),
    field(onc::cellular::SCANNING, &BOOL_SIGNATURE),
    field(
        onc::cellular::SERVING_OPERATOR,
        &CELLULAR_PROVIDER_SIGNATURE,
    ),
    field(onc::cellular::SIGNAL_STRENGTH, &INTEGER_SIGNATURE),
    field(onc::cellular::SIM_LOCK_STATUS, &SIM_LOCK_STATUS_SIGNATURE),
    field(onc::cellular::SIM_PRESENT, &BOOL_SIGNATURE),
    field(onc::cellular::SUPPORT_NETWORK_SCAN, &BOOL_SIGNATURE),
];

static NETWORK_CONFIGURATION_FIELDS: &[OncFieldSignature] = &[
    field(onc::network_config::CELLULAR, &CELLULAR_SIGNATURE),
    field(onc::network_config::CHECK_CAPTIVE_PORTAL, &STRING_SIGNATURE),
    field(onc::network_config::ETHERNET, &ETHERNET_SIGNATURE),
    field(onc::network_config::GUID, &STRING_SIGNATURE),
    field_with_default(
        onc::network_config::IP_ADDRESS_CONFIG_TYPE,
        &STRING_SIGNATURE,
        default_ip_address_config_type_dhcp,
    ),
    field(onc::network_config::METERED, &BOOL_SIGNATURE),
    field(onc::network_config::NAME, &STRING_SIGNATURE),
    field_with_default(
        onc::network_config::NAME_SERVERS_CONFIG_TYPE,
        &STRING_SIGNATURE,
        default_ip_address_config_type_dhcp,
    ),
    field(onc::network_config::PRIORITY, &INTEGER_SIGNATURE),
    field(
        onc::network_config::PROXY_SETTINGS,
        &PROXY_SETTINGS_SIGNATURE,
    ),
    field(onc::RECOMMENDED, &RECOMMENDED_SIGNATURE),
    field(onc::REMOVE, &BOOL_SIGNATURE),
    field(
        onc::network_config::STATIC_IP_CONFIG,
        &STATIC_IP_CONFIG_SIGNATURE,
    ),
    field(onc::network_config::TETHER, &TETHER_SIGNATURE),
    field(onc::network_config::TYPE, &STRING_SIGNATURE),
    field(onc::network_config::VPN, &VPN_SIGNATURE),
    field(onc::network_config::WI_FI, &WIFI_SIGNATURE),
];

static NETWORK_WITH_STATE_FIELDS: &[OncFieldSignature] = &[
    field(
        onc::network_config::CELLULAR,
        &CELLULAR_WITH_STATE_SIGNATURE,
    ),
    field(onc::network_config::CONNECTION_STATE, &STRING_SIGNATURE),
    field(onc::network_config::CONNECTABLE, &BOOL_SIGNATURE),
    field(onc::network_config::ERROR_STATE, &STRING_SIGNATURE),
    field(onc::network_config::IP_CONFIGS, &IP_CONFIG_LIST_SIGNATURE),
    field(onc::network_config::MAC_ADDRESS, &STRING_SIGNATURE),
    field(
        onc::network_config::RESTRICTED_CONNECTIVITY,
        &BOOL_SIGNATURE,
    ),
    field(
        onc::network_config::SAVED_IP_CONFIG,
        &SAVED_IP_CONFIG_SIGNATURE,
    ),
    field(onc::network_config::SOURCE, &STRING_SIGNATURE),
    field(onc::network_config::TETHER, &TETHER_WITH_STATE_SIGNATURE),
    field(
        onc::network_config::TRAFFIC_COUNTER_RESET_TIME,
        &DOUBLE_SIGNATURE,
    ),
    field(onc::network_config::WI_FI, &WIFI_WITH_STATE_SIGNATURE),
];

static GLOBAL_NETWORK_CONFIGURATION_FIELDS: &[OncFieldSignature] = &[
    field_with_default(
        onc::global_network_config::ALLOW_CELLULAR_SIM_LOCK,
        &BOOL_SIGNATURE,
        default_true,
    ),
    field_with_default(
        onc::global_network_config::ALLOW_CELLULAR_HOTSPOT,
        &BOOL_SIGNATURE,
        default_true,
    ),
    field(
        onc::global_network_config::ALLOW_ONLY_POLICY_CELLULAR_NETWORKS,
        &BOOL_SIGNATURE,
    ),
    field(
        onc::global_network_config::ALLOW_ONLY_POLICY_NETWORKS_TO_AUTOCONNECT,
        &BOOL_SIGNATURE,
    ),
    field(
        onc::global_network_config::ALLOW_ONLY_POLICY_WI_FI_TO_CONNECT,
        &BOOL_SIGNATURE,
    ),
    field(
        onc::global_network_config::ALLOW_ONLY_POLICY_WI_FI_TO_CONNECT_IF_AVAILABLE,
        &BOOL_SIGNATURE,
    ),
    field(
        onc::global_network_config::ALLOW_TEXT_MESSAGES,
        &STRING_SIGNATURE,
    ),
    // Deprecated.
    field(
        onc::global_network_config::BLACKLISTED_HEX_SSIDS,
        &STRING_LIST_SIGNATURE,
    ),
    field(
        onc::global_network_config::BLOCKED_HEX_SSIDS,
        &STRING_LIST_SIGNATURE,
    ),
    field(
        onc::global_network_config::DISABLE_NETWORK_TYPES,
        &STRING_LIST_SIGNATURE,
    ),
    field(
        onc::global_network_config::RECOMMENDED_VALUES_ARE_EPHEMERAL,
        &BOOL_SIGNATURE,
    ),
    field(
        onc::global_network_config::USER_CREATED_NETWORK_CONFIGURATIONS_ARE_EPHEMERAL,
        &BOOL_SIGNATURE,
    ),
    field_with_default(
        onc::global_network_config::ALLOW_APN_MODIFICATION,
        &BOOL_SIGNATURE,
        default_true,
    ),
    field(
        onc::global_network_config::PSIM_ADMIN_ASSIGNED_APN_IDS,
        &STRING_LIST_SIGNATURE,
    ),
    field(
        onc::global_network_config::PSIM_ADMIN_ASSIGNED_APNS,
        &CELLULAR_APN_LIST_SIGNATURE,
    ),
    field(
        onc::global_network_config::DISCONNECT_WI_FI_ON_ETHERNET,
        &STRING_SIGNATURE,
    ),
];

static CERTIFICATE_FIELDS: &[OncFieldSignature] = &[
    field(onc::certificate::GUID, &STRING_SIGNATURE),
    field(onc::certificate::SCOPE, &SCOPE_SIGNATURE),
    field(onc::certificate::PKCS12, &STRING_SIGNATURE),
    field(onc::REMOVE, &BOOL_SIGNATURE),
    field(onc::certificate::TRUST_BITS, &STRING_LIST_SIGNATURE),
    field(onc::certificate::TYPE, &STRING_SIGNATURE),
    field(onc::certificate::X509, &STRING_SIGNATURE),
];

static SCOPE_FIELDS: &[OncFieldSignature] = &[
    field(onc::scope::TYPE, &STRING_SIGNATURE),
    field(onc::scope::ID, &STRING_SIGNATURE),
];

static TOPLEVEL_CONFIGURATION_FIELDS: &[OncFieldSignature] = &[
    field(
        onc::toplevel_config::CERTIFICATES,
        &CERTIFICATE_LIST_SIGNATURE,
    ),
    field(
        onc::toplevel_config::NETWORK_CONFIGURATIONS,
        &NETWORK_CONFIGURATION_LIST_SIGNATURE,
    ),
    field(
        onc::toplevel_config::GLOBAL_NETWORK_CONFIGURATION,
        &GLOBAL_NETWORK_CONFIGURATION_SIGNATURE,
    ),
    field(
        onc::toplevel_config::ADMIN_APN_LIST,
        &CELLULAR_APN_LIST_SIGNATURE,
    ),
    field(onc::toplevel_config::TYPE, &STRING_SIGNATURE),
    field(onc::encrypted::CIPHER, &STRING_SIGNATURE),
    field(onc::encrypted::CIPHERTEXT, &STRING_SIGNATURE),
    field(onc::encrypted::HMAC, &STRING_SIGNATURE),
    field(onc::encrypted::HMAC_METHOD, &STRING_SIGNATURE),
    field(onc::encrypted::IV, &STRING_SIGNATURE),
    field(onc::encrypted::ITERATIONS, &INTEGER_SIGNATURE),
    field(onc::encrypted::SALT, &STRING_SIGNATURE),
    field(onc::encrypted::STRETCH, &STRING_SIGNATURE),
];

static EAP_SUBJECT_ALTERNATIVE_NAME_MATCH_FIELDS: &[OncFieldSignature] = &[
    field(
        onc::eap_subject_alternative_name_match::TYPE,
        &STRING_SIGNATURE,
    ),
    field(
        onc::eap_subject_alternative_name_match::VALUE,
        &STRING_SIGNATURE,
    ),
];

/// Signatures of all ONC values. Each C++ `kName` is `NAME` here.
pub static RECOMMENDED_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::List,
    fields: &[],
    onc_array_entry_signature: Some(&STRING_SIGNATURE),
    base_signature: None,
};
pub static EAP_SIGNATURE: OncValueSignature = dict(EAP_FIELDS);
pub static ISSUER_SUBJECT_PATTERN_SIGNATURE: OncValueSignature =
    dict(ISSUER_SUBJECT_PATTERN_FIELDS);
pub static CERTIFICATE_PATTERN_SIGNATURE: OncValueSignature = dict(CERTIFICATE_PATTERN_FIELDS);
pub static IPSEC_SIGNATURE: OncValueSignature = dict(IPSEC_FIELDS);
pub static XAUTH_SIGNATURE: OncValueSignature = dict(XAUTH_FIELDS);
pub static L2TP_SIGNATURE: OncValueSignature = dict(L2TP_FIELDS);
pub static OPENVPN_SIGNATURE: OncValueSignature = dict(OPENVPN_FIELDS);
pub static WIREGUARD_SIGNATURE: OncValueSignature = dict(WIREGUARD_FIELDS);
pub static WIREGUARD_PEER_SIGNATURE: OncValueSignature = dict(WIREGUARD_PEER_FIELDS);
pub static WIREGUARD_PEER_LIST_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::List,
    fields: &[],
    onc_array_entry_signature: Some(&WIREGUARD_PEER_SIGNATURE),
    base_signature: None,
};
pub static THIRD_PARTY_VPN_SIGNATURE: OncValueSignature = dict(THIRD_PARTY_VPN_FIELDS);
pub static ARC_VPN_SIGNATURE: OncValueSignature = dict(ARC_VPN_FIELDS);
pub static VERIFY_X509_SIGNATURE: OncValueSignature = dict(VERIFY_X509_FIELDS);
pub static VPN_SIGNATURE: OncValueSignature = dict(VPN_FIELDS);
pub static ETHERNET_SIGNATURE: OncValueSignature = dict(ETHERNET_FIELDS);
pub static TETHER_SIGNATURE: OncValueSignature = dict(TETHER_FIELDS);
pub static TETHER_WITH_STATE_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::Dict,
    fields: TETHER_WITH_STATE_FIELDS,
    onc_array_entry_signature: None,
    base_signature: Some(&TETHER_SIGNATURE),
};
pub static IP_CONFIG_SIGNATURE: OncValueSignature = dict(IPCONFIG_FIELDS);
pub static SAVED_IP_CONFIG_SIGNATURE: OncValueSignature = dict(IPCONFIG_FIELDS);
pub static STATIC_IP_CONFIG_SIGNATURE: OncValueSignature = dict(IPCONFIG_FIELDS);
pub static PROXY_LOCATION_SIGNATURE: OncValueSignature = dict(PROXY_LOCATION_FIELDS);
pub static PROXY_MANUAL_SIGNATURE: OncValueSignature = dict(PROXY_MANUAL_FIELDS);
pub static PROXY_SETTINGS_SIGNATURE: OncValueSignature = dict(PROXY_SETTINGS_FIELDS);
pub static WIFI_SIGNATURE: OncValueSignature = dict(WIFI_FIELDS);
pub static CERTIFICATE_SIGNATURE: OncValueSignature = dict(CERTIFICATE_FIELDS);
pub static SCOPE_SIGNATURE: OncValueSignature = dict(SCOPE_FIELDS);
pub static NETWORK_CONFIGURATION_SIGNATURE: OncValueSignature = dict(NETWORK_CONFIGURATION_FIELDS);
pub static GLOBAL_NETWORK_CONFIGURATION_SIGNATURE: OncValueSignature =
    dict(GLOBAL_NETWORK_CONFIGURATION_FIELDS);
pub static CERTIFICATE_LIST_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::List,
    fields: &[],
    onc_array_entry_signature: Some(&CERTIFICATE_SIGNATURE),
    base_signature: None,
};
pub static ADMIN_APN_LIST_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::List,
    fields: &[],
    onc_array_entry_signature: Some(&CELLULAR_APN_SIGNATURE),
    base_signature: None,
};
pub static NETWORK_CONFIGURATION_LIST_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::List,
    fields: &[],
    onc_array_entry_signature: Some(&NETWORK_CONFIGURATION_SIGNATURE),
    base_signature: None,
};
pub static TOPLEVEL_CONFIGURATION_SIGNATURE: OncValueSignature =
    dict(TOPLEVEL_CONFIGURATION_FIELDS);

// Derived "ONC with State" signatures.
pub static NETWORK_WITH_STATE_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::Dict,
    fields: NETWORK_WITH_STATE_FIELDS,
    onc_array_entry_signature: None,
    base_signature: Some(&NETWORK_CONFIGURATION_SIGNATURE),
};
pub static WIFI_WITH_STATE_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::Dict,
    fields: WIFI_WITH_STATE_FIELDS,
    onc_array_entry_signature: None,
    base_signature: Some(&WIFI_SIGNATURE),
};
pub static CELLULAR_SIGNATURE: OncValueSignature = dict(CELLULAR_FIELDS);
pub static CELLULAR_WITH_STATE_SIGNATURE: OncValueSignature = OncValueSignature {
    onc_type: ValueType::Dict,
    fields: CELLULAR_WITH_STATE_FIELDS,
    onc_array_entry_signature: None,
    base_signature: Some(&CELLULAR_SIGNATURE),
};
pub static CELLULAR_PAYMENT_PORTAL_SIGNATURE: OncValueSignature =
    dict(CELLULAR_PAYMENT_PORTAL_FIELDS);
pub static CELLULAR_PROVIDER_SIGNATURE: OncValueSignature = dict(CELLULAR_PROVIDER_FIELDS);
pub static CELLULAR_APN_SIGNATURE: OncValueSignature = dict(CELLULAR_APN_FIELDS);
pub static CELLULAR_FOUND_NETWORK_SIGNATURE: OncValueSignature =
    dict(CELLULAR_FOUND_NETWORK_FIELDS);
pub static SIM_LOCK_STATUS_SIGNATURE: OncValueSignature = dict(SIM_LOCK_STATUS_FIELDS);
pub static EAP_SUBJECT_ALTERNATIVE_NAME_MATCH_SIGNATURE: OncValueSignature =
    dict(EAP_SUBJECT_ALTERNATIVE_NAME_MATCH_FIELDS);

const fn dict(fields: &'static [OncFieldSignature]) -> OncValueSignature {
    OncValueSignature {
        onc_type: ValueType::Dict,
        fields,
        onc_array_entry_signature: None,
        base_signature: None,
    }
}

struct CredentialEntry {
    value_signature: &'static OncValueSignature,
    field_name: &'static str,
}

static CREDENTIALS: &[CredentialEntry] = &[
    CredentialEntry {
        value_signature: &EAP_SIGNATURE,
        field_name: onc::eap::PASSWORD,
    },
    CredentialEntry {
        value_signature: &IPSEC_SIGNATURE,
        field_name: onc::ipsec::PSK,
    },
    CredentialEntry {
        value_signature: &XAUTH_SIGNATURE,
        field_name: onc::vpn::PASSWORD,
    },
    CredentialEntry {
        value_signature: &L2TP_SIGNATURE,
        field_name: onc::vpn::PASSWORD,
    },
    CredentialEntry {
        value_signature: &OPENVPN_SIGNATURE,
        field_name: onc::vpn::PASSWORD,
    },
    CredentialEntry {
        value_signature: &OPENVPN_SIGNATURE,
        field_name: onc::openvpn::TLS_AUTH_CONTENTS,
    },
    CredentialEntry {
        value_signature: &WIREGUARD_SIGNATURE,
        field_name: onc::wireguard::PRIVATE_KEY,
    },
    CredentialEntry {
        value_signature: &WIREGUARD_PEER_SIGNATURE,
        field_name: onc::wireguard::PRESHARED_KEY,
    },
    CredentialEntry {
        value_signature: &WIFI_SIGNATURE,
        field_name: onc::wifi::PASSPHRASE,
    },
    CredentialEntry {
        value_signature: &CELLULAR_APN_SIGNATURE,
        field_name: onc::cellular_apn::PASSWORD,
    },
    // While not really a credential, PKCS12 blobs may contain unencrypted
    // private keys.
    CredentialEntry {
        value_signature: &CERTIFICATE_SIGNATURE,
        field_name: onc::certificate::PKCS12,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_lookup_finds_own_fields() {
        let field = get_field_signature(&WIFI_SIGNATURE, onc::wifi::SSID);
        assert!(field.is_some_and(|f| std::ptr::eq(f.value_signature, &STRING_SIGNATURE)));
        assert!(get_field_signature(&WIFI_SIGNATURE, "NoSuchField").is_none());
    }

    #[test]
    fn field_lookup_follows_base_signature() {
        // WiFiWithState has WiFi as its base, so SSID is found through it.
        let field = get_field_signature(&WIFI_WITH_STATE_SIGNATURE, onc::wifi::SSID);
        assert!(field.is_some_and(|f| std::ptr::eq(f.value_signature, &STRING_SIGNATURE)));
        // Its own fields are found without the base.
        assert!(get_field_signature(&WIFI_WITH_STATE_SIGNATURE, onc::wifi::BSSID).is_some());
    }

    #[test]
    fn field_lookup_on_scalar_is_none() {
        assert!(get_field_signature(&STRING_SIGNATURE, onc::wifi::SSID).is_none());
        assert!(get_field_signature(&TETHER_SIGNATURE, onc::wifi::SSID).is_none());
    }

    #[test]
    fn credentials_are_per_signature() {
        assert!(field_is_credential(&EAP_SIGNATURE, onc::eap::PASSWORD));
        assert!(field_is_credential(&IPSEC_SIGNATURE, onc::ipsec::PSK));
        assert!(!field_is_credential(&EAP_SIGNATURE, onc::eap::IDENTITY));
        // A non-credential field is not a credential in any signature.
        assert!(!field_is_credential(&L2TP_SIGNATURE, onc::l2tp::USERNAME));
        assert!(field_is_credential(&L2TP_SIGNATURE, onc::vpn::PASSWORD));
        // Base signatures are not searched for credentials.
        assert!(!field_is_credential(
            &WIFI_WITH_STATE_SIGNATURE,
            onc::wifi::PASSPHRASE
        ));
        assert!(field_is_credential(&WIFI_SIGNATURE, onc::wifi::PASSPHRASE));
    }

    #[test]
    fn default_value_setters() {
        let ipconfig = get_field_signature(&IP_CONFIG_SIGNATURE, onc::ipconfig::TYPE);
        let setter = ipconfig.and_then(|f| f.default_value_setter);
        assert_eq!(setter.map(|f| f()), Some(Value::from("IPv4")));
        let global = get_field_signature(
            &GLOBAL_NETWORK_CONFIGURATION_SIGNATURE,
            onc::global_network_config::ALLOW_APN_MODIFICATION,
        );
        let setter = global.and_then(|f| f.default_value_setter);
        assert_eq!(setter.map(|f| f()), Some(Value::Bool(true)));
        let plain =
            get_field_signature(&NETWORK_CONFIGURATION_SIGNATURE, onc::network_config::GUID);
        assert!(plain.is_some_and(|f| f.default_value_setter.is_none()));
    }

    #[test]
    fn types_and_entries() {
        assert_eq!(RECOMMENDED_SIGNATURE.onc_type, ValueType::List);
        assert!(std::ptr::eq(
            RECOMMENDED_SIGNATURE
                .onc_array_entry_signature
                .unwrap_or(&BOOL_SIGNATURE),
            &STRING_SIGNATURE
        ));
        assert_eq!(CELLULAR_SIGNATURE.onc_type, ValueType::Dict);
        assert!(CELLULAR_SIGNATURE.base_signature.is_none());
        assert!(std::ptr::eq(
            CELLULAR_WITH_STATE_SIGNATURE
                .base_signature
                .unwrap_or(&BOOL_SIGNATURE),
            &CELLULAR_SIGNATURE
        ));
    }
}
