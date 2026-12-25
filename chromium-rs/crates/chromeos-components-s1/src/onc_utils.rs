// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for ONC objects, from `chromeos/components/onc/onc_utils.h` and
//! `onc_utils.cc`.
//!
//! The functions work on `Dict` and `List` values of `chromium_base::value`.
//! Where the C++ modifies an object in place, the Rust function takes `&mut`.
//!
//! Functions that need code from other components take it as a trait that
//! the caller supplies: [`VariableExpander`] for the placeholder expansion and
//! [`CertificateCodec`] for the PEM and DER conversions of BoringSSL and `net`.

use std::collections::BTreeMap;

use chromium_base::strings::{base64_decode, hex_encode};
use chromium_base::value::{Dict, List, Value};
use components_viz_s1::onc_constants::{self as onc, OncSource};
use third_party_api::crypto::{Digest, HashKind};

use crate::onc_signature::{
    get_field_signature, OncValueSignature, CELLULAR_SIGNATURE, CERTIFICATE_PATTERN_SIGNATURE,
    EAP_SIGNATURE, IPSEC_SIGNATURE, ISSUER_SUBJECT_PATTERN_SIGNATURE, L2TP_SIGNATURE,
    NETWORK_CONFIGURATION_SIGNATURE, OPENVPN_SIGNATURE, WIFI_SIGNATURE,
};

/// Replaces the placeholders in a string. Stands in for the C++
/// `VariableExpander` class, whose header is not in this crate.
pub trait VariableExpander {
    /// Expands the placeholders of `value` in place.
    fn expand_string(&self, value: &mut String);
}

/// The certificate conversions of BoringSSL and `net`, which are not ported.
pub trait CertificateCodec {
    /// `bssl::PEMTokenizer`: returns the decoded data of the first PEM block
    /// whose header is one of `headers`. Returns `None` if there is no such
    /// block.
    fn pem_tokenizer_data(&self, pem: &str, headers: &[&str]) -> Option<Vec<u8>>;

    /// `net::X509Certificate::GetPEMEncodedFromDER`. Returns `None` on failure.
    fn pem_encoded_from_der(&self, der: &[u8]) -> Option<String>;
}

/// PEM text of server and authority certificates, by GUID.
pub type CertPemsByGuidMap = BTreeMap<String, String>;

/// The admin-provided APN dictionaries, by APN ID. Each ID is kept once: the
/// first dictionary with that ID wins, as with `std::map::emplace`.
pub type IdToApnMap<'a> = BTreeMap<String, &'a Dict>;

/// The parts of an encrypted ONC configuration that are needed to decrypt it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnpackedMessage {
    pub salt: Vec<u8>,
    pub iv: [u8; 16],
    pub ciphertext: Vec<u8>,
    pub hmac: [u8; 20],
    /// Number of PBKDF2 iterations, between 1 and 500000.
    pub iterations: u32,
}

fn is_signature(actual: &OncValueSignature, expected: &'static OncValueSignature) -> bool {
    std::ptr::eq(actual, expected)
}

