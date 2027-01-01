// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for converting ONC dictionaries and Mojo network properties, from
//! chromeos/services/network_config/public/cpp/cros_network_config_util.h and
//! .cc.
//!
//! Functions whose C++ version ends the process with `NOTREACHED()` or a
//! failed `CHECK` panic here, and say so in their `# Panics` section.

use chromium_base::value::{Dict, List, Value};
use chromium_mojom::chromeos::services::network_config::public::mojom::cros_network_config::{
    ApnAuthenticationType, ApnIpType, ApnProperties, ApnSource, ApnType, DeviceStateProperties,
    EAPConfigProperties, InhibitReason, ManagedApnList, ManagedApnProperties, ManagedString,
    NetworkStateProperties, NetworkTypeStateProperties, WiFiConfigProperties,
};
use chromium_mojom::chromeos::services::network_config::public::mojom::network_types::{
    ConnectionStateType, NetworkType, PolicySource,
};
use components_lens_s1::network_log;
use components_viz_s1::onc_constants as onc;

/// `kMojoKeySecurity`: the key of `WiFiConfigProperties.security`.
pub const MOJO_KEY_SECURITY: &str = "security";
/// `kMojoKeySsid`.
pub const MOJO_KEY_SSID: &str = "ssid";
/// `kMojoKeyPassphrase`.
pub const MOJO_KEY_PASSPHRASE: &str = "passphrase";
/// `kMojoKeyEapInner`.
pub const MOJO_KEY_EAP_INNER: &str = "inner";
/// `kMojoKeyEapOuter`.
pub const MOJO_KEY_EAP_OUTER: &str = "outer";
/// `kMojoKeyEapIdentity`.
pub const MOJO_KEY_EAP_IDENTITY: &str = "identity";
/// `kMojoKeyEapAnonymousIdentity`.
pub const MOJO_KEY_EAP_ANONYMOUS_IDENTITY: &str = "anonymousIdentity";
/// `kMojoKeyEapPassword`.
pub const MOJO_KEY_EAP_PASSWORD: &str = "password";
/// `kMojoKeyEap`.
pub const MOJO_KEY_EAP: &str = "eap";
/// `kMojoKeyWifi`.
pub const MOJO_KEY_WIFI: &str = "wifi";
/// `kMojoKeyTypeConfig`.
pub const MOJO_KEY_TYPE_CONFIG: &str = "typeConfig";

/// `ManagedDictionary`: the active and policy values of a managed property.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ManagedDictionary {
    /// `active_value`. `Value::Null` stands for the C++ `none` value.
    pub active_value: Value,
    /// `policy_source`.
    pub policy_source: PolicySource,
    /// `policy_value`. `Value::Null` stands for the C++ `none` value.
    pub policy_value: Value,
}

fn is_none(value: &Value) -> bool {
    matches!(value, Value::Null)
}

fn dict_json(dict: &Dict) -> String {
    Value::Dict(dict.clone()).to_json()
}

/// `base::DictValue::FindString`: the string at `key`, or `None` when the key
/// is missing or its value is not a string. It does not log.
fn find_string(dict: &Dict, key: &str) -> Option<String> {
    match dict.get(key) {
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    }
}

/// The anonymous-namespace `GetRequiredString`.
///
/// # Panics
///
/// Panics when the key is missing or its value is not a string, as the C++
/// `NOTREACHED()` ends the process.
fn get_required_string(dict: &Dict, key: &str) -> String {
    match find_string(dict, key) {
        Some(s) => s,
        None => panic!("Required key missing: {key}"),
    }
}

/// The anonymous-namespace `GetRequiredStringList`.
///
/// # Panics
///
/// Panics when the key is missing, is not a list, or holds an element that is
/// not a string, as the C++ `NOTREACHED()` ends the process.
fn get_required_string_list(dict: &Dict, key: &str) -> Vec<String> {
    let Some(Value::List(list)) = dict.get(key) else {
        panic!("Required key missing: {key}");
    };
    list.iter()
        .map(|e| match e {
            Value::String(s) => s.clone(),
            other => panic!("Expected string, found: {}", other.to_json()),
        })
        .collect()
}

