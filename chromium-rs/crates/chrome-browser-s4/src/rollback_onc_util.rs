// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/net/rollback_network_config/rollback_onc_util.{h,cc}`.
//!
//! Rollback-specific functions for managed and non-managed ONC configurations
//! of Wi-Fi and Ethernet. The functions do not validate the ONC format: they
//! are for input that has been validated, such as configurations from Chrome.
//!
//! The C++ `base::DictValue` is `chromium_base::value::Dict`, a map of strings
//! to [`Value`]s. The `CHECK`s of the C++ are `panic!`s here, and `NOTREACHED`
//! is a `panic!` too.

use chromium_base::value::{Dict, Value};
use components_viz_s1::onc_constants::{
    client_cert, eap, ethernet, network_config, network_type, wifi, AUGMENTATION_ACTIVE_EXTENSION,
    AUGMENTATION_ACTIVE_SETTING, AUGMENTATION_DEVICE_EDITABLE, AUGMENTATION_DEVICE_POLICY,
    AUGMENTATION_EFFECTIVE_SETTING, AUGMENTATION_SHARED_SETTING, AUGMENTATION_USER_EDITABLE,
    AUGMENTATION_USER_POLICY, AUGMENTATION_USER_SETTING,
};

/// The augmentation keys that `ManagedOncCollapseToActive` removes, in the order
/// of the C++ `kAugmentationKeys`.
const AUGMENTATION_KEYS: [&str; 9] = [
    AUGMENTATION_ACTIVE_SETTING,
    AUGMENTATION_EFFECTIVE_SETTING,
    AUGMENTATION_USER_POLICY,
    AUGMENTATION_DEVICE_POLICY,
    AUGMENTATION_USER_SETTING,
    AUGMENTATION_SHARED_SETTING,
    AUGMENTATION_USER_EDITABLE,
    AUGMENTATION_DEVICE_EDITABLE,
    AUGMENTATION_ACTIVE_EXTENSION,
];

/// A `CHECK` of the C++: returns the value, or fails.
///
/// # Panics
///
/// When `value` is `None`.
fn check<T>(value: Option<T>, what: &str) -> T {
    match value {
        Some(value) => value,
        None => panic!("CHECK failed: {what}"),
    }
}

/// `FindStr`: the string value of `key`, if there is one.
fn find_str<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

/// `FindDict`: the dictionary value of `key`, if there is one.
fn find_dict<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    dict.get(key).and_then(Value::as_dict)
}

/// `FindBool`: the bool value of `key`, if there is one.
fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
    dict.get(key).and_then(Value::as_bool)
}

/// `FindDict` on a mutable dictionary.
fn find_dict_mut<'a>(dict: &'a mut Dict, key: &str) -> Option<&'a mut Dict> {
    dict.get_mut(key).and_then(Value::as_dict_mut)
}

/// Returns the value of the given key. Fails if no string value exists for it.
///
/// # Panics
///
/// When `network` has no string value for `key`.
pub fn get_string_value(network: &Dict, key: &str) -> String {
    check(find_str(network, key), "GetStringValue").to_owned()
}

/// Returns the value of the given key. Fails if no bool value exists for it.
///
/// # Panics
///
/// When `network` has no bool value for `key`.
pub fn get_bool_value(network: &Dict, key: &str) -> bool {
    check(find_bool(network, key), "GetBoolValue")
}

/// `ManagedOncCollapseToActive`: collapses a managed ONC value to the values
/// that are marked as the active configuration. Values that are not split into
/// managed dictionaries are kept. A value that is not a dictionary is returned
/// as it is.
pub fn managed_onc_collapse_to_active(network: &mut Value) {
    let active = match network.as_dict() {
        Some(network_dict) => network_dict.get(AUGMENTATION_ACTIVE_SETTING).cloned(),
        None => return,
    };
    if let Some(active) = active {
        *network = active;
        return;
    }
    let Some(network_dict) = network.as_dict_mut() else {
        return;
    };
    let mut empty_dictionaries = Vec::new();
    for (key, property) in network_dict.iter_mut() {
        managed_onc_collapse_to_active(property);
        if property.as_dict().is_some_and(Dict::is_empty) {
            empty_dictionaries.push(key.clone());
        }
    }
    for key in &empty_dictionaries {
        network_dict.remove(key);
    }
    for key in AUGMENTATION_KEYS {
        network_dict.remove(key);
    }
}