fn get_string(dict: &Dict, key: &str) -> Option<String> {
    dict.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn get_int(dict: &Dict, key: &str) -> Option<i32> {
    dict.get(key).and_then(Value::as_int)
}

/// Runs the expander on the string field `fieldname`, if it is a string.
fn expand_field(fieldname: &str, variable_expander: &dyn VariableExpander, onc_object: &mut Dict) {
    if let Some(Value::String(field_value)) = onc_object.get_mut(fieldname) {
        variable_expander.expand_string(field_value);
    }
}

/// Returns the GUID-to-PEM value of `guid_ref`, if it is there and not empty.
fn guid_ref_to_pem_encoding(certs_by_guid: &CertPemsByGuidMap, guid_ref: &str) -> Option<String> {
    let pem_encoded = certs_by_guid.get(guid_ref)?;
    if pem_encoded.is_empty() {
        return None;
    }
    Some(pem_encoded.clone())
}

/// Replaces the single reference `key_guid_ref` by the PEM in `key_pem`.
fn resolve_single_cert_ref(
    certs_by_guid: &CertPemsByGuidMap,
    key_guid_ref: &str,
    key_pem: &str,
    onc_object: &mut Dict,
) -> bool {
    let Some(guid_ref) = get_string(onc_object, key_guid_ref) else {
        return true;
    };
    let Some(pem_encoded) = guid_ref_to_pem_encoding(certs_by_guid, &guid_ref) else {
        return false;
    };
    onc_object.remove(key_guid_ref);
    onc_object.insert(key_pem.to_owned(), Value::String(pem_encoded));
    true
}

/// Replaces the list of references `key_guid_ref_list` by the list of PEMs in
/// `key_pem_list`. If any reference cannot be resolved, nothing is changed.
fn resolve_cert_ref_list(
    certs_by_guid: &CertPemsByGuidMap,
    key_guid_ref_list: &str,
    key_pem_list: &str,
    onc_object: &mut Dict,
) -> bool {
    let guid_ref_list = match onc_object.get(key_guid_ref_list) {
        Some(Value::List(list)) => list.clone(),
        _ => return true,
    };
    let mut pem_list = List::new();
    for entry in &guid_ref_list {
        // C++ CHECKs that the entry is a string. Here it counts as unresolved.
        let Some(guid_ref) = entry.as_str() else {
            return false;
        };
        let Some(pem_encoded) = guid_ref_to_pem_encoding(certs_by_guid, guid_ref) else {
            return false;
        };
        pem_list.push(Value::String(pem_encoded));
    }
    onc_object.remove(key_guid_ref_list);
    onc_object.insert(key_pem_list.to_owned(), Value::List(pem_list));
    true
}

/// Same as [`resolve_single_cert_ref`], but the output is a list with one value.
fn resolve_single_cert_ref_to_list(
    certs_by_guid: &CertPemsByGuidMap,
    key_guid_ref: &str,
    key_pem_list: &str,
    onc_object: &mut Dict,
) -> bool {
    let Some(guid_ref) = get_string(onc_object, key_guid_ref) else {
        return true;
    };
    let Some(pem_encoded) = guid_ref_to_pem_encoding(certs_by_guid, &guid_ref) else {
        return false;
    };
    let pem_list = vec![Value::String(pem_encoded)];
    onc_object.remove(key_guid_ref);
    onc_object.insert(key_pem_list.to_owned(), Value::List(pem_list));
    true
}

/// Resolves the reference list at `key_guid_refs` if it is present, and
/// otherwise the single reference at `key_guid_ref`.
fn resolve_cert_refs_or_ref_to_list(
    certs_by_guid: &CertPemsByGuidMap,
    key_guid_refs: &str,
    key_guid_ref: &str,
    key_pem_list: &str,
    onc_dict: &mut Dict,
) -> bool {
    if onc_dict.contains_key(key_guid_refs) {
        if onc_dict.contains_key(key_guid_ref) {
            // Both are present: the single reference is ignored and removed.
            onc_dict.remove(key_guid_ref);
        }
        return resolve_cert_ref_list(certs_by_guid, key_guid_refs, key_pem_list, onc_dict);
    }
    // Only resolve `key_guid_ref` if `key_guid_refs` is not present.
    resolve_single_cert_ref_to_list(certs_by_guid, key_guid_ref, key_pem_list, onc_dict)
}

/// Resolves the known server and authority certificate references in
/// `onc_object`, then in its nested objects.
fn resolve_server_cert_refs_in_object(
    certs_by_guid: &CertPemsByGuidMap,
    signature: &OncValueSignature,
    onc_object: &mut Dict,
) -> bool {
    if is_signature(signature, &CERTIFICATE_PATTERN_SIGNATURE) {
        if !resolve_cert_ref_list(
            certs_by_guid,
            onc::client_cert::ISSUER_CA_REF,
            onc::client_cert::ISSUER_CAPE_MS,
            onc_object,
        ) {
            return false;
        }
    } else if is_signature(signature, &EAP_SIGNATURE) {
        if !resolve_cert_refs_or_ref_to_list(
            certs_by_guid,
            onc::eap::SERVER_CA_REFS,
            onc::eap::SERVER_CA_REF,
            onc::eap::SERVER_CAPE_MS,
            onc_object,
        ) {
            return false;
        }
    } else if is_signature(signature, &IPSEC_SIGNATURE) {
        if !resolve_cert_refs_or_ref_to_list(
            certs_by_guid,
            onc::ipsec::SERVER_CA_REFS,
            onc::ipsec::SERVER_CA_REF,
            onc::ipsec::SERVER_CAPE_MS,
            onc_object,
        ) {
            return false;
        }
    } else if (is_signature(signature, &IPSEC_SIGNATURE)
        || is_signature(signature, &OPENVPN_SIGNATURE))
        && !(resolve_single_cert_ref(
            certs_by_guid,
            onc::openvpn::SERVER_CERT_REF,
            onc::openvpn::SERVER_CERT_PEM,
            onc_object,
        ) && resolve_cert_refs_or_ref_to_list(
            certs_by_guid,
            onc::openvpn::SERVER_CA_REFS,
            onc::openvpn::SERVER_CA_REF,
            onc::openvpn::SERVER_CAPE_MS,
            onc_object,
        ))
    {
        return false;
    }

    // Recurse into nested objects.
    for (field_name, value) in onc_object.iter_mut() {
        let Value::Dict(nested) = value else {
            continue;
        };
        let Some(field_signature) = get_field_signature(signature, field_name) else {
            continue;
        };
        if !resolve_server_cert_refs_in_object(
            certs_by_guid,
            field_signature.value_signature,
            nested,
        ) {
            return false;
        }
    }
    true
}

/// Returns the GUID-to-PEM map of all server and authority certificates in
/// `certificates`. Entries that are not dictionaries, or that have no GUID, no
/// type or a type other than server or authority, are skipped. Entries whose
/// X.509 data is not PEM are skipped too.
pub fn get_server_and_ca_certs_by_guid(
    codec: &dyn CertificateCodec,
    certificates: &List,
) -> CertPemsByGuidMap {
    let mut certs_by_guid = CertPemsByGuidMap::new();
    for cert_value in certificates {
        let Some(cert) = cert_value.as_dict() else {
            continue;
        };
        let guid = match cert.get(onc::certificate::GUID).and_then(Value::as_str) {
            Some(guid) if !guid.is_empty() => guid,
            _ => continue,
        };
        let cert_type = cert.get(onc::certificate::TYPE).and_then(Value::as_str);
        if cert_type != Some(onc::certificate::SERVER)
            && cert_type != Some(onc::certificate::AUTHORITY)
        {
            continue;
        }
        let der = match cert.get(onc::certificate::X509).and_then(Value::as_str) {
            Some(x509_data) => decode_pem(codec, x509_data),
            None => Vec::new(),
        };
        let pem = if der.is_empty() {
            None
        } else {
            codec.pem_encoded_from_der(&der)
        };
        let Some(pem) = pem else {
            continue;
        };
        certs_by_guid.insert(guid.to_owned(), pem);
    }
    certs_by_guid
}

/// Decodes a PEM certificate and returns its DER bytes. If the text has no
/// PEM block, the text is base64 decoded instead. Returns an empty vector on
/// failure.
pub fn decode_pem(codec: &dyn CertificateCodec, pem_encoded: &str) -> Vec<u8> {
    // The PEM block header used for DER certificates, and an older one.
    let headers = ["CERTIFICATE", "X509 CERTIFICATE"];
    match codec.pem_tokenizer_data(pem_encoded, &headers) {
        Some(decoded) => decoded,
        // If the data is not PEM, try plain base64. For this to work, there has
        // to be no white space, and it has to only contain the base64 data.
        None => base64_decode(pem_encoded).unwrap_or_default(),
    }
}

/// Sets the APN dictionary of a cellular configuration, with its recommended
/// fields, if the configuration has no APN dictionary.
pub fn set_apn_dict_and_recommended_if_none(cellular_fields: &mut Dict) {
    if cellular_fields.contains_key(onc::cellular::APN) {
        return;
    }
    let apn_recommended_list: List = [
        onc::cellular_apn::ACCESS_POINT_NAME,
        onc::cellular_apn::ATTACH,
        onc::cellular_apn::AUTHENTICATION,
        onc::cellular_apn::USERNAME,
        onc::cellular_apn::PASSWORD,
    ]
    .into_iter()
    .map(Value::from)
    .collect();

    let mut apn_dict = Dict::new();
    apn_dict.insert(
        onc::RECOMMENDED.to_owned(),
        Value::List(apn_recommended_list),
    );
    cellular_fields.insert(onc::cellular::APN.to_owned(), Value::Dict(apn_dict));
}

/// Adds the custom APN list to the recommended fields of a cellular
/// configuration, unless it is already there.
pub fn add_custom_apn_list_to_recommended(cellular_fields: &mut Dict) {
    if !cellular_fields.contains_key(onc::RECOMMENDED) {
        cellular_fields.insert(onc::RECOMMENDED.to_owned(), Value::List(List::new()));
    }
    // C++ CHECKs that the field is a list. Here a field of another type is left
    // alone.
    let Some(Value::List(recommended)) = cellular_fields.get_mut(onc::RECOMMENDED) else {
        return;
    };
    if recommended
        .iter()
        .any(|field| field.as_str() == Some(onc::cellular::CUSTOM_APN_LIST))
    {
        return;
    }
    recommended.push(Value::from(onc::cellular::CUSTOM_APN_LIST));
}

/// Fills in the APN defaults of every cellular configuration in `onc_object`.
pub fn fill_in_cellular_defaults_in_onc_object(
    signature: &OncValueSignature,
    onc_object: &mut Dict,
    allow_apn_modification: bool,
) {
    if is_signature(signature, &CELLULAR_SIGNATURE) {
        if allow_apn_modification {
            add_custom_apn_list_to_recommended(onc_object);
        } else {
            onc_object.insert(
                onc::cellular::CUSTOM_APN_LIST.to_owned(),
                Value::List(List::new()),
            );
        }
        set_apn_dict_and_recommended_if_none(onc_object);
        return;
    }

    // Recursively search for a cellular dictionary.
    for (field_name, value) in onc_object.iter_mut() {
        let Value::Dict(nested) = value else {
            continue;
        };
        let Some(field_signature) = get_field_signature(signature, field_name) else {
            continue;
        };
        fill_in_cellular_defaults_in_onc_object(
            field_signature.value_signature,
            nested,
            allow_apn_modification,
        );
    }
}

/// Fills in the APN defaults of each network configuration in
/// `network_configs`. Entries that are not dictionaries are skipped.
pub fn fill_in_cellular_defaults_in_networks(
    network_configs: &mut List,
    allow_apn_modification: bool,
) {
    for network in network_configs.iter_mut() {
        if let Value::Dict(network) = network {
            fill_in_cellular_defaults_in_onc_object(
                &NETWORK_CONFIGURATION_SIGNATURE,
                network,
                allow_apn_modification,
            );
        }
    }
}

/// Maps the IDs of `apn_list` to their APN dictionaries. `None` gives an empty
/// map.
pub fn build_id_to_apn_map(apn_list: Option<&List>) -> IdToApnMap<'_> {
    let mut apn_map = IdToApnMap::new();
    let Some(apn_list) = apn_list else {
        return apn_map;
    };
    for apn_value in apn_list {
        let Some(apn_dict) = apn_value.as_dict() else {
            continue;
        };
        if let Some(apn_id) = apn_dict.get(onc::cellular_apn::ID).and_then(Value::as_str) {
            apn_map.entry(apn_id.to_owned()).or_insert(apn_dict);
        }
    }
    apn_map
}