/// The anonymous-namespace `OncApnAuthenticationTypeToMojo`.
///
/// # Panics
///
/// Panics on a value that is not one of the ONC authentication types.
fn onc_apn_authentication_type_to_mojo(authentication_type: Option<&str>) -> ApnAuthenticationType {
    match authentication_type {
        None => ApnAuthenticationType::kAutomatic,
        Some(t) if t.is_empty() || t == onc::cellular_apn::AUTHENTICATION_AUTOMATIC => {
            ApnAuthenticationType::kAutomatic
        }
        Some(t) if t == onc::cellular_apn::AUTHENTICATION_PAP => ApnAuthenticationType::kPap,
        Some(t) if t == onc::cellular_apn::AUTHENTICATION_CHAP => ApnAuthenticationType::kChap,
        Some(t) => panic!("Unexpected ONC APN Authentication type: {t}"),
    }
}

/// The anonymous-namespace `OncApnIpTypeToMojo`.
///
/// # Panics
///
/// Panics on a value that is not one of the ONC IP types.
fn onc_apn_ip_type_to_mojo(ip_type: Option<&str>) -> ApnIpType {
    match ip_type {
        None => ApnIpType::kAutomatic,
        Some(t) if t.is_empty() || t == onc::cellular_apn::IP_TYPE_AUTOMATIC => {
            ApnIpType::kAutomatic
        }
        Some(t) if t == onc::cellular_apn::IP_TYPE_IPV4 => ApnIpType::kIpv4,
        Some(t) if t == onc::cellular_apn::IP_TYPE_IPV6 => ApnIpType::kIpv6,
        Some(t) if t == onc::cellular_apn::IP_TYPE_IPV4_IPV6 => ApnIpType::kIpv4Ipv6,
        Some(t) => panic!("Unexpected ONC APN IP type: {t}"),
    }
}

/// The anonymous-namespace `OncApnSourceToMojo`. An unknown source is logged
/// and read as the modem.
fn onc_apn_source_to_mojo(source: Option<&str>) -> ApnSource {
    match source {
        None => ApnSource::kModem,
        Some(s) if s.is_empty() || s == onc::cellular_apn::SOURCE_MODEM => ApnSource::kModem,
        Some(s) if s == onc::cellular_apn::SOURCE_MODB => ApnSource::kModb,
        Some(s) if s == onc::cellular_apn::SOURCE_UI => ApnSource::kUi,
        // `ApnSource` has no admin value yet, so an admin source is read as
        // the modem, as the C++ does for any unexpected source.
        Some(s) => {
            network_log!(Debug, "Unexpected APN source: {s}");
            ApnSource::kModem
        }
    }
}

/// `GetBoolean`: the bool at `key`. A value that is not a bool is logged and
/// read as `false`.
pub fn get_boolean(dict: &Dict, key: &str, value_if_key_missing_from_dict: bool) -> bool {
    match dict.get(key) {
        None => value_if_key_missing_from_dict,
        Some(Value::Bool(b)) => *b,
        Some(v) => {
            network_log!(Error, "Expected bool, found: {}", v.to_json());
            false
        }
    }
}

/// `GetString`: the string at `key`. A value that is not a string is logged
/// and read as missing.
pub fn get_string(dict: &Dict, key: &str) -> Option<String> {
    match dict.get(key) {
        None => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(v) => {
            network_log!(Error, "Expected string, found: {}", v.to_json());
            None
        }
    }
}

/// `GetDictionary`: the dictionary at `key`. A value that is not a dictionary
/// is logged and read as missing.
pub fn get_dictionary<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    match dict.get(key) {
        None => None,
        Some(Value::Dict(d)) => Some(d),
        Some(v) => {
            network_log!(Error, "Expected dictionary, found: {}", v.to_json());
            None
        }
    }
}

