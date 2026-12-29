// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `onc_utils.rs` and `onc_mapper.rs`, ported from
//! `chromeos/components/onc/onc_utils_unittest.cc`. The C++ tests that read
//! files from `chromeos/test/data`, or that decrypt, are not here. The inputs
//! of the tests here are written out in the code.

use chromium_base::value::{Dict, JsonOptions, List, Value};
use components_viz_s1::onc_constants::{self as onc, OncSource};
use third_party_api::crypto::{Digest, HashKind};

use crate::onc_signature::{OncValueSignature, NETWORK_CONFIGURATION_SIGNATURE};
use crate::onc_utils::{
    mask_credentials_in_onc_object, parse_and_validate_onc_for_import, read_dictionary_from_json,
    set_hidden_ssid_field, CertificateCodec, OncCipher, OncImportServices, OncValidator,
    ValidationResult,
};

/// Parses JSON with the Chromium extensions, as the C++ tests do.
fn parse_json(text: &str) -> Dict {
    match Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS) {
        Some(Value::Dict(dict)) => dict,
        _ => Dict::new(),
    }
}

/// A digest that is never asked for an HMAC in these tests.
struct UnusedDigest;

impl Digest for UnusedDigest {
    fn hash(&self, _kind: HashKind, _data: &[u8]) -> Vec<u8> {
        Vec::new()
    }
    fn hmac(&self, _kind: HashKind, _key: &[u8], _data: &[u8]) -> Vec<u8> {
        Vec::new()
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

/// A cipher that is never asked to decrypt in these tests.
struct UnusedCipher;

impl OncCipher for UnusedCipher {
    fn pbkdf2_hmac_sha1(&self, _iterations: u32, _password: &[u8], _salt: &[u8], _key: &mut [u8]) {}
    fn aes_cbc_decrypt(&self, _key: &[u8], _iv: &[u8; 16], _ciphertext: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

/// A certificate codec without any certificates.
struct NoCerts;

impl CertificateCodec for NoCerts {
    fn pem_tokenizer_data(&self, _pem: &str, _headers: &[&str]) -> Option<Vec<u8>> {
        None
    }
    fn pem_encoded_from_der(&self, _der: &[u8]) -> Option<String> {
        None
    }
}

/// A validator that accepts every object as it is, with `result`.
struct Accepting {
    result: ValidationResult,
}

impl OncValidator for Accepting {
    fn set_onc_source(&mut self, _source: OncSource) {}
    fn validate_and_repair_object(
        &mut self,
        _signature: &OncValueSignature,
        object: &Dict,
        result: &mut ValidationResult,
    ) -> Option<Dict> {
        *result = self.result;
        Some(object.clone())
    }
}

/// Runs `parse_and_validate_onc_for_import` on `blob`, with an accepting
/// validator that returns `result`.
fn parse_with(
    blob: &str,
    result: ValidationResult,
    networks: &mut List,
    global: &mut Dict,
    certificates: &mut List,
) -> bool {
    let new_validator =
        move |_managed: bool| -> Box<dyn OncValidator> { Box::new(Accepting { result }) };
    let services = OncImportServices {
        digest: &UnusedDigest,
        cipher: &UnusedCipher,
        codec: &NoCerts,
        new_validator: &new_validator,
    };
    parse_and_validate_onc_for_import(
        blob,
        OncSource::UserImport,
        Some(networks),
        Some(global),
        Some(certificates),
        &services,
    )
}

#[test]
fn read_dictionary_from_json_accepts_comments_and_trailing_commas() {
    let dict = read_dictionary_from_json("{ // a comment\n \"a\": 1, \"b\": [1, 2,], }");
    let Some(dict) = dict else {
        panic!("expected a dictionary");
    };
    assert_eq!(dict.get("a"), Some(&Value::Int(1)));
    assert_eq!(
        dict.get("b"),
        Some(&Value::List(vec![Value::Int(1), Value::Int(2)]))
    );
}

#[test]
fn read_dictionary_from_json_rejects_bad_input() {
    assert!(read_dictionary_from_json("").is_none());
    assert!(read_dictionary_from_json("[1]").is_none());
    assert!(read_dictionary_from_json("{").is_none());
    assert!(read_dictionary_from_json("\"text\"").is_none());
}

#[test]
fn set_hidden_ssid_field_with_no_value_sets_false() {
    let mut wifi_fields = parse_json(r#"{ "SSID": "ssid", "Security": "None" }"#);
    set_hidden_ssid_field(&mut wifi_fields);
    assert_eq!(
        wifi_fields.get(onc::wifi::HIDDEN_SSID),
        Some(&Value::Bool(false))
    );
}

#[test]
fn set_hidden_ssid_field_keeps_false() {
    let mut wifi_fields = parse_json(r#"{ "HiddenSSID": false }"#);
    set_hidden_ssid_field(&mut wifi_fields);
    assert_eq!(
        wifi_fields.get(onc::wifi::HIDDEN_SSID),
        Some(&Value::Bool(false))
    );
}

#[test]
fn set_hidden_ssid_field_keeps_true() {
    let mut wifi_fields = parse_json(r#"{ "HiddenSSID": true }"#);
    set_hidden_ssid_field(&mut wifi_fields);
    assert_eq!(
        wifi_fields.get(onc::wifi::HIDDEN_SSID),
        Some(&Value::Bool(true))
    );
}

#[test]
fn parse_and_validate_empty_blob_clears_outputs() {
    let mut networks = vec![Value::Int(1)];
    let mut global = parse_json(r#"{ "AllowOnlyPolicyNetworksToConnect": true }"#);
    let mut certificates = vec![Value::Int(2)];
    assert!(parse_with(
        "",
        ValidationResult::Valid,
        &mut networks,
        &mut global,
        &mut certificates
    ));
    assert!(networks.is_empty());
    assert!(global.is_empty());
    assert!(certificates.is_empty());
}

#[test]
fn parse_and_validate_rejects_invalid_json() {
    let mut networks = List::new();
    let mut global = Dict::new();
    let mut certificates = List::new();
    assert!(!parse_with(
        "not json",
        ValidationResult::Valid,
        &mut networks,
        &mut global,
        &mut certificates
    ));
}

#[test]
fn parse_and_validate_rejects_invalid_object() {
    let mut networks = List::new();
    let mut global = Dict::new();
    let mut certificates = List::new();
    assert!(!parse_with(
        r#"{ "NetworkConfigurations": [] }"#,
        ValidationResult::Invalid,
        &mut networks,
        &mut global,
        &mut certificates,
    ));
}

#[test]
fn parse_and_validate_with_warnings_fills_outputs_and_fails() {
    let blob = r#"{
        "NetworkConfigurations": [ { "GUID": "wifi1", "Type": "WiFi", "WiFi": { "SSID": "net", "Security": "None" } } ],
        "GlobalNetworkConfiguration": { "AllowOnlyPolicyNetworksToConnect": true },
        "Certificates": []
    }"#;
    let mut networks = List::new();
    let mut global = Dict::new();
    let mut certificates = List::new();
    assert!(!parse_with(
        blob,
        ValidationResult::ValidWithWarnings,
        &mut networks,
        &mut global,
        &mut certificates
    ));
    assert_eq!(networks.len(), 1);
    assert_eq!(
        global.get("AllowOnlyPolicyNetworksToConnect"),
        Some(&Value::Bool(true))
    );
    let Some(Value::Dict(wifi)) = networks.first().and_then(|network| match network {
        Value::Dict(dict) => dict.get("WiFi").cloned(),
        _ => None,
    }) else {
        panic!("expected the WiFi fields of the network");
    };
    // The hidden SSID field gets its default, as in the C++ code.
    assert_eq!(wifi.get(onc::wifi::HIDDEN_SSID), Some(&Value::Bool(false)));
}

#[test]
fn parse_and_validate_valid_object_succeeds() {
    let blob = r#"{ "NetworkConfigurations": [] }"#;
    let mut networks = List::new();
    let mut global = Dict::new();
    let mut certificates = List::new();
    assert!(parse_with(
        blob,
        ValidationResult::Valid,
        &mut networks,
        &mut global,
        &mut certificates
    ));
    assert!(networks.is_empty());
}

#[test]
fn mask_credentials_case_0() {
    let onc = parse_json(
        r#"{ "GUID": "guid",
        "VPN": {
          "L2TP": {
            "Username": "some username",
            "Password": "secret_pwd"
          }
        }
      }"#,
    );
    let expected = parse_json(
        r#"{ "GUID": "guid",
        "VPN": {
          "L2TP": {
            "Username": "some username",
            "Password": "******"
          }
        }
      }"#,
    );
    let masked = mask_credentials_in_onc_object(&NETWORK_CONFIGURATION_SIGNATURE, &onc, "******");
    assert_eq!(masked, expected);
}

#[test]
fn mask_credentials_case_1() {
    let onc = parse_json(
        r#"{ "GUID": "guid",
        "VPN": {
          "L2TP": {
            "Username": "some username",
            "Password": "${PASSWORD}"
          }
        }
      }"#,
    );
    let expected = parse_json(
        r#"{ "GUID": "guid",
        "VPN": {
          "L2TP": {
            "Username": "some username",
            "Password": "${PASSWORD}"
          }
        }
      }"#,
    );
    let masked = mask_credentials_in_onc_object(&NETWORK_CONFIGURATION_SIGNATURE, &onc, "******");
    assert_eq!(masked, expected);
}

#[test]
fn mask_credentials_case_2() {
    let onc = parse_json(
        r#"{ "GUID": "guid",
        "WiFi": {
          "EAP": {
            "Identity": "some username",
            "Password": "secret_pwd"
          }
        }
      }"#,
    );
    let expected = parse_json(
        r#"{ "GUID": "guid",
        "WiFi": {
          "EAP": {
            "Identity": "some username",
            "Password": "******"
          }
        }
      }"#,
    );
    let masked = mask_credentials_in_onc_object(&NETWORK_CONFIGURATION_SIGNATURE, &onc, "******");
    assert_eq!(masked, expected);
}

#[test]
fn mask_credentials_case_3() {
    let onc = parse_json(
        r#"{ "GUID": "guid",
        "WiFi": {
          "EAP": {
            "Identity": "some username",
            "Password": "${PASSWORD}"
          }
        }
      }"#,
    );
    let expected = parse_json(
        r#"{ "GUID": "guid",
        "WiFi": {
          "EAP": {
            "Identity": "some username",
            "Password": "${PASSWORD}"
          }
        }
      }"#,
    );
    let masked = mask_credentials_in_onc_object(&NETWORK_CONFIGURATION_SIGNATURE, &onc, "******");
    assert_eq!(masked, expected);
}

#[test]
fn mask_credentials_case_4() {
    let onc = parse_json(
        r#"{ "GUID": "guid",
        "WiFi": {
          "Passphrase": "${PASSWORD}"
        }
      }"#,
    );
    let expected = parse_json(
        r#"{ "GUID": "guid",
        "WiFi": {
          "Passphrase": "******"
        }
      }"#,
    );
    let masked = mask_credentials_in_onc_object(&NETWORK_CONFIGURATION_SIGNATURE, &onc, "******");
    assert_eq!(masked, expected);
}