/// Copies the APNs named by `apn_id_list` from `apn_map`, and marks each copy
/// as an admin-provided APN. Returns `None` if an ID is not in `apn_map`.
pub fn extract_apns_by_ids_and_set_admin_source(
    apn_id_list: &List,
    apn_map: &IdToApnMap<'_>,
) -> Option<List> {
    let mut result = List::new();
    for apn_id_value in apn_id_list {
        // C++ CHECKs that the entry is a string. Here it counts as missing.
        let apn_id = apn_id_value.as_str()?;
        let apn: &Dict = apn_map.get(apn_id).copied()?;
        let mut apn_copy = apn.clone();
        apn_copy.insert(
            onc::cellular_apn::SOURCE.to_owned(),
            Value::from(onc::cellular_apn::SOURCE_ADMIN),
        );
        result.push(Value::Dict(apn_copy));
    }
    Some(result)
}

/// Sets the custom APN list of a cellular configuration from its admin
/// assigned APN IDs. Returns false if an ID cannot be found.
pub fn update_cellular_fields_with_admin_apns(
    cellular_fields: &mut Dict,
    admin_apn_by_id: &IdToApnMap<'_>,
) -> bool {
    let admin_apn_id_list = match cellular_fields.get(onc::cellular::ADMIN_ASSIGNED_APN_IDS) {
        Some(Value::List(list)) => list.clone(),
        _ => return true,
    };
    if admin_apn_id_list.is_empty() {
        cellular_fields.insert(
            onc::cellular::CUSTOM_APN_LIST.to_owned(),
            Value::List(List::new()),
        );
        return true;
    }
    let Some(admin_apns) =
        extract_apns_by_ids_and_set_admin_source(&admin_apn_id_list, admin_apn_by_id)
    else {
        return false;
    };
    cellular_fields.insert(
        onc::cellular::CUSTOM_APN_LIST.to_owned(),
        Value::List(admin_apns),
    );
    true
}