/// `GetManagedDictionary`: the active and policy values of an ONC property
/// that may carry augmentation keys.
pub fn get_managed_dictionary(onc_dict: &Dict) -> ManagedDictionary {
    let mut result = ManagedDictionary::default();

    // When available, the active value (i.e. the value from Shill) is used.
    if let Some(active) = onc_dict.get(onc::AUGMENTATION_ACTIVE_SETTING) {
        result.active_value = active.clone();
    }

    let Some(effective) = get_string(onc_dict, onc::AUGMENTATION_EFFECTIVE_SETTING) else {
        return result;
    };

    // If no active value is set (e.g. the network is not visible), use the
    // effective value.
    if is_none(&result.active_value) {
        if let Some(value) = onc_dict.get(&effective) {
            result.active_value = value.clone();
        }
    }
    if is_none(&result.active_value) {
        // No active or effective value, return a default dictionary.
        return result;
    }

    // If the effective value is set by an extension, use kActiveExtension.
    if effective == onc::AUGMENTATION_ACTIVE_EXTENSION {
        result.policy_source = PolicySource::kActiveExtension;
        result.policy_value = result.active_value.clone();
        return result;
    }

    // Set policy properties based on the effective source and policies.
    // NOTE: This does not enforce valid ONC. See onc_merger.cc for details.
    let user_policy = onc_dict.get(onc::AUGMENTATION_USER_POLICY);
    let device_policy = onc_dict.get(onc::AUGMENTATION_DEVICE_POLICY);
    let user_enforced = !get_boolean(onc_dict, onc::AUGMENTATION_USER_EDITABLE, false);
    let device_enforced = !get_boolean(onc_dict, onc::AUGMENTATION_DEVICE_EDITABLE, false);
    if effective == onc::AUGMENTATION_USER_POLICY
        || (user_policy.is_some() && effective != onc::AUGMENTATION_DEVICE_POLICY)
    {
        // Set the policy source to "User" when:
        // * The effective value is set to "UserPolicy" OR
        // * A User policy exists and the effective value is not "DevicePolicy",
        //   i.e. no enforced device policy is overriding a recommended user policy.
        result.policy_source = if user_enforced {
            PolicySource::kUserPolicyEnforced
        } else {
            PolicySource::kUserPolicyRecommended
        };
        if let Some(policy) = user_policy {
            result.policy_value = policy.clone();
        }
    } else if effective == onc::AUGMENTATION_DEVICE_POLICY || device_policy.is_some() {
        // Set the policy source to "Device" when:
        // * The effective value is set to "DevicePolicy" OR
        // * A Device policy exists (since we checked for a user policy first).
        result.policy_source = if device_enforced {
            PolicySource::kDevicePolicyEnforced
        } else {
            PolicySource::kDevicePolicyRecommended
        };
        if let Some(policy) = device_policy {
            result.policy_value = policy.clone();
        }
    } else if effective == onc::AUGMENTATION_USER_SETTING
        || effective == onc::AUGMENTATION_SHARED_SETTING
    {
        // User or shared setting, no policy source.
    } else {
        // Unexpected ONC. No policy source or value will be set.
        network_log!(Error, "Unexpected ONC property: {}", dict_json(onc_dict));
    }

    debug_assert!(
        is_none(&result.policy_value)
            || std::mem::discriminant(&result.policy_value)
                == std::mem::discriminant(&result.active_value)
    );
    result
}