/// `ManagedOncCollapseToUiData`: collapses a managed ONC value to the values
/// that are marked as shared setting. Values that are not split into managed
/// dictionaries are discarded. This is the part that shill saves as UI data.
///
/// # Panics
///
/// When `network` is not a dictionary, and it has to be one to continue.
pub fn managed_onc_collapse_to_ui_data(network: &mut Value) {
    let shared = check(network.as_dict(), "GetDict")
        .get(AUGMENTATION_SHARED_SETTING)
        .cloned();
    if let Some(shared) = shared {
        *network = shared;
        return;
    }
    let network_dict = check(network.as_dict_mut(), "GetDict");
    let mut to_remove = Vec::new();
    for (key, property) in network_dict.iter_mut() {
        if property.as_dict().is_none() {
            to_remove.push(key.clone());
        } else {
            // The call below may change the type of `property`, so it is
            // checked again afterwards.
            managed_onc_collapse_to_ui_data(property);
            if property.as_dict().is_some_and(Dict::is_empty) {
                to_remove.push(key.clone());
            }
        }
    }
    for key in &to_remove {
        network_dict.remove(key);
    }
}

/// `OncGetWiFi` on a dictionary that has a Wi-Fi entry.
fn onc_get_wifi(network: &Dict) -> &Dict {
    check(find_dict(network, network_config::WI_FI), "OncGetWiFi")
}

/// `OncGetWiFi` for changing the dictionary.
fn onc_get_wifi_mut(network: &mut Dict) -> &mut Dict {
    check(find_dict_mut(network, network_config::WI_FI), "OncGetWiFi")
}

/// `OncGetEthernet` on a dictionary that has an Ethernet entry.
fn onc_get_ethernet(network: &Dict) -> &Dict {
    check(
        find_dict(network, network_config::ETHERNET),
        "OncGetEthernet",
    )
}

/// `OncGetEthernet` for changing the dictionary.
fn onc_get_ethernet_mut(network: &mut Dict) -> &mut Dict {
    check(
        find_dict_mut(network, network_config::ETHERNET),
        "OncGetEthernet",
    )
}

/// `OncGetEap`: the EAP entry of a Wi-Fi or Ethernet dictionary.
///
/// # Panics
///
/// When `network` is neither Wi-Fi nor Ethernet, or has no EAP entry.
fn onc_get_eap(network: &Dict) -> &Dict {
    if onc_is_wifi(network) {
        let wifi = onc_get_wifi(network);
        return check(find_dict(wifi, wifi::EAP), "OncGetEap (Wi-Fi)");
    }
    if onc_is_ethernet(network) {
        let ethernet = onc_get_ethernet(network);
        return check(find_dict(ethernet, ethernet::EAP), "OncGetEap (Ethernet)");
    }
    panic!("NOTREACHED: OncGetEap on a network that is neither Wi-Fi nor Ethernet");
}

/// `OncGetEap` for changing the dictionary.
///
/// # Panics
///
/// As [`onc_get_eap`].
fn onc_get_eap_mut(network: &mut Dict) -> &mut Dict {
    if onc_is_wifi(network) {
        let wifi = onc_get_wifi_mut(network);
        return check(find_dict_mut(wifi, wifi::EAP), "OncGetEap (Wi-Fi)");
    }
    if onc_is_ethernet(network) {
        let ethernet = onc_get_ethernet_mut(network);
        return check(
            find_dict_mut(ethernet, ethernet::EAP),
            "OncGetEap (Ethernet)",
        );
    }
    panic!("NOTREACHED: OncGetEap on a network that is neither Wi-Fi nor Ethernet");
}