/// Sets the pSIM admin APNs of the global network configuration from its
/// pSIM admin assigned APN IDs. Returns false if an ID cannot be found.
pub fn construct_and_set_psim_admin_apns(
    global_network_config: &mut Dict,
    admin_apn_by_id: &IdToApnMap<'_>,
) -> bool {
    if admin_apn_by_id.is_empty() {
        return true;
    }
    let psim_admin_apn_id_list =
        match global_network_config.get(onc::global_network_config::PSIM_ADMIN_ASSIGNED_APN_IDS) {
            Some(Value::List(list)) => list.clone(),
            _ => return true,
        };
    let Some(psim_admin_apns) =
        extract_apns_by_ids_and_set_admin_source(&psim_admin_apn_id_list, admin_apn_by_id)
    else {
        return false;
    };
    global_network_config.insert(
        onc::global_network_config::PSIM_ADMIN_ASSIGNED_APNS.to_owned(),
        Value::List(psim_admin_apns),
    );
    true
}

/// Sets the custom APN lists of all cellular configurations in `onc_object`.
/// Returns false if an admin APN ID cannot be found.
pub fn apply_admin_apns_to_onc_object(
    signature: &OncValueSignature,
    onc_object: &mut Dict,
    admin_apn_by_id: &IdToApnMap<'_>,
) -> bool {
    if is_signature(signature, &CELLULAR_SIGNATURE) {
        return update_cellular_fields_with_admin_apns(onc_object, admin_apn_by_id);
    }

    // Recursively search for a cellular dictionary.
    for (field_name, value) in onc_object.iter_mut() {
        let Value::Dict(nested) = value else {
            continue;
        };
        let Some(field_signature) = get_field_signature(signature, field_name) else {
            continue;
        };
        if !apply_admin_apns_to_onc_object(field_signature.value_signature, nested, admin_apn_by_id)
        {
            return false;
        }
    }
    true
}

/// Sets the custom APN lists of the cellular network configurations in
/// `network_configs`. Entries that are not dictionaries are skipped.
pub fn configure_admin_apns_in_cellular_networks(
    network_configs: &mut List,
    admin_apn_by_id: &IdToApnMap<'_>,
) -> bool {
    if admin_apn_by_id.is_empty() {
        return true;
    }
    for network in network_configs.iter_mut() {
        if let Value::Dict(network) = network {
            if !apply_admin_apns_to_onc_object(
                &NETWORK_CONFIGURATION_SIGNATURE,
                network,
                admin_apn_by_id,
            ) {
                return false;
            }
        }
    }
    true
}

/// Fills in the HexSSID fields of all WiFi configurations in `onc_object`.
pub fn fill_in_hex_ssid_fields_in_onc_object(signature: &OncValueSignature, onc_object: &mut Dict) {
    if is_signature(signature, &WIFI_SIGNATURE) {
        fill_in_hex_ssid_field(onc_object);
    }

    // Recurse into nested objects.
    for (field_name, value) in onc_object.iter_mut() {
        let Value::Dict(nested) = value else {
            continue;
        };
        let Some(field_signature) = get_field_signature(signature, field_name) else {
            continue;
        };
        fill_in_hex_ssid_fields_in_onc_object(field_signature.value_signature, nested);
    }
}

/// If `SSID` is a non-empty string and `HexSSID` is not set, sets `HexSSID` to
/// the hex encoding of the SSID bytes.
pub fn fill_in_hex_ssid_field(wifi_fields: &mut Dict) {
    if wifi_fields.contains_key(onc::wifi::HEX_SSID) {
        return;
    }
    let hex_ssid = match wifi_fields.get(onc::wifi::SSID) {
        Some(Value::String(ssid)) if !ssid.is_empty() => hex_encode(ssid.as_bytes()),
        _ => return,
    };
    wifi_fields.insert(onc::wifi::HEX_SSID.to_owned(), Value::String(hex_ssid));
}

/// Sets the HiddenSSID fields of all WiFi configurations in `onc_object`.
pub fn set_hidden_ssid_field_in_onc_object(signature: &OncValueSignature, onc_object: &mut Dict) {
    if is_signature(signature, &WIFI_SIGNATURE) {
        set_hidden_ssid_field(onc_object);
    }

    // Recurse into nested objects.
    for (field_name, value) in onc_object.iter_mut() {
        let Value::Dict(nested) = value else {
            continue;
        };
        let Some(field_signature) = get_field_signature(signature, field_name) else {
            continue;
        };
        set_hidden_ssid_field_in_onc_object(field_signature.value_signature, nested);
    }
}

/// Sets `HiddenSSID` to false if it is not set. Does nothing if it is set.
pub fn set_hidden_ssid_field(wifi_fields: &mut Dict) {
    if wifi_fields.contains_key(onc::wifi::HIDDEN_SSID) {
        return;
    }
    wifi_fields.insert(onc::wifi::HIDDEN_SSID.to_owned(), Value::Bool(false));
}

/// Fills in the HexSSID fields of each network configuration in
/// `network_configs`. Entries that are not dictionaries are skipped.
pub fn fill_in_hex_ssid_fields_in_networks(network_configs: &mut List) {
    for network in network_configs.iter_mut() {
        if let Value::Dict(network) = network {
            fill_in_hex_ssid_fields_in_onc_object(&NETWORK_CONFIGURATION_SIGNATURE, network);
        }
    }
}

/// Sets the HiddenSSID fields of each network configuration in
/// `network_configs`. Entries that are not dictionaries are skipped.
pub fn set_hidden_ssid_fields_in_networks(network_configs: &mut List) {
    for network in network_configs.iter_mut() {
        if let Value::Dict(network) = network {
            set_hidden_ssid_field_in_onc_object(&NETWORK_CONFIGURATION_SIGNATURE, network);
        }
    }
}