/// `GetManagedString`: a string that may be managed. Returns `None` when the
/// key is missing or the value has the wrong type.
///
/// # Panics
///
/// Panics when a managed dictionary has a policy value that is not a string,
/// as the C++ `GetString()` on it fails a `CHECK`.
pub fn get_managed_string(dict: &Dict, key: &str) -> Option<ManagedString> {
    match dict.get(key) {
        None => None,
        Some(Value::String(s)) => Some(ManagedString {
            active_value: s.clone(),
            ..Default::default()
        }),
        Some(Value::Dict(d)) => {
            let managed = get_managed_dictionary(d);
            let Value::String(active_value) = managed.active_value else {
                network_log!(Error, "No active or effective value for: {key}");
                return None;
            };
            let policy_value = match managed.policy_value {
                Value::Null => None,
                Value::String(s) => Some(s),
                other => panic!("Expected string, found: {}", other.to_json()),
            };
            Some(ManagedString {
                active_value,
                policy_source: managed.policy_source,
                policy_value,
            })
        }
        Some(v) => {
            network_log!(
                Error,
                "Expected string or dictionary, found: {}",
                v.to_json()
            );
            None
        }
    }
}

/// `GetRequiredManagedString`: the managed string at `key`, or an empty string
/// with no policy source when it is missing.
pub fn get_required_managed_string(dict: &Dict, key: &str) -> ManagedString {
    get_managed_string(dict, key).unwrap_or_default()
}

/// `GetManagedApnProperties`: the managed APN in the dictionary at `key`.
pub fn get_managed_apn_properties(cellular_dict: &Dict, key: &str) -> Option<ManagedApnProperties> {
    let Some(Value::Dict(apn_dict)) = cellular_dict.get(key) else {
        return None;
    };
    // The C++ `CHECK(apn->access_point_name)` cannot fail: the required string
    // is always set, so the field is not an option here.
    Some(ManagedApnProperties {
        access_point_name: get_required_managed_string(
            apn_dict,
            onc::cellular_apn::ACCESS_POINT_NAME,
        ),
        authentication: get_managed_string(apn_dict, onc::cellular_apn::AUTHENTICATION),
        language: get_managed_string(apn_dict, onc::cellular_apn::LANGUAGE),
        localized_name: get_managed_string(apn_dict, onc::cellular_apn::LOCALIZED_NAME),
        name: get_managed_string(apn_dict, onc::cellular_apn::NAME),
        password: get_managed_string(apn_dict, onc::cellular_apn::PASSWORD),
        username: get_managed_string(apn_dict, onc::cellular_apn::USERNAME),
        attach: get_managed_string(apn_dict, onc::cellular_apn::ATTACH),
    })
}

/// `NetworkTypeMatchesType`: whether `network_type` matches `match_type`, which
/// may be `kAll`, `kMobile` or `kWireless`.
///
/// This matches logic in NetworkTypePattern and should be kept in sync.
pub fn network_type_matches_type(network_type: NetworkType, match_type: NetworkType) -> bool {
    match match_type {
        NetworkType::kAll => true,
        NetworkType::kMobile => {
            network_type == NetworkType::kCellular || network_type == NetworkType::kTether
        }
        NetworkType::kWireless => {
            network_type == NetworkType::kCellular
                || network_type == NetworkType::kTether
                || network_type == NetworkType::kWiFi
        }
        NetworkType::kCellular
        | NetworkType::kEthernet
        | NetworkType::kTether
        | NetworkType::kVPN
        | NetworkType::kWiFi => network_type == match_type,
    }
}

