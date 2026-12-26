// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/shill_property_util.{h,cc}`.
//!
//! Differences from the C++:
//! - `base::FeatureList::IsEnabled` is global in C++. The feature list is a
//!   parameter here, so that the caller decides which flags are on.
//! - The encoding calls of `base::i18n` (`DetectEncoding`,
//!   `ConvertToUtf8AndNormalize`) use ICU, which is in no crate. They are the
//!   [`SsidEncodings`] trait, and the caller supplies it.
//! - `NetworkGuidId()` reads the global network state handler. The handler is a
//!   parameter here.
//! - Shill values that the C++ reads as strings are the names in
//!   [`crate::shill_constants`]. Those values were not compared with the shill
//!   header, which is not in the source tree.
//! - SSIDs and identifiers are `Vec<u8>`, since C++ strings may hold any bytes.
//! - Log lines are left out.

use ash_constants_s1::ash_features::WIFI_CONNECT_MAC_ADDRESS_RANDOMIZATION;
use chromeos_ash_s10::network_event_log::{network_guid_id, NetworkStateHandlerView};
use chromeos_components_s1::onc_utils::read_dictionary_from_json;
use chromium_base::feature::FeatureList;
use chromium_base::strings::{hex_decode, hex_encode, is_string_utf8};
use chromium_base::value::{Dict, Value};
use components_history_s1::network_ui_data::NetworkUIData;
use components_viz_s1::onc_constants::OncSource;

use crate::network_type_pattern::NetworkTypePattern;
use crate::shill_constants::{
    APN_PASSWORD_PROPERTY, COUNTRY_PROPERTY, EAP_CA_CERT_PEM_PROPERTY, EAP_CA_CERT_PROPERTY,
    EAP_PASSWORD_PROPERTY, EAP_PIN_PROPERTY, GUID_PROPERTY, HOST_PROPERTY,
    IKEV2_CA_CERT_PEM_PROPERTY, IKEV2_PSK_PROPERTY, L2TP_IPSEC_CA_CERT_PEM_PROPERTY,
    L2TP_IPSEC_PASSWORD_PROPERTY, L2TP_IPSEC_PIN_PROPERTY, L2TP_IPSEC_PSK_PROPERTY, MODE_PROPERTY,
    NAME_PROPERTY, ONC_SOURCE_DEVICE_POLICY, ONC_SOURCE_NONE, ONC_SOURCE_PROPERTY,
    ONC_SOURCE_UNKNOWN, ONC_SOURCE_USER_IMPORT, ONC_SOURCE_USER_POLICY,
    OPENVPN_AUTH_USER_PASS_PROPERTY, OPENVPN_CA_CERT_PEM_PROPERTY, OPENVPN_EXTRA_CERT_PEM_PROPERTY,
    OPENVPN_OTP_PROPERTY, OPENVPN_PASSWORD_PROPERTY, OPENVPN_PIN_PROPERTY,
    OPENVPN_TLS_AUTH_CONTENTS_PROPERTY, PASSPHRASE_PROPERTY, PROVIDER_HOST_PROPERTY,
    PROVIDER_PROPERTY, PROVIDER_TYPE_PROPERTY, SECURITY_CLASS_PROPERTY, TYPE_CELLULAR,
    TYPE_ETHERNET, TYPE_ETHERNET_EAP, TYPE_PROPERTY, TYPE_VPN, TYPE_WIFI, UI_DATA_PROPERTY,
    WIFI_HEX_SSID, WIFI_RANDOM_MAC_POLICY, WIFI_RANDOM_MAC_POLICY_HARDWARE,
    WIFI_RANDOM_MAC_POLICY_PERSISTENT_RANDOM, WIREGUARD_PEERS, WIREGUARD_PRIVATE_KEY,
};

/// The text encoding calls of `base/i18n` that the SSID code uses.
pub trait SsidEncodings {
    /// `base::DetectEncoding()`: the name of the detected encoding, or `None`.
    fn detect_encoding(&self, bytes: &[u8]) -> Option<String>;

    /// `base::ConvertToUtf8AndNormalize(bytes, encoding)`: the UTF-8 text, or
    /// `None` when the conversion fails.
    fn convert_to_utf8_and_normalize(&self, bytes: &[u8], encoding: &str) -> Option<String>;
}