/// Replaces the placeholders of the expandable fields in `onc_object`, which
/// is modified in place. Nested objects are expanded too.
pub fn expand_strings_in_onc_object(
    signature: &OncValueSignature,
    variable_expander: &dyn VariableExpander,
    onc_object: &mut Dict,
) {
    if is_signature(signature, &EAP_SIGNATURE) {
        expand_field(onc::eap::ANONYMOUS_IDENTITY, variable_expander, onc_object);
        expand_field(onc::eap::IDENTITY, variable_expander, onc_object);
    } else if is_signature(signature, &L2TP_SIGNATURE)
        || is_signature(signature, &OPENVPN_SIGNATURE)
    {
        expand_field(onc::vpn::USERNAME, variable_expander, onc_object);
    } else if is_signature(signature, &ISSUER_SUBJECT_PATTERN_SIGNATURE) {
        expand_field(onc::client_cert::COMMON_NAME, variable_expander, onc_object);
        expand_field(onc::client_cert::LOCALITY, variable_expander, onc_object);
        expand_field(
            onc::client_cert::ORGANIZATION,
            variable_expander,
            onc_object,
        );
        expand_field(
            onc::client_cert::ORGANIZATIONAL_UNIT,
            variable_expander,
            onc_object,
        );
    }

    // Recurse into nested objects.
    for (field_name, value) in onc_object.iter_mut() {
        let Value::Dict(nested) = value else {
            continue;
        };
        let Some(field_signature) = get_field_signature(signature, field_name) else {
            continue;
        };
        expand_strings_in_onc_object(field_signature.value_signature, variable_expander, nested);
    }
}

/// Expands the placeholders of each network configuration in `network_configs`.
/// Entries that are not dictionaries are skipped.
pub fn expand_strings_in_networks(
    variable_expander: &dyn VariableExpander,
    network_configs: &mut List,
) {
    for network in network_configs.iter_mut() {
        if let Value::Dict(network) = network {
            expand_strings_in_onc_object(
                &NETWORK_CONFIGURATION_SIGNATURE,
                variable_expander,
                network,
            );
        }
    }
}

/// Sets `CustomAPNList` to a copy of `custom_apn_list`, unless it is already
/// set.
fn fill_in_cellular_custom_apn_list_field(cellular_fields: &mut Dict, custom_apn_list: &List) {
    if cellular_fields.contains_key(onc::cellular::CUSTOM_APN_LIST) {
        return;
    }
    cellular_fields.insert(
        onc::cellular::CUSTOM_APN_LIST.to_owned(),
        Value::List(custom_apn_list.clone()),
    );
}

/// Fills in the missing `CustomAPNList` fields of the cellular configurations
/// in `onc_object` with `custom_apn_list`. If `custom_apn_list` is `None`, the
/// object is left unchanged. The C++ dereferences the null pointer in that
/// case.
pub fn fill_in_cellular_custom_apn_list_fields_in_onc_object(
    signature: &OncValueSignature,
    onc_object: &mut Dict,
    custom_apn_list: Option<&List>,
) {
    if is_signature(signature, &CELLULAR_SIGNATURE) {
        if let Some(custom_apn_list) = custom_apn_list {
            fill_in_cellular_custom_apn_list_field(onc_object, custom_apn_list);
        }
    }

    for (field_name, value) in onc_object.iter_mut() {
        let Value::Dict(nested) = value else {
            continue;
        };
        let Some(field_signature) = get_field_signature(signature, field_name) else {
            continue;
        };
        fill_in_cellular_custom_apn_list_fields_in_onc_object(
            field_signature.value_signature,
            nested,
            custom_apn_list,
        );
    }
}

/// Unpacks an `EncryptedConfiguration` dictionary into the parts that
/// decryption needs. Returns `None` if the dictionary is malformed,
/// uses another scheme, or has an iteration count that is zero, negative, too
/// large or not valid base64.
pub fn unpack_message(root: &Dict) -> Option<UnpackedMessage> {
    const MAX_ITERATION_COUNT: i32 = 500_000;

    let ciphertext = get_string(root, onc::encrypted::CIPHERTEXT);
    let cipher = get_string(root, onc::encrypted::CIPHER);
    let hmac = get_string(root, onc::encrypted::HMAC);
    let hmac_method = get_string(root, onc::encrypted::HMAC_METHOD);
    let iv = get_string(root, onc::encrypted::IV);
    let iterations = get_int(root, onc::encrypted::ITERATIONS);
    let salt = get_string(root, onc::encrypted::SALT);
    let stretch_method = get_string(root, onc::encrypted::STRETCH);
    let onc_type = get_string(root, onc::toplevel_config::TYPE);
    let (
        Some(ciphertext),
        Some(cipher),
        Some(hmac),
        Some(hmac_method),
        Some(iv),
        Some(iterations),
        Some(salt),
        Some(stretch_method),
        Some(onc_type),
    ) = (
        ciphertext,
        cipher,
        hmac,
        hmac_method,
        iv,
        iterations,
        salt,
        stretch_method,
        onc_type,
    )
    else {
        return None;
    };
    if onc_type != onc::toplevel_config::ENCRYPTED_CONFIGURATION {
        return None;
    }

    if hmac_method != onc::encrypted::SHA1
        || cipher != onc::encrypted::AES256
        || stretch_method != onc::encrypted::PBKDF2
    {
        return None;
    }

    // Zero is not valid. The bounds keep a huge or negative count from making
    // the decryption take too long.
    if !(1..=MAX_ITERATION_COUNT).contains(&iterations) {
        return None;
    }
    let iterations = u32::try_from(iterations).ok()?;

    let salt = base64_decode(&salt)?;
    let iv: [u8; 16] = base64_decode(&iv)?.try_into().ok()?;
    let ciphertext = base64_decode(&ciphertext)?;
    let hmac: [u8; 20] = base64_decode(&hmac)?.try_into().ok()?;

    Some(UnpackedMessage {
        salt,
        iv,
        ciphertext,
        hmac,
        iterations,
    })
}