/// `NetworkStateMatchesType`: calls [`network_type_matches_type`] with the
/// type of `network`.
pub fn network_state_matches_type(network: &NetworkStateProperties, type_: NetworkType) -> bool {
    network_type_matches_type(network.r#type, type_)
}

/// `StateIsConnected`: whether `connection_state` is a connected state,
/// including the portal state.
pub fn state_is_connected(connection_state: ConnectionStateType) -> bool {
    match connection_state {
        ConnectionStateType::kOnline
        | ConnectionStateType::kConnected
        | ConnectionStateType::kPortal => true,
        ConnectionStateType::kConnecting | ConnectionStateType::kNotConnected => false,
    }
}

/// `GetWirelessSignalStrength`: the signal strength of a wireless network, or
/// 0 for the other types.
///
/// When `type_state` does not hold the state of the network's type, this
/// returns 0. The C++ reads the union member of the other type.
///
/// # Panics
///
/// Panics for the types `kAll`, `kMobile` and `kWireless`, which are not the
/// type of a network, as the C++ `NOTREACHED()` ends the process.
pub fn get_wireless_signal_strength(network: &NetworkStateProperties) -> i32 {
    match network.r#type {
        NetworkType::kCellular => match &network.type_state {
            NetworkTypeStateProperties::Cellular(cellular) => cellular.signal_strength,
            _ => 0,
        },
        NetworkType::kEthernet => 0,
        NetworkType::kTether => match &network.type_state {
            NetworkTypeStateProperties::Tether(tether) => tether.signal_strength,
            _ => 0,
        },
        NetworkType::kVPN => 0,
        NetworkType::kWiFi => match &network.type_state {
            NetworkTypeStateProperties::Wifi(wifi) => wifi.signal_strength,
            _ => 0,
        },
        NetworkType::kAll | NetworkType::kMobile | NetworkType::kWireless => {
            panic!("GetWirelessSignalStrength for type {:?}", network.r#type)
        }
    }
}

/// `IsInhibited`: whether the device's inhibit reason is anything but
/// `kNotInhibited`.
pub fn is_inhibited(device: &DeviceStateProperties) -> bool {
    device.inhibit_reason != InhibitReason::kNotInhibited
}

/// `CustomApnListToOnc`: an ONC dictionary for the network `network_guid`
/// with the custom APN list `custom_apn_list`.
pub fn custom_apn_list_to_onc(network_guid: &str, custom_apn_list: &List) -> Dict {
    let mut onc_dict = Dict::new();
    onc_dict.insert(
        onc::network_config::GUID.to_string(),
        Value::String(network_guid.to_string()),
    );
    onc_dict.insert(
        onc::network_config::TYPE.to_string(),
        Value::String(onc::network_type::CELLULAR.to_string()),
    );
    let mut type_dict = Dict::new();
    type_dict.insert(
        onc::cellular::CUSTOM_APN_LIST.to_string(),
        Value::List(custom_apn_list.clone()),
    );
    onc_dict.insert(
        onc::network_type::CELLULAR.to_string(),
        Value::Dict(type_dict),
    );
    onc_dict
}

/// `OncApnTypesToMojo`: the Mojo APN types of the ONC APN types. An empty list
/// is logged and gives an empty result.
///
/// # Panics
///
/// Panics on an APN type that is not one of the ONC APN types, as the C++
/// `NOTREACHED()` ends the process.
pub fn onc_apn_types_to_mojo(apn_types: &[String]) -> Vec<ApnType> {
    if apn_types.is_empty() {
        network_log!(Error, "APN types is empty");
        return Vec::new();
    }
    apn_types
        .iter()
        .map(|apn_type| match apn_type.as_str() {
            t if t == onc::cellular_apn::APN_TYPE_DEFAULT => ApnType::kDefault,
            t if t == onc::cellular_apn::APN_TYPE_ATTACH => ApnType::kAttach,
            t if t == onc::cellular_apn::APN_TYPE_TETHER => ApnType::kTether,
            other => panic!("Unexpected ONC APN Type: {other}"),
        })
        .collect()
}

/// `GetApnProperties`: the Mojo APN of an ONC APN dictionary. The passwords are
/// copied as they are.
///
/// The ID, IP type, APN types and source are read only when
/// `is_apn_revamp_enabled` is set. Otherwise they keep their Mojo defaults.
///
/// # Panics
///
/// Panics when the access point name is missing, or when the APN types are
/// missing or invalid, as the C++ `NOTREACHED()` ends the process.
pub fn get_apn_properties(onc_apn: &Dict, is_apn_revamp_enabled: bool) -> ApnProperties {
    let mut apn = ApnProperties {
        access_point_name: get_required_string(onc_apn, onc::cellular_apn::ACCESS_POINT_NAME),
        authentication: onc_apn_authentication_type_to_mojo(
            find_string(onc_apn, onc::cellular_apn::AUTHENTICATION).as_deref(),
        ),
        language: find_string(onc_apn, onc::cellular_apn::LANGUAGE),
        localized_name: find_string(onc_apn, onc::cellular_apn::LOCALIZED_NAME),
        name: find_string(onc_apn, onc::cellular_apn::NAME),
        password: find_string(onc_apn, onc::cellular_apn::PASSWORD),
        username: find_string(onc_apn, onc::cellular_apn::USERNAME),
        attach: find_string(onc_apn, onc::cellular_apn::ATTACH),
        ..Default::default()
    };

    if is_apn_revamp_enabled {
        apn.id = find_string(onc_apn, onc::cellular_apn::ID);
        apn.ip_type =
            onc_apn_ip_type_to_mojo(find_string(onc_apn, onc::cellular_apn::IP_TYPE).as_deref());
        apn.apn_types = onc_apn_types_to_mojo(&get_required_string_list(
            onc_apn,
            onc::cellular_apn::APN_TYPES,
        ));
        apn.source =
            onc_apn_source_to_mojo(find_string(onc_apn, onc::cellular_apn::SOURCE).as_deref());
    }

    apn
}

/// The element of an APN list, which must be a dictionary.
///
/// # Panics
///
/// Panics when the element is not a dictionary, as the C++ `GetDict()` fails a
/// `CHECK`.
fn apn_element_dict(element: &Value) -> &Dict {
    match element {
        Value::Dict(d) => d,
        other => panic!("Expected dictionary, found: {}", other.to_json()),
    }
}

/// `GetManagedApnList`: the managed APN list of `value`, which is a list or a
/// managed dictionary. Returns `None` for a missing value or one with the wrong
/// type.
///
/// # Panics
///
/// Panics when an element of a list is not a dictionary, or when a managed
/// dictionary has a policy value that is not a list.
pub fn get_managed_apn_list(
    value: Option<&Value>,
    is_apn_revamp_enabled: bool,
) -> Option<ManagedApnList> {
    let value = value?;
    match value {
        Value::List(list) => {
            let active_value = list
                .iter()
                .map(|e| get_apn_properties(apn_element_dict(e), is_apn_revamp_enabled))
                .collect();
            Some(ManagedApnList {
                active_value,
                ..Default::default()
            })
        }
        Value::Dict(dict) => {
            let managed = get_managed_dictionary(dict);
            let Value::List(active) = &managed.active_value else {
                network_log!(Error, "No active or effective value for APNList");
                return None;
            };
            let active_value = active
                .iter()
                .map(|e| get_apn_properties(apn_element_dict(e), is_apn_revamp_enabled))
                .collect();
            let policy_value = match &managed.policy_value {
                Value::Null => None,
                Value::List(policy) => Some(
                    policy
                        .iter()
                        .map(|e| get_apn_properties(apn_element_dict(e), is_apn_revamp_enabled))
                        .collect(),
                ),
                other => panic!("Expected list, found: {}", other.to_json()),
            };
            Some(ManagedApnList {
                active_value,
                policy_source: managed.policy_source,
                policy_value,
            })
        }
        other => {
            network_log!(
                Error,
                "Expected list or dictionary, found: {}",
                other.to_json()
            );
            None
        }
    }
}

/// `WiFiConfigPropertiesToMojoJsValue`: the Wi-Fi configuration as a dictionary
/// for MojoJS. The field names are in JS style.
pub fn wifi_config_properties_to_mojo_js_value(wifi_config: &WiFiConfigProperties) -> Dict {
    let mut prefilled_wifi_config = Dict::new();
    prefilled_wifi_config.insert(
        MOJO_KEY_SECURITY.to_string(),
        Value::Int(wifi_config.security as i32),
    );
    if let Some(ssid) = &wifi_config.ssid {
        prefilled_wifi_config.insert(MOJO_KEY_SSID.to_string(), Value::String(ssid.clone()));
    }
    if let Some(passphrase) = &wifi_config.passphrase {
        prefilled_wifi_config.insert(
            MOJO_KEY_PASSPHRASE.to_string(),
            Value::String(passphrase.clone()),
        );
    }
    if let Some(eap_config) = &wifi_config.eap {
        let prefilled_eap_config = eap_config_to_dict(eap_config);
        prefilled_wifi_config.insert(MOJO_KEY_EAP.to_string(), Value::Dict(prefilled_eap_config));
    }
    let mut type_config = Dict::new();
    type_config.insert(
        MOJO_KEY_WIFI.to_string(),
        Value::Dict(prefilled_wifi_config),
    );
    let mut config = Dict::new();
    config.insert(MOJO_KEY_TYPE_CONFIG.to_string(), Value::Dict(type_config));
    config
}

/// The EAP fields that are set, under their MojoJS keys.
fn eap_config_to_dict(eap_config: &EAPConfigProperties) -> Dict {
    let mut prefilled_eap_config = Dict::new();
    let fields = [
        (MOJO_KEY_EAP_INNER, &eap_config.inner),
        (MOJO_KEY_EAP_OUTER, &eap_config.outer),
        (MOJO_KEY_EAP_IDENTITY, &eap_config.identity),
        (
            MOJO_KEY_EAP_ANONYMOUS_IDENTITY,
            &eap_config.anonymous_identity,
        ),
        (MOJO_KEY_EAP_PASSWORD, &eap_config.password),
    ];
    for (key, value) in fields {
        if let Some(value) = value {
            prefilled_eap_config.insert(key.to_string(), Value::String(value.clone()));
        }
    }
    prefilled_eap_config
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::chromeos::services::network_config::public::mojom::cros_network_config::SecurityType;

    #[test]
    fn wifi_config_conversion() {
        let test_ssid = "TEST_SSID";
        let test_security = SecurityType::kWpaPsk as i32;
        let test_passphrase = "TEST_PASSPHRASE";
        let eap_outer = onc::eap::EAP_TTLS;
        let eap_inner = onc::eap::MSCHA_PV2;
        let eap_identity = "TEST_IDENTITY";
        let eap_anonymous_identity = "TEST_ANONYMOUS_IDENTITY";

        let wifi_config = WiFiConfigProperties {
            ssid: Some(test_ssid.to_string()),
            security: SecurityType::kWpaPsk,
            passphrase: Some(test_passphrase.to_string()),
            eap: Some(EAPConfigProperties {
                outer: Some(eap_outer.to_string()),
                inner: Some(eap_inner.to_string()),
                identity: Some(eap_identity.to_string()),
                anonymous_identity: Some(eap_anonymous_identity.to_string()),
                password: Some(test_passphrase.to_string()),
                ..Default::default()
            }),
            ..Default::default()
        };

        let dict = Value::Dict(wifi_config_properties_to_mojo_js_value(&wifi_config));
        let find_str = |path: &str| dict.find_path(path).and_then(Value::as_str);

        assert_eq!(find_str("typeConfig.wifi.ssid"), Some(test_ssid));
        assert_eq!(
            dict.find_path("typeConfig.wifi.security")
                .and_then(Value::as_int),
            Some(test_security)
        );
        assert_eq!(
            find_str("typeConfig.wifi.passphrase"),
            Some(test_passphrase)
        );
        assert_eq!(find_str("typeConfig.wifi.eap.outer"), Some(eap_outer));
        assert_eq!(find_str("typeConfig.wifi.eap.inner"), Some(eap_inner));
        assert_eq!(find_str("typeConfig.wifi.eap.identity"), Some(eap_identity));
        assert_eq!(
            find_str("typeConfig.wifi.eap.anonymousIdentity"),
            Some(eap_anonymous_identity)
        );
        assert_eq!(
            find_str("typeConfig.wifi.eap.password"),
            Some(test_passphrase)
        );
    }

    fn onc_dict(entries: Vec<(&str, Value)>) -> Dict {
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect()
    }

    #[test]
    fn managed_dictionary_user_enforced_policy() {
        let dict = onc_dict(vec![
            (onc::AUGMENTATION_ACTIVE_SETTING, Value::String("a".into())),
            (
                onc::AUGMENTATION_EFFECTIVE_SETTING,
                Value::String("UserPolicy".into()),
            ),
            (onc::AUGMENTATION_USER_POLICY, Value::String("u".into())),
        ]);
        let managed = get_managed_dictionary(&dict);
        assert_eq!(managed.active_value, Value::String("a".into()));
        assert_eq!(managed.policy_source, PolicySource::kUserPolicyEnforced);
        assert_eq!(managed.policy_value, Value::String("u".into()));
    }

    #[test]
    fn managed_dictionary_recommended_device_policy() {
        let dict = onc_dict(vec![
            (
                onc::AUGMENTATION_EFFECTIVE_SETTING,
                Value::String("UserSetting".into()),
            ),
            (onc::AUGMENTATION_USER_SETTING, Value::Int(3)),
            (onc::AUGMENTATION_DEVICE_POLICY, Value::Int(4)),
            (onc::AUGMENTATION_DEVICE_EDITABLE, Value::Bool(true)),
        ]);
        let managed = get_managed_dictionary(&dict);
        assert_eq!(managed.active_value, Value::Int(3));
        assert_eq!(
            managed.policy_source,
            PolicySource::kDevicePolicyRecommended
        );
        assert_eq!(managed.policy_value, Value::Int(4));
    }

    #[test]
    fn managed_string_from_plain_string_has_no_policy() {
        let dict = onc_dict(vec![("Name", Value::String("net".into()))]);
        let managed = get_managed_string(&dict, "Name");
        assert_eq!(
            managed,
            Some(ManagedString {
                active_value: "net".into(),
                policy_source: PolicySource::kNone,
                policy_value: None,
            })
        );
        assert_eq!(get_managed_string(&dict, "Missing"), None);
        assert_eq!(
            get_required_managed_string(&dict, "Missing"),
            ManagedString::default()
        );
    }

    #[test]
    fn apn_properties_read_revamp_fields_only_when_enabled() {
        let dict = onc_dict(vec![
            (
                onc::cellular_apn::ACCESS_POINT_NAME,
                Value::String("apn".into()),
            ),
            (
                onc::cellular_apn::AUTHENTICATION,
                Value::String("CHAP".into()),
            ),
            (
                onc::cellular_apn::IP_TYPE,
                Value::String("IPv4orIPv6".into()),
            ),
            (onc::cellular_apn::SOURCE, Value::String("Ui".into())),
            (
                onc::cellular_apn::APN_TYPES,
                Value::List(vec![Value::String("Tether".into())]),
            ),
        ]);
        let plain = get_apn_properties(&dict, false);
        assert_eq!(plain.access_point_name, "apn");
        assert_eq!(plain.authentication, ApnAuthenticationType::kChap);
        assert_eq!(plain.ip_type, ApnIpType::kAutomatic);
        assert!(plain.apn_types.is_empty());
        let revamp = get_apn_properties(&dict, true);
        assert_eq!(revamp.ip_type, ApnIpType::kIpv4Ipv6);
        assert_eq!(revamp.source, ApnSource::kUi);
        assert_eq!(revamp.apn_types, vec![ApnType::kTether]);
    }

    #[test]
    fn network_type_matching() {
        assert!(network_type_matches_type(
            NetworkType::kTether,
            NetworkType::kMobile
        ));
        assert!(!network_type_matches_type(
            NetworkType::kWiFi,
            NetworkType::kMobile
        ));
        assert!(network_type_matches_type(
            NetworkType::kWiFi,
            NetworkType::kWireless
        ));
        assert!(network_type_matches_type(
            NetworkType::kVPN,
            NetworkType::kAll
        ));
        assert!(!network_type_matches_type(
            NetworkType::kEthernet,
            NetworkType::kWiFi
        ));
        assert!(state_is_connected(ConnectionStateType::kPortal));
        assert!(!state_is_connected(ConnectionStateType::kConnecting));
    }
}