/// `ManagedOncCreatePasswordDict`: the managed value of a password, with the
/// source of the network.
fn managed_onc_create_password_dict(network: &Dict, password: &str) -> Dict {
    let mut source = AUGMENTATION_DEVICE_POLICY;
    if onc_is_source_device(network) {
        source = AUGMENTATION_SHARED_SETTING;
    }
    let mut dict = Dict::new();
    dict.insert(
        AUGMENTATION_ACTIVE_SETTING.to_owned(),
        Value::String(password.to_owned()),
    );
    dict.insert(
        AUGMENTATION_EFFECTIVE_SETTING.to_owned(),
        Value::String(source.to_owned()),
    );
    dict.insert(source.to_owned(), Value::String(password.to_owned()));
    dict
}

/// `ManagedOncWiFiSetPskPassword`: sets the PSK password of a managed ONC
/// dictionary as device or policy configured, depending on the source.
///
/// # Panics
///
/// When `network` has no Wi-Fi entry, or its type or source is missing.
pub fn managed_onc_wifi_set_psk_password(network: &mut Dict, password: &str) {
    let _ = onc_get_wifi(network);
    let value = managed_onc_create_password_dict(network, password);
    onc_get_wifi_mut(network).insert(wifi::PASSPHRASE.to_owned(), Value::Dict(value));
}

/// `ManagedOncSetEapPassword`: sets the EAP password of a managed ONC
/// dictionary as device or policy configured, depending on the source.
///
/// # Panics
///
/// As [`onc_get_eap`], and when the type or source of `network` is missing.
pub fn managed_onc_set_eap_password(network: &mut Dict, password: &str) {
    let _ = onc_get_eap(network);
    let value = managed_onc_create_password_dict(network, password);
    onc_get_eap_mut(network).insert(eap::PASSWORD.to_owned(), Value::Dict(value));
}

/// `OncIsWiFi`: whether the network is of the Wi-Fi type.
///
/// # Panics
///
/// When `network` has no type.
pub fn onc_is_wifi(network: &Dict) -> bool {
    get_string_value(network, network_config::TYPE) == network_type::WI_FI
}

/// `OncIsEthernet`: whether the network is of the Ethernet type.
///
/// # Panics
///
/// When `network` has no type.
pub fn onc_is_ethernet(network: &Dict) -> bool {
    get_string_value(network, network_config::TYPE) == network_type::ETHERNET
}

/// `OncIsSourceDevicePolicy`.
///
/// # Panics
///
/// When `network` has no source.
pub fn onc_is_source_device_policy(network: &Dict) -> bool {
    get_string_value(network, network_config::SOURCE) == network_config::SOURCE_DEVICE_POLICY
}

/// `OncIsSourceDevice`.
///
/// # Panics
///
/// When `network` has no source.
pub fn onc_is_source_device(network: &Dict) -> bool {
    get_string_value(network, network_config::SOURCE) == network_config::SOURCE_DEVICE
}

/// `OncHasNoSecurity`: whether the network has no security. False for a
/// network that is neither Wi-Fi nor Ethernet.
///
/// # Panics
///
/// As [`onc_wifi_get_security`] and [`onc_ethernet_get_authentication`].
pub fn onc_has_no_security(network: &Dict) -> bool {
    if onc_is_wifi(network) {
        return onc_wifi_get_security(network) == wifi::SECURITY_NONE;
    }
    if onc_is_ethernet(network) {
        return onc_ethernet_get_authentication(network) == ethernet::AUTHENTICATION_NONE;
    }
    false
}