/// `VerifyHmacSha1ForEncryptedOnc`: returns true if `hmac` is the HMAC-SHA1 of
/// `data` under `key`. The bytes are compared without stopping at the first
/// difference.
pub fn verify_hmac_sha1_for_encrypted_onc(
    digest: &dyn Digest,
    key: &[u8],
    data: &[u8],
    hmac: &[u8; 20],
) -> bool {
    let expected = digest.hmac(HashKind::Sha1, key, data);
    expected.len() == hmac.len()
        && expected
            .iter()
            .zip(hmac)
            .fold(0u8, |diff, (a, b)| diff | (a ^ b))
            == 0
}

/// Returns the name of an ONC source, for logging only.
pub fn get_source_as_string(source: OncSource) -> &'static str {
    match source {
        OncSource::Unknown => "unknown",
        OncSource::None => "none",
        OncSource::DevicePolicy => "device policy",
        OncSource::UserPolicy => "user policy",
        OncSource::UserImport => "user import",
    }
}

/// Returns true if the ONC source is a policy, user or device.
pub fn is_policy_onc_source(source: OncSource) -> bool {
    source == OncSource::UserPolicy || source == OncSource::DevicePolicy
}

/// Replaces the references by GUID to server and authority certificates with
/// their PEM encodings, in each network of `network_configs`. A network with a
/// reference that cannot be resolved is removed. Returns true if all
/// references are resolved. Entries that are not dictionaries are removed and
/// count as unresolved.
pub fn resolve_server_cert_refs_in_networks(
    certs_by_guid: &CertPemsByGuidMap,
    network_configs: &mut List,
) -> bool {
    let mut success = true;
    let mut filtered_configs = List::new();
    for mut network in std::mem::take(network_configs) {
        let resolved = match &mut network {
            Value::Dict(network_dict) => {
                resolve_server_cert_refs_in_network(certs_by_guid, network_dict)
            }
            _ => false,
        };
        if !resolved {
            success = false;
            continue;
        }
        filtered_configs.push(network);
    }
    *network_configs = filtered_configs;
    success
}