/// The string value at `key`, or the empty string when it is missing or not a
/// string. This is `GetStringFromDictionary()`.
fn get_string_from_dictionary(dict: &Dict, key: &str) -> String {
    dict.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// `CopyStringFromDictionary()`. Copies a non-empty string value and returns
/// true, or returns false and copies nothing.
fn copy_string_from_dictionary(source: &Dict, key: &str, dest: &mut Dict) -> bool {
    match source.get(key).and_then(Value::as_str) {
        Some(string_value) if !string_value.is_empty() => {
            dest.insert(key.to_owned(), Value::String(string_value.to_owned()));
            true
        }
        _ => false,
    }
}

/// `ValidateUTF8()`. Each readable code point of at least 0x20 is kept. Control
/// characters, and bytes that are not readable UTF-8, become U+FFFD.
///
/// An invalid sequence is replaced by one U+FFFD per maximal invalid subpart,
/// as `String::from_utf8_lossy` does. ICU's `U8_NEXT` may split an invalid
/// sequence differently, so the number of replacement characters can differ.
pub fn validate_utf8(bytes: &[u8]) -> String {
    const REPLACEMENT_CHAR: char = '\u{FFFD}';
    let mut result = String::new();
    let mut rest = bytes;
    loop {
        match std::str::from_utf8(rest) {
            Ok(valid) => {
                push_validated(valid, &mut result);
                return result;
            }
            Err(error) => {
                let (valid, after_valid) = rest.split_at(error.valid_up_to());
                push_validated(std::str::from_utf8(valid).unwrap_or_default(), &mut result);
                result.push(REPLACEMENT_CHAR);
                // `error_len` is None only for a sequence that is cut off at the
                // end of the input, which ends the loop.
                let Some(skip) = error.error_len() else {
                    return result;
                };
                rest = after_valid.get(skip..).unwrap_or_default();
            }
        }
    }
}

/// Appends the characters of `text` that are not control characters. A control
/// character becomes U+FFFD.
fn push_validated(text: &str, result: &mut String) {
    const FIRST_NON_CONTROL_CHAR: char = '\u{20}';
    const REPLACEMENT_CHAR: char = '\u{FFFD}';
    for c in text.chars() {
        if c >= FIRST_NON_CONTROL_CHAR {
            result.push(c);
        } else {
            result.push(REPLACEMENT_CHAR);
        }
    }
}

/// `SetSSID()`: stores the SSID as hex in `WiFi.HexSSID`.
pub fn set_ssid(ssid: &[u8], properties: &mut Dict) {
    properties.insert(WIFI_HEX_SSID.to_owned(), Value::String(hex_encode(ssid)));
}

/// `GetSSIDFromProperties()`. Returns the SSID bytes. Sets `unknown_encoding` to
/// true when the SSID is not UTF-8 and its encoding is not known. In that case
/// the raw bytes are returned. `verbose_logging` only controls log lines, which
/// are not ported.
pub fn get_ssid_from_properties(
    properties: &Dict,
    _verbose_logging: bool,
    mut unknown_encoding: Option<&mut bool>,
    encodings: &dyn SsidEncodings,
) -> Vec<u8> {
    if let Some(unknown) = &mut unknown_encoding {
        **unknown = false;
    }
    let hex_ssid = get_string_from_dictionary(properties, WIFI_HEX_SSID);
    if hex_ssid.is_empty() {
        return Vec::new();
    }
    let Some(ssid) = hex_decode(&hex_ssid) else {
        return Vec::new();
    };
    if is_string_utf8(&ssid) {
        return ssid;
    }
    // Detect the encoding and convert to UTF-8. When detection fails, the country
    // code is the encoding.
    let encoding = encodings
        .detect_encoding(&ssid)
        .unwrap_or_else(|| get_string_from_dictionary(properties, COUNTRY_PROPERTY));
    if !encoding.is_empty() {
        if let Some(utf8_ssid) = encodings.convert_to_utf8_and_normalize(&ssid, &encoding) {
            return utf8_ssid.into_bytes();
        }
    }
    if let Some(unknown) = &mut unknown_encoding {
        **unknown = true;
    }
    ssid
}

/// `GetNetworkIdFromProperties()`.
pub fn get_network_id_from_properties(
    properties: &Dict,
    handler: Option<&dyn NetworkStateHandlerView>,
) -> String {
    if properties.is_empty() {
        return "EmptyProperties".to_owned();
    }
    let guid = get_string_from_dictionary(properties, GUID_PROPERTY);
    if !guid.is_empty() {
        return network_guid_id(handler, &guid);
    }
    let network_type = get_string_from_dictionary(properties, TYPE_PROPERTY);
    if !network_type.is_empty() {
        let security = get_string_from_dictionary(properties, SECURITY_CLASS_PROPERTY);
        if !security.is_empty() {
            return format!("{network_type}_{security}_unconfigured");
        }
    }
    "<Unconfigured Network>".to_owned()
}

/// `GetNameFromProperties()`. Returns the name bytes. For a Wi-Fi network this is
/// the SSID, unless the SSID is empty or its encoding is unknown.
pub fn get_name_from_properties(
    _service_path: &str,
    properties: &Dict,
    encodings: &dyn SsidEncodings,
) -> Vec<u8> {
    let name = get_string_from_dictionary(properties, NAME_PROPERTY);
    let validated_name = validate_utf8(name.as_bytes());
    let network_type = get_string_from_dictionary(properties, TYPE_PROPERTY);
    if network_type.is_empty() {
        return validated_name.into_bytes();
    }
    if !NetworkTypePattern::wifi().matches_type(&network_type) {
        return validated_name.into_bytes();
    }
    let mut unknown_ssid_encoding = false;
    let ssid = get_ssid_from_properties(
        properties,
        true,
        Some(&mut unknown_ssid_encoding),
        encodings,
    );
    // Use the validated name when the SSID is empty. If the SSID encoding is
    // unknown, the raw SSID is used only when the validated name is empty.
    if ssid.is_empty() || (unknown_ssid_encoding && !validated_name.is_empty()) {
        return validated_name.into_bytes();
    }
    ssid
}

/// `GetUIDataFromValue()`. An empty string gives empty UI data. A string that is
/// not a JSON dictionary gives `None`.
pub fn get_ui_data_from_value(ui_data_value: &Value) -> Option<Box<NetworkUIData>> {
    let ui_data_str = ui_data_value.as_str()?;
    if ui_data_str.is_empty() {
        return Some(Box::default());
    }
    let ui_data_dict = read_dictionary_from_json(ui_data_str)?;
    Some(Box::new(NetworkUIData::from_dict(&ui_data_dict)))
}

/// `GetUIDataFromProperties()`.
pub fn get_ui_data_from_properties(shill_dictionary: &Dict) -> Option<Box<NetworkUIData>> {
    let ui_data_value = shill_dictionary.get(UI_DATA_PROPERTY)?;
    get_ui_data_from_value(ui_data_value)
}

/// `SetUIDataAndSource()`. Stores the UI data as JSON and the ONC source name.
pub fn set_ui_data_and_source(ui_data: &NetworkUIData, shill_dictionary: &mut Dict) {
    shill_dictionary.insert(
        UI_DATA_PROPERTY.to_owned(),
        Value::String(ui_data.get_as_json()),
    );
    let source = match ui_data.onc_source() {
        OncSource::Unknown => ONC_SOURCE_UNKNOWN,
        OncSource::None => ONC_SOURCE_NONE,
        OncSource::UserImport => ONC_SOURCE_USER_IMPORT,
        OncSource::DevicePolicy => ONC_SOURCE_DEVICE_POLICY,
        OncSource::UserPolicy => ONC_SOURCE_USER_POLICY,
    };
    shill_dictionary.insert(
        ONC_SOURCE_PROPERTY.to_owned(),
        Value::String(source.to_owned()),
    );
}

/// `SetRandomMACPolicy()`. Only Wi-Fi services get a MAC policy.
///
/// With the feature off, the policy is Hardware. With it on, policy sources are
/// Hardware, and all other sources get Persistent-Random.
pub fn set_random_mac_policy(
    onc_source: OncSource,
    shill_dictionary: &mut Dict,
    features: &FeatureList,
) {
    let is_wifi = match shill_dictionary.get(TYPE_PROPERTY).and_then(Value::as_str) {
        Some(service_type) => service_type == TYPE_WIFI,
        None => {
            debug_assert!(false, "SetRandomMACPolicy: the dictionary has no type");
            return;
        }
    };
    if !is_wifi {
        // For non-Wi-Fi types, no MAC policy is set at all.
        return;
    }
    // If the feature is off, every MAC address policy is Hardware.
    if !features.is_enabled(&WIFI_CONNECT_MAC_ADDRESS_RANDOMIZATION) {
        shill_dictionary.insert(
            WIFI_RANDOM_MAC_POLICY.to_owned(),
            Value::String(WIFI_RANDOM_MAC_POLICY_HARDWARE.to_owned()),
        );
        return;
    }
    // Enterprise policies, and user import (which forces Hardware in experiments),
    // get Hardware.
    if matches!(
        onc_source,
        OncSource::DevicePolicy | OncSource::UserPolicy | OncSource::UserImport
    ) {
        shill_dictionary.insert(
            WIFI_RANDOM_MAC_POLICY.to_owned(),
            Value::String(WIFI_RANDOM_MAC_POLICY_HARDWARE.to_owned()),
        );
        return;
    }
    // In all other cases, the MAC is randomized per SSID and stays the same once
    // randomized.
    shill_dictionary.insert(
        WIFI_RANDOM_MAC_POLICY.to_owned(),
        Value::String(WIFI_RANDOM_MAC_POLICY_PERSISTENT_RANDOM.to_owned()),
    );
}

/// `CopyIdentifyingProperties()`. Copies the properties that identify a service
/// into `dest`. Returns false when a required property is missing or the type is
/// not supported.
///
/// Every copy runs, even after a failure, as in the C++ `&=` chain.
pub fn copy_identifying_properties(
    service_properties: &Dict,
    properties_read_from_shill: bool,
    dest: &mut Dict,
) -> bool {
    let mut success = true;
    // The GUID is optional.
    copy_string_from_dictionary(service_properties, GUID_PROPERTY, dest);
    let network_type = get_string_from_dictionary(service_properties, TYPE_PROPERTY);
    success &= !network_type.is_empty();
    dest.insert(
        TYPE_PROPERTY.to_owned(),
        Value::String(network_type.clone()),
    );
    if network_type == TYPE_WIFI {
        success &= copy_string_from_dictionary(service_properties, SECURITY_CLASS_PROPERTY, dest);
        success &= copy_string_from_dictionary(service_properties, WIFI_HEX_SSID, dest);
        success &= copy_string_from_dictionary(service_properties, MODE_PROPERTY, dest);
    } else if network_type == TYPE_VPN {
        success &= copy_string_from_dictionary(service_properties, NAME_PROPERTY, dest);
        // The VPN provider is read from the `Provider` dictionary when the
        // properties come from shill. It is written with the keys `Provider.Type`
        // and `Provider.Host`.
        let (vpn_provider_type, vpn_provider_host) = if properties_read_from_shill {
            let Some(provider_properties) = service_properties
                .get(PROVIDER_PROPERTY)
                .and_then(Value::as_dict)
            else {
                // Missing VPN provider dictionary.
                return false;
            };
            (
                get_string_from_dictionary(provider_properties, TYPE_PROPERTY),
                get_string_from_dictionary(provider_properties, HOST_PROPERTY),
            )
        } else {
            (
                get_string_from_dictionary(service_properties, PROVIDER_TYPE_PROPERTY),
                get_string_from_dictionary(service_properties, PROVIDER_HOST_PROPERTY),
            )
        };
        success &= !vpn_provider_type.is_empty();
        dest.insert(
            PROVIDER_TYPE_PROPERTY.to_owned(),
            Value::String(vpn_provider_type),
        );
        success &= !vpn_provider_host.is_empty();
        dest.insert(
            PROVIDER_HOST_PROPERTY.to_owned(),
            Value::String(vpn_provider_host),
        );
    } else if network_type == TYPE_ETHERNET
        || network_type == TYPE_ETHERNET_EAP
        || network_type == TYPE_CELLULAR
    {
        // Ethernet, EthernetEAP and Cellular have no more identifying properties.
    } else {
        // Unsupported network type.
        success = false;
    }
    success
}

/// `DoIdentifyingPropertiesMatch()`. True when both dictionaries have the same
/// identifying properties.
pub fn do_identifying_properties_match(new_properties: &Dict, old_properties: &Dict) -> bool {
    let mut new_identifying = Dict::new();
    if !copy_identifying_properties(new_properties, false, &mut new_identifying) {
        return false;
    }
    let mut old_identifying = Dict::new();
    if !copy_identifying_properties(old_properties, true, &mut old_identifying) {
        return false;
    }
    new_identifying == old_identifying
}

/// The shill properties that must not be logged, because they hold credentials
/// or certificates.
const SKIP_PROPERTIES: [&str; 22] = [
    APN_PASSWORD_PROPERTY,
    EAP_CA_CERT_PEM_PROPERTY,
    EAP_CA_CERT_PROPERTY,
    EAP_PASSWORD_PROPERTY,
    EAP_PIN_PROPERTY,
    IKEV2_CA_CERT_PEM_PROPERTY,
    IKEV2_PSK_PROPERTY,
    L2TP_IPSEC_CA_CERT_PEM_PROPERTY,
    L2TP_IPSEC_PASSWORD_PROPERTY,
    L2TP_IPSEC_PIN_PROPERTY,
    L2TP_IPSEC_PSK_PROPERTY,
    OPENVPN_AUTH_USER_PASS_PROPERTY,
    OPENVPN_CA_CERT_PEM_PROPERTY,
    OPENVPN_EXTRA_CERT_PEM_PROPERTY,
    OPENVPN_OTP_PROPERTY,
    OPENVPN_PASSWORD_PROPERTY,
    OPENVPN_PIN_PROPERTY,
    OPENVPN_TLS_AUTH_CONTENTS_PROPERTY,
    PASSPHRASE_PROPERTY,
    UI_DATA_PROPERTY,
    WIREGUARD_PEERS,
    WIREGUARD_PRIVATE_KEY,
];

/// `IsLoggableShillProperty()`. False for the credential properties.
pub fn is_loggable_shill_property(key: &str) -> bool {
    !SKIP_PROPERTIES.contains(&key)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The policy that `set_random_mac_policy` gives a Wi-Fi service, with the
    /// MAC randomization feature set to `feature_enabled`.
    fn policy_from_source(source: OncSource, feature_enabled: bool) -> String {
        let mut dictionary = Dict::new();
        dictionary.insert(
            TYPE_PROPERTY.to_owned(),
            Value::String(TYPE_WIFI.to_owned()),
        );
        let mut features = FeatureList::default();
        features.set_enabled(&WIFI_CONNECT_MAC_ADDRESS_RANDOMIZATION, feature_enabled);
        set_random_mac_policy(source, &mut dictionary, &features);
        dictionary
            .get(WIFI_RANDOM_MAC_POLICY)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    }

    #[test]
    fn mac_randomization_off() {
        assert_eq!(
            policy_from_source(OncSource::DevicePolicy, false),
            WIFI_RANDOM_MAC_POLICY_HARDWARE
        );
        assert_eq!(
            policy_from_source(OncSource::UserPolicy, false),
            WIFI_RANDOM_MAC_POLICY_HARDWARE
        );
        assert_eq!(
            policy_from_source(OncSource::UserImport, false),
            WIFI_RANDOM_MAC_POLICY_HARDWARE
        );
        assert_eq!(
            policy_from_source(OncSource::None, false),
            WIFI_RANDOM_MAC_POLICY_HARDWARE
        );
        assert_eq!(
            policy_from_source(OncSource::Unknown, false),
            WIFI_RANDOM_MAC_POLICY_HARDWARE
        );
    }

    #[test]
    fn is_loggable_shill_property_test() {
        assert!(is_loggable_shill_property(PROVIDER_HOST_PROPERTY));
        assert!(is_loggable_shill_property(TYPE_PROPERTY));
        assert!(!is_loggable_shill_property(EAP_PASSWORD_PROPERTY));
        assert!(!is_loggable_shill_property(L2TP_IPSEC_PSK_PROPERTY));
        assert!(!is_loggable_shill_property(OPENVPN_PASSWORD_PROPERTY));
        assert!(!is_loggable_shill_property(IKEV2_PSK_PROPERTY));
        assert!(!is_loggable_shill_property(IKEV2_CA_CERT_PEM_PROPERTY));
        assert!(!is_loggable_shill_property(WIREGUARD_PRIVATE_KEY));
        assert!(!is_loggable_shill_property(WIREGUARD_PEERS));
    }

    #[test]
    fn mac_randomization_on() {
        assert_eq!(
            policy_from_source(OncSource::DevicePolicy, true),
            WIFI_RANDOM_MAC_POLICY_HARDWARE
        );
        assert_eq!(
            policy_from_source(OncSource::UserPolicy, true),
            WIFI_RANDOM_MAC_POLICY_HARDWARE
        );
        assert_eq!(
            policy_from_source(OncSource::UserImport, true),
            WIFI_RANDOM_MAC_POLICY_HARDWARE
        );
        assert_eq!(
            policy_from_source(OncSource::None, true),
            WIFI_RANDOM_MAC_POLICY_PERSISTENT_RANDOM
        );
        assert_eq!(
            policy_from_source(OncSource::Unknown, true),
            WIFI_RANDOM_MAC_POLICY_PERSISTENT_RANDOM
        );
    }
}