/// `OncIsEap`: whether the network is of a type that requires an EAP entry.
///
/// # Panics
///
/// As [`onc_wifi_get_security`] and [`onc_ethernet_get_authentication`].
pub fn onc_is_eap(network: &Dict) -> bool {
    if onc_is_wifi(network) {
        let security_type = onc_wifi_get_security(network);
        return security_type == wifi::WEP_8021X || security_type == wifi::WPA_EAP;
    }
    if onc_is_ethernet(network) {
        let authentication_type = onc_ethernet_get_authentication(network);
        return authentication_type == ethernet::_8021X;
    }
    false
}

/// `OncHasEapConfiguration`: whether the dictionary has an EAP entry.
///
/// # Panics
///
/// When `network` has no type.
pub fn onc_has_eap_configuration(network: &Dict) -> bool {
    if onc_is_wifi(network) {
        let wifi = onc_get_wifi(network);
        return find_dict(wifi, wifi::EAP).is_some();
    }
    if onc_is_ethernet(network) {
        let ethernet = onc_get_ethernet(network);
        return find_dict(ethernet, ethernet::EAP).is_some();
    }
    false
}

/// `OncIsEapWithoutClientCertificate`: whether the network is EAP and of a
/// type that does not require a client certificate.
///
/// # Panics
///
/// As [`onc_is_eap`] and [`onc_eap_requires_client_certificate`].
pub fn onc_is_eap_without_client_certificate(network: &Dict) -> bool {
    onc_is_eap(network) && !onc_eap_requires_client_certificate(network)
}

/// `OncGetEapIdentity`.
///
/// # Panics
///
/// As [`onc_get_eap`].
pub fn onc_get_eap_identity(network: &Dict) -> String {
    get_string_value(onc_get_eap(network), eap::IDENTITY)
}

/// `OncGetEapInner`.
///
/// # Panics
///
/// As [`onc_get_eap`].
pub fn onc_get_eap_inner(network: &Dict) -> String {
    get_string_value(onc_get_eap(network), eap::INNER)
}

/// `OncGetEapOuter`.
///
/// # Panics
///
/// As [`onc_get_eap`].
pub fn onc_get_eap_outer(network: &Dict) -> String {
    get_string_value(onc_get_eap(network), eap::OUTER)
}

/// `OncGetEapSaveCredentials`.
///
/// # Panics
///
/// As [`onc_get_eap`].
pub fn onc_get_eap_save_credentials(network: &Dict) -> bool {
    get_bool_value(onc_get_eap(network), eap::SAVE_CREDENTIALS)
}

/// `OncGetEapPassword`.
///
/// # Panics
///
/// As [`onc_get_eap`].
pub fn onc_get_eap_password(network: &Dict) -> String {
    get_string_value(onc_get_eap(network), eap::PASSWORD)
}

/// `OncGetEapClientCertType`.
///
/// # Panics
///
/// As [`onc_get_eap`].
pub fn onc_get_eap_client_cert_type(network: &Dict) -> String {
    get_string_value(onc_get_eap(network), client_cert::CLIENT_CERT_TYPE)
}

/// `OncGetEapClientCertPKCS11Id`.
///
/// # Panics
///
/// As [`onc_get_eap`].
pub fn onc_get_eap_client_cert_pkcs11_id(network: &Dict) -> String {
    get_string_value(onc_get_eap(network), client_cert::CLIENT_CERT_PKCS11_ID)
}

/// `OncEapRequiresClientCertificate`: whether the EAP network is of a type that
/// may require a client certificate. Only EAP-TLS is checked, the only type
/// for which the UI lets a user configure a client certificate.
///
/// # Panics
///
/// As [`onc_get_eap_outer`].
pub fn onc_eap_requires_client_certificate(network: &Dict) -> bool {
    onc_get_eap_outer(network) == eap::EAP_TLS
}

/// `OncSetEapPassword`: sets the EAP password as a plain string.
///
/// # Panics
///
/// As [`onc_get_eap`].
pub fn onc_set_eap_password(network: &mut Dict, password: &str) {
    onc_get_eap_mut(network).insert(eap::PASSWORD.to_owned(), Value::String(password.to_owned()));
}