/// Replaces the references by GUID to server and authority certificates with
/// their PEM encodings, in `network_config`. Returns true if all references
/// are resolved.
pub fn resolve_server_cert_refs_in_network(
    certs_by_guid: &CertPemsByGuidMap,
    network_config: &mut Dict,
) -> bool {
    resolve_server_cert_refs_in_object(
        certs_by_guid,
        &NETWORK_CONFIGURATION_SIGNATURE,
        network_config,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoPem;

    impl CertificateCodec for NoPem {
        fn pem_tokenizer_data(&self, _pem: &str, _headers: &[&str]) -> Option<Vec<u8>> {
            None
        }
        fn pem_encoded_from_der(&self, _der: &[u8]) -> Option<String> {
            None
        }
    }

    struct FixedPem;

    impl CertificateCodec for FixedPem {
        fn pem_tokenizer_data(&self, pem: &str, headers: &[&str]) -> Option<Vec<u8>> {
            // Accepts only blocks that have a known header and a body of "DER".
            if headers.contains(&"CERTIFICATE") && pem == "-----BEGIN CERTIFICATE-----" {
                Some(b"DER".to_vec())
            } else {
                None
            }
        }
        fn pem_encoded_from_der(&self, der: &[u8]) -> Option<String> {
            (der == b"DER").then(|| "PEM(DER)".to_owned())
        }
    }

    struct Prefix;

    impl VariableExpander for Prefix {
        fn expand_string(&self, value: &mut String) {
            *value = format!("expanded {value}");
        }
    }

    fn dict(entries: &[(&str, Value)]) -> Dict {
        entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect()
    }

    fn certs() -> CertPemsByGuidMap {
        let mut certs = CertPemsByGuidMap::new();
        certs.insert("cert_google".to_owned(), "pem_google".to_owned());
        certs.insert("cert_webkit".to_owned(), "pem_webkit".to_owned());
        certs
    }

    /// Returns a fixed HMAC-SHA1 for one key and data, and nothing otherwise.
    struct FakeDigest;

    impl Digest for FakeDigest {
        fn hash(&self, _kind: HashKind, _data: &[u8]) -> Vec<u8> {
            Vec::new()
        }
        fn hmac(&self, kind: HashKind, key: &[u8], data: &[u8]) -> Vec<u8> {
            if kind == HashKind::Sha1 && key == b"key" && data == b"data" {
                vec![7; 20]
            } else {
                Vec::new()
            }
        }
        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _len: usize,
        ) -> Vec<u8> {
            Vec::new()
        }
    }

    #[test]
    fn hmac_sha1_of_encrypted_onc_is_checked_against_the_digest() {
        assert!(verify_hmac_sha1_for_encrypted_onc(
            &FakeDigest,
            b"key",
            b"data",
            &[7; 20]
        ));
        // One byte that differs is enough to fail.
        let mut wrong = [7u8; 20];
        wrong[19] = 6;
        assert!(!verify_hmac_sha1_for_encrypted_onc(
            &FakeDigest,
            b"key",
            b"data",
            &wrong
        ));
        // Different data has a different digest, which the fake does not have.
        assert!(!verify_hmac_sha1_for_encrypted_onc(
            &FakeDigest,
            b"key",
            b"other",
            &[7; 20]
        ));
        assert!(!verify_hmac_sha1_for_encrypted_onc(
            &FakeDigest,
            b"key",
            b"other",
            &[0; 20]
        ));
    }

    #[test]
    fn source_names_and_policy() {
        assert_eq!(get_source_as_string(OncSource::Unknown), "unknown");
        assert_eq!(get_source_as_string(OncSource::None), "none");
        assert_eq!(
            get_source_as_string(OncSource::DevicePolicy),
            "device policy"
        );
        assert_eq!(get_source_as_string(OncSource::UserPolicy), "user policy");
        assert_eq!(get_source_as_string(OncSource::UserImport), "user import");
        assert!(is_policy_onc_source(OncSource::UserPolicy));
        assert!(is_policy_onc_source(OncSource::DevicePolicy));
        assert!(!is_policy_onc_source(OncSource::UserImport));
        assert!(!is_policy_onc_source(OncSource::None));
    }

    #[test]
    fn hidden_ssid_is_set_to_false_only_when_missing() {
        let mut fields = Dict::new();
        set_hidden_ssid_field(&mut fields);
        assert_eq!(
            fields.get(onc::wifi::HIDDEN_SSID),
            Some(&Value::Bool(false))
        );

        let mut fields = dict(&[(onc::wifi::HIDDEN_SSID, Value::Bool(false))]);
        set_hidden_ssid_field(&mut fields);
        assert_eq!(
            fields.get(onc::wifi::HIDDEN_SSID),
            Some(&Value::Bool(false))
        );

        // A value of another type counts as set.
        let mut fields = dict(&[(onc::wifi::HIDDEN_SSID, Value::from("x"))]);
        set_hidden_ssid_field(&mut fields);
        assert_eq!(fields.get(onc::wifi::HIDDEN_SSID), Some(&Value::from("x")));

        let mut fields = dict(&[(onc::wifi::HIDDEN_SSID, Value::Bool(true))]);
        set_hidden_ssid_field(&mut fields);
        assert_eq!(fields.get(onc::wifi::HIDDEN_SSID), Some(&Value::Bool(true)));
    }

    #[test]
    fn hex_ssid_is_the_upper_case_hex_of_the_ssid() {
        let mut fields = dict(&[(onc::wifi::SSID, Value::from("abc"))]);
        fill_in_hex_ssid_field(&mut fields);
        assert_eq!(
            fields.get(onc::wifi::HEX_SSID),
            Some(&Value::from("616263"))
        );

        // Non-ASCII bytes are encoded as they are in UTF-8.
        let mut fields = dict(&[(onc::wifi::SSID, Value::from("é"))]);
        fill_in_hex_ssid_field(&mut fields);
        assert_eq!(fields.get(onc::wifi::HEX_SSID), Some(&Value::from("C3A9")));

        // An existing HexSSID is kept.
        let mut fields = dict(&[
            (onc::wifi::SSID, Value::from("abc")),
            (onc::wifi::HEX_SSID, Value::from("00")),
        ]);
        fill_in_hex_ssid_field(&mut fields);
        assert_eq!(fields.get(onc::wifi::HEX_SSID), Some(&Value::from("00")));

        // An empty or missing SSID leaves the dictionary unchanged.
        let mut fields = dict(&[(onc::wifi::SSID, Value::from(""))]);
        fill_in_hex_ssid_field(&mut fields);
        assert!(!fields.contains_key(onc::wifi::HEX_SSID));
        let mut fields = dict(&[(onc::wifi::SSID, Value::Int(5))]);
        fill_in_hex_ssid_field(&mut fields);
        assert!(!fields.contains_key(onc::wifi::HEX_SSID));
    }

    #[test]
    fn expansion_reaches_the_known_fields_of_nested_objects() {
        let mut network = dict(&[(
            "WiFi",
            Value::Dict(dict(&[(
                "EAP",
                Value::Dict(dict(&[
                    (onc::eap::IDENTITY, Value::from("user")),
                    (onc::eap::OUTER, Value::from("PEAP")),
                ])),
            )])),
        )]);
        expand_strings_in_onc_object(&NETWORK_CONFIGURATION_SIGNATURE, &Prefix, &mut network);
        let Some(Value::Dict(wifi)) = network.get("WiFi") else {
            panic!("WiFi lost");
        };
        let Some(Value::Dict(eap)) = wifi.get("EAP") else {
            panic!("EAP lost");
        };
        assert_eq!(
            eap.get(onc::eap::IDENTITY),
            Some(&Value::from("expanded user"))
        );
        // Fields that are not expandable are unchanged.
        assert_eq!(eap.get(onc::eap::OUTER), Some(&Value::from("PEAP")));
    }

    #[test]
    fn server_cert_refs_are_resolved_to_pems() {
        // Both the list and the single reference are present: the single one is
        // dropped, and the list is resolved.
        let eap = dict(&[
            (
                onc::eap::SERVER_CA_REFS,
                Value::List(vec![Value::from("cert_google"), Value::from("cert_webkit")]),
            ),
            (onc::eap::SERVER_CA_REF, Value::from("cert_google")),
        ]);
        let network = dict(&[
            ("GUID", Value::from("g")),
            ("WiFi", Value::Dict(dict(&[("EAP", Value::Dict(eap))]))),
        ]);
        let mut networks = vec![Value::Dict(network)];
        assert!(resolve_server_cert_refs_in_networks(
            &certs(),
            &mut networks
        ));
        let Some(Value::Dict(resolved)) = networks.first() else {
            panic!("network lost");
        };
        let Some(Value::Dict(wifi)) = resolved.get("WiFi") else {
            panic!("WiFi lost");
        };
        let Some(Value::Dict(resolved_eap)) = wifi.get("EAP") else {
            panic!("EAP lost");
        };
        assert_eq!(
            resolved_eap.get(onc::eap::SERVER_CAPE_MS),
            Some(&Value::List(vec![
                Value::from("pem_google"),
                Value::from("pem_webkit"),
            ]))
        );
        assert!(!resolved_eap.contains_key(onc::eap::SERVER_CA_REFS));
        assert!(!resolved_eap.contains_key(onc::eap::SERVER_CA_REF));

        // A reference that is not in the map removes the network, and the
        // result is false.
        let eap = dict(&[(onc::eap::SERVER_CA_REF, Value::from("missing"))]);
        let network = dict(&[
            ("GUID", Value::from("g")),
            ("WiFi", Value::Dict(dict(&[("EAP", Value::Dict(eap))]))),
        ]);
        let mut networks = vec![Value::Dict(network), Value::Dict(dict(&[]))];
        assert!(!resolve_server_cert_refs_in_networks(
            &certs(),
            &mut networks
        ));
        assert_eq!(networks.len(), 1);
    }

    #[test]
    fn server_cert_list_fails_as_a_whole_when_one_reference_is_missing() {
        let mut dict_under_test = dict(&[(
            onc::client_cert::ISSUER_CA_REF,
            Value::List(vec![Value::from("cert_google"), Value::from("nope")]),
        )]);
        let before = dict_under_test.clone();
        assert!(!resolve_cert_ref_list(
            &certs(),
            onc::client_cert::ISSUER_CA_REF,
            onc::client_cert::ISSUER_CAPE_MS,
            &mut dict_under_test,
        ));
        // Nothing is changed when a reference fails.
        assert_eq!(dict_under_test, before);
    }

    #[test]
    fn missing_reference_fields_count_as_resolved() {
        let mut dict_under_test = Dict::new();
        assert!(resolve_single_cert_ref(
            &certs(),
            "Ref",
            "Pem",
            &mut dict_under_test
        ));
        assert!(dict_under_test.is_empty());
    }

    #[test]
    fn pem_decoding_uses_the_codec_then_base64() {
        // The codec finds a PEM block.
        assert_eq!(
            decode_pem(&FixedPem, "-----BEGIN CERTIFICATE-----"),
            b"DER".to_vec()
        );
        // No PEM block: the text is base64 decoded. "REVS" is "DER".
        assert_eq!(decode_pem(&NoPem, "REVS"), b"DER".to_vec());
        // Neither: the result is empty.
        assert!(decode_pem(&NoPem, "not base64!").is_empty());
    }

    #[test]
    fn guid_map_keeps_only_server_and_authority_certificates_with_pems() {
        let certificates = vec![
            Value::Dict(dict(&[
                (onc::certificate::GUID, Value::from("a")),
                (
                    onc::certificate::TYPE,
                    Value::from(onc::certificate::SERVER),
                ),
                (
                    onc::certificate::X509,
                    Value::from("-----BEGIN CERTIFICATE-----"),
                ),
            ])),
            // A client certificate is not included.
            Value::Dict(dict(&[
                (onc::certificate::GUID, Value::from("b")),
                (
                    onc::certificate::TYPE,
                    Value::from(onc::certificate::CLIENT),
                ),
                (
                    onc::certificate::X509,
                    Value::from("-----BEGIN CERTIFICATE-----"),
                ),
            ])),
            // No X.509 data: not included.
            Value::Dict(dict(&[
                (onc::certificate::GUID, Value::from("c")),
                (
                    onc::certificate::TYPE,
                    Value::from(onc::certificate::AUTHORITY),
                ),
            ])),
        ];
        let map = get_server_and_ca_certs_by_guid(&FixedPem, &certificates);
        assert_eq!(map.len(), 1);
        assert_eq!(map.get("a").map(String::as_str), Some("PEM(DER)"));
    }

    #[test]
    fn unpack_accepts_a_valid_message_and_rejects_bad_ones() {
        // 16 zero bytes, 20 zero bytes and 3 zero bytes in base64.
        let zeros16 = "AAAAAAAAAAAAAAAAAAAAAA==";
        let zeros20 = "AAAAAAAAAAAAAAAAAAAAAAAAAAA=";
        let zeros3 = "AAAA";
        let valid = |iterations: i32| {
            dict(&[
                (onc::encrypted::CIPHERTEXT, Value::from(zeros3)),
                (onc::encrypted::CIPHER, Value::from(onc::encrypted::AES256)),
                (onc::encrypted::HMAC, Value::from(zeros20)),
                (
                    onc::encrypted::HMAC_METHOD,
                    Value::from(onc::encrypted::SHA1),
                ),
                (onc::encrypted::IV, Value::from(zeros16)),
                (onc::encrypted::ITERATIONS, Value::Int(iterations)),
                (onc::encrypted::SALT, Value::from("c2FsdA==")),
                (onc::encrypted::STRETCH, Value::from(onc::encrypted::PBKDF2)),
                (
                    onc::toplevel_config::TYPE,
                    Value::from(onc::toplevel_config::ENCRYPTED_CONFIGURATION),
                ),
            ])
        };
        let unpacked = unpack_message(&valid(1000));
        assert_eq!(
            unpacked,
            Some(UnpackedMessage {
                salt: b"salt".to_vec(),
                iv: [0; 16],
                ciphertext: vec![0, 0, 0],
                hmac: [0; 20],
                iterations: 1000,
            })
        );
        assert!(unpack_message(&valid(0)).is_none());
        assert!(unpack_message(&valid(-1)).is_none());
        assert!(unpack_message(&valid(500_001)).is_none());
        assert!(unpack_message(&valid(500_000)).is_some());

        let mut wrong_type = valid(1000);
        wrong_type.insert(
            onc::toplevel_config::TYPE.to_owned(),
            Value::from(onc::toplevel_config::NETWORK_CONFIGURATIONS),
        );
        assert!(unpack_message(&wrong_type).is_none());

        let mut wrong_cipher = valid(1000);
        wrong_cipher.insert(onc::encrypted::CIPHER.to_owned(), Value::from("DES"));
        assert!(unpack_message(&wrong_cipher).is_none());

        let mut missing_salt = valid(1000);
        missing_salt.remove(onc::encrypted::SALT);
        assert!(unpack_message(&missing_salt).is_none());

        let mut short_iv = valid(1000);
        short_iv.insert(onc::encrypted::IV.to_owned(), Value::from("AAAA"));
        assert!(unpack_message(&short_iv).is_none());
    }
}