/// `OncWiFiGetSecurity`.
///
/// # Panics
///
/// When `network` has no Wi-Fi entry or no security value.
pub fn onc_wifi_get_security(network: &Dict) -> String {
    get_string_value(onc_get_wifi(network), wifi::SECURITY)
}

/// `OncWiFiGetPassword`.
///
/// # Panics
///
/// When `network` has no Wi-Fi entry or no passphrase.
pub fn onc_wifi_get_password(network: &Dict) -> String {
    get_string_value(onc_get_wifi(network), wifi::PASSPHRASE)
}

/// `OncWiFiIsPsk`: whether the Wi-Fi network uses a pre-shared key.
///
/// # Panics
///
/// As [`onc_wifi_get_security`].
pub fn onc_wifi_is_psk(network: &Dict) -> bool {
    let security_type = onc_wifi_get_security(network);
    security_type == wifi::WEP_PSK
        || security_type == wifi::WPA_PSK
        || security_type == wifi::WPA2_PSK
}

/// `OncWiFiSetPskPassword`: sets the passphrase as a plain string.
///
/// # Panics
///
/// When `network` has no Wi-Fi entry.
pub fn onc_wifi_set_psk_password(network: &mut Dict, password: &str) {
    onc_get_wifi_mut(network).insert(
        wifi::PASSPHRASE.to_owned(),
        Value::String(password.to_owned()),
    );
}

/// `OncEthernetGetAuthentication`.
///
/// # Panics
///
/// When `network` has no Ethernet entry or no authentication value.
pub fn onc_ethernet_get_authentication(network: &Dict) -> String {
    get_string_value(onc_get_ethernet(network), ethernet::AUTHENTICATION)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Wi-Fi network dictionary with the given security and source.
    fn wifi_network(security: &str, source: &str) -> Dict {
        let mut wifi = Dict::new();
        wifi.insert(
            wifi::SECURITY.to_owned(),
            Value::String(security.to_owned()),
        );
        wifi.insert(wifi::PASSPHRASE.to_owned(), Value::String("pw".to_owned()));
        let mut network = Dict::new();
        network.insert(
            network_config::TYPE.to_owned(),
            Value::String(network_type::WI_FI.to_owned()),
        );
        network.insert(
            network_config::SOURCE.to_owned(),
            Value::String(source.to_owned()),
        );
        network.insert(network_config::WI_FI.to_owned(), Value::Dict(wifi));
        network
    }

    #[test]
    fn get_string_value_returns_the_string() {
        let network = wifi_network(wifi::WPA_PSK, network_config::SOURCE_USER);
        assert_eq!(
            get_string_value(&network, network_config::TYPE),
            network_type::WI_FI
        );
    }

    #[test]
    #[should_panic(expected = "GetStringValue")]
    fn get_string_value_fails_without_a_string() {
        let network = Dict::new();
        let _ = get_string_value(&network, network_config::TYPE);
    }

    #[test]
    fn get_bool_value_returns_the_bool() {
        let mut dict = Dict::new();
        dict.insert("flag".to_owned(), Value::Bool(true));
        assert!(get_bool_value(&dict, "flag"));
    }

    #[test]
    #[should_panic(expected = "GetBoolValue")]
    fn get_bool_value_fails_for_a_string() {
        let mut dict = Dict::new();
        dict.insert("flag".to_owned(), Value::String("true".to_owned()));
        let _ = get_bool_value(&dict, "flag");
    }

    #[test]
    fn wifi_type_and_source_are_recognized() {
        let network = wifi_network(wifi::WPA_PSK, network_config::SOURCE_DEVICE);
        assert!(onc_is_wifi(&network));
        assert!(!onc_is_ethernet(&network));
        assert!(onc_is_source_device(&network));
        assert!(!onc_is_source_device_policy(&network));
    }

    #[test]
    fn ethernet_type_is_recognized() {
        let mut network = Dict::new();
        network.insert(
            network_config::TYPE.to_owned(),
            Value::String(network_type::ETHERNET.to_owned()),
        );
        assert!(onc_is_ethernet(&network));
        assert!(!onc_is_wifi(&network));
    }

    #[test]
    fn wifi_security_and_psk() {
        let network = wifi_network(wifi::WPA_PSK, network_config::SOURCE_USER);
        assert_eq!(onc_wifi_get_security(&network), wifi::WPA_PSK);
        assert_eq!(onc_wifi_get_password(&network), "pw");
        assert!(onc_wifi_is_psk(&network));
        assert!(!onc_has_no_security(&network));
        assert!(!onc_is_eap(&network));
        assert!(!onc_has_eap_configuration(&network));
    }

    #[test]
    fn open_wifi_has_no_security() {
        let network = wifi_network(wifi::SECURITY_NONE, network_config::SOURCE_USER);
        assert!(onc_has_no_security(&network));
        assert!(!onc_wifi_is_psk(&network));
    }

    #[test]
    fn wep_8021x_is_eap() {
        let network = wifi_network(wifi::WEP_8021X, network_config::SOURCE_USER);
        assert!(onc_is_eap(&network));
        assert!(!onc_wifi_is_psk(&network));
    }

    #[test]
    fn set_psk_password_stores_a_plain_string() {
        let mut network = wifi_network(wifi::WPA_PSK, network_config::SOURCE_USER);
        onc_wifi_set_psk_password(&mut network, "secret");
        assert_eq!(onc_wifi_get_password(&network), "secret");
    }

    #[test]
    fn managed_psk_password_uses_the_shared_setting_for_device_sources() {
        let mut network = wifi_network(wifi::WPA_PSK, network_config::SOURCE_DEVICE);
        managed_onc_wifi_set_psk_password(&mut network, "managed");
        let wifi = find_dict(&network, network_config::WI_FI).expect("Wi-Fi entry");
        let passphrase = find_dict(wifi, wifi::PASSPHRASE).expect("passphrase dictionary");
        assert_eq!(
            find_str(passphrase, AUGMENTATION_EFFECTIVE_SETTING),
            Some(AUGMENTATION_SHARED_SETTING)
        );
        assert_eq!(
            find_str(passphrase, AUGMENTATION_ACTIVE_SETTING),
            Some("managed")
        );
        assert_eq!(
            find_str(passphrase, AUGMENTATION_SHARED_SETTING),
            Some("managed")
        );
    }

    #[test]
    fn managed_psk_password_uses_device_policy_for_other_sources() {
        let mut network = wifi_network(wifi::WPA_PSK, network_config::SOURCE_USER_POLICY);
        managed_onc_wifi_set_psk_password(&mut network, "managed");
        let wifi = find_dict(&network, network_config::WI_FI).expect("Wi-Fi entry");
        let passphrase = find_dict(wifi, wifi::PASSPHRASE).expect("passphrase dictionary");
        assert_eq!(
            find_str(passphrase, AUGMENTATION_EFFECTIVE_SETTING),
            Some(AUGMENTATION_DEVICE_POLICY)
        );
        assert_eq!(
            find_str(passphrase, AUGMENTATION_DEVICE_POLICY),
            Some("managed")
        );
    }

    #[test]
    fn collapse_to_active_takes_the_active_setting() {
        let mut active = Dict::new();
        active.insert("x".to_owned(), Value::Int(1));
        let mut property = Dict::new();
        property.insert(
            AUGMENTATION_ACTIVE_SETTING.to_owned(),
            Value::Dict(active.clone()),
        );
        property.insert(AUGMENTATION_USER_SETTING.to_owned(), Value::Int(2));
        let mut network = Value::Dict(Dict::new());
        if let Some(dict) = network.as_dict_mut() {
            dict.insert("Name".to_owned(), Value::Dict(property));
        }
        managed_onc_collapse_to_active(&mut network);
        let dict = network.as_dict().expect("dictionary");
        assert_eq!(dict.get("Name"), Some(&Value::Dict(active)));
    }

    #[test]
    fn collapse_to_active_removes_augmentation_keys_and_empty_dictionaries() {
        let mut network = Dict::new();
        network.insert(
            AUGMENTATION_USER_POLICY.to_owned(),
            Value::String("policy".to_owned()),
        );
        network.insert("Kept".to_owned(), Value::Int(5));
        network.insert("Empty".to_owned(), Value::Dict(Dict::new()));
        let mut value = Value::Dict(network);
        managed_onc_collapse_to_active(&mut value);
        let dict = value.as_dict().expect("dictionary");
        assert_eq!(dict.get("Kept"), Some(&Value::Int(5)));
        assert!(!dict.contains_key("Empty"));
        assert!(!dict.contains_key(AUGMENTATION_USER_POLICY));
    }

    #[test]
    fn collapse_to_active_keeps_a_non_dictionary_value() {
        let mut value = Value::Int(3);
        managed_onc_collapse_to_active(&mut value);
        assert_eq!(value, Value::Int(3));
    }

    #[test]
    fn collapse_to_ui_data_takes_the_shared_setting() {
        let mut shared = Dict::new();
        shared.insert("y".to_owned(), Value::Bool(true));
        let mut value = Value::Dict(Dict::new());
        if let Some(dict) = value.as_dict_mut() {
            dict.insert(
                AUGMENTATION_SHARED_SETTING.to_owned(),
                Value::Dict(shared.clone()),
            );
            dict.insert("Other".to_owned(), Value::Int(1));
        }
        managed_onc_collapse_to_ui_data(&mut value);
        assert_eq!(value, Value::Dict(shared));
    }

    #[test]
    fn collapse_to_ui_data_discards_values_that_are_not_split() {
        let mut network = Dict::new();
        network.insert("Plain".to_owned(), Value::Int(4));
        let mut nested = Dict::new();
        nested.insert("Plain".to_owned(), Value::Int(4));
        network.insert("Nested".to_owned(), Value::Dict(nested));
        let mut value = Value::Dict(network);
        managed_onc_collapse_to_ui_data(&mut value);
        assert_eq!(value, Value::Dict(Dict::new()));
    }

    #[test]
    fn collapse_to_ui_data_keeps_a_nested_split_dictionary() {
        let mut shared_nested = Dict::new();
        shared_nested.insert("Z".to_owned(), Value::Int(9));
        let mut nested = Dict::new();
        nested.insert(
            AUGMENTATION_SHARED_SETTING.to_owned(),
            Value::Dict(shared_nested.clone()),
        );
        let mut network = Dict::new();
        network.insert("Nested".to_owned(), Value::Dict(nested));
        let mut value = Value::Dict(network);
        managed_onc_collapse_to_ui_data(&mut value);
        let dict = value.as_dict().expect("dictionary");
        assert_eq!(dict.get("Nested"), Some(&Value::Dict(shared_nested)));
    }

    #[test]
    fn ethernet_authentication_is_read() {
        let mut ethernet = Dict::new();
        ethernet.insert(
            ethernet::AUTHENTICATION.to_owned(),
            Value::String(ethernet::_8021X.to_owned()),
        );
        let mut network = Dict::new();
        network.insert(
            network_config::TYPE.to_owned(),
            Value::String(network_type::ETHERNET.to_owned()),
        );
        network.insert(network_config::ETHERNET.to_owned(), Value::Dict(ethernet));
        assert_eq!(onc_ethernet_get_authentication(&network), ethernet::_8021X);
        assert!(onc_is_eap(&network));
        assert!(!onc_has_no_security(&network));
    }
}
