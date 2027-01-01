// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/cdm/json_web_key_unittest.cc`.

use media_base_s11::content_decryption_module::CdmSessionType;

use crate::json_web_key::{
    create_key_ids_init_data, create_license_release_message, create_license_request,
    extract_first_key_id_from_license_request, extract_key_ids_from_key_ids_init_data,
    extract_keys_from_jwk_set, generate_jwk_set, generate_jwk_set_for_keys, KeyIdAndKeyPairs,
    KeyIdList,
};

const DATA1: [u8; 2] = [0x01, 0x02];
const DATA2: [u8; 4] = [0x01, 0x02, 0x03, 0x04];
const DATA3: [u8; 16] = [
    0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10,
];

fn extract_jwk_keys_and_expect(jwk: &[u8], expected_result: bool, expected_number_of_keys: usize) {
    assert!(!jwk.is_empty());
    let mut keys = KeyIdAndKeyPairs::new();
    let mut session_type = CdmSessionType::Temporary;
    assert_eq!(
        expected_result,
        extract_keys_from_jwk_set(jwk, &mut keys, &mut session_type)
    );
    assert_eq!(expected_number_of_keys, keys.len());
}

fn extract_session_type_and_expect(
    jwk: &[u8],
    expected_result: bool,
    expected_type: CdmSessionType,
) {
    assert!(!jwk.is_empty());
    let mut keys = KeyIdAndKeyPairs::new();
    let mut session_type = CdmSessionType::Temporary;
    assert_eq!(
        expected_result,
        extract_keys_from_jwk_set(jwk, &mut keys, &mut session_type)
    );
    if expected_result {
        // Only check if successful.
        assert_eq!(expected_type, session_type);
    }
}

fn create_license_and_expect(key_id: &[u8], session_type: CdmSessionType, expected: &str) {
    let key_ids: KeyIdList = vec![key_id.to_vec()];
    let result = create_license_request(&key_ids, session_type);
    assert_eq!(expected.as_bytes(), result.as_slice());
}

fn verify_key_id(key: &[u8], expected_key: &[u8]) {
    assert_eq!(expected_key, key);
}

fn extract_key_from_license_and_expect(license: &[u8], expected_result: bool, expected_key: &[u8]) {
    let mut key = Vec::new();
    assert_eq!(
        expected_result,
        extract_first_key_id_from_license_request(license, &mut key)
    );
    if expected_result {
        verify_key_id(&key, expected_key);
    }
}

fn make_key_id_and_key_pair(key: &[u8], key_id: &[u8]) -> (Vec<u8>, Vec<u8>) {
    (key_id.to_vec(), key.to_vec())
}

#[test]
fn generate_jwk_set_test() {
    assert_eq!(
        "{\"keys\":[{\"k\":\"AQI\",\"kid\":\"AQI\",\"kty\":\"oct\"}]}",
        generate_jwk_set(&DATA1, &DATA1)
    );
    assert_eq!(
        "{\"keys\":[{\"k\":\"AQIDBA\",\"kid\":\"AQIDBA\",\"kty\":\"oct\"}]}",
        generate_jwk_set(&DATA2, &DATA2)
    );
    assert_eq!(
        "{\"keys\":[{\"k\":\"AQI\",\"kid\":\"AQIDBA\",\"kty\":\"oct\"}]}",
        generate_jwk_set(&DATA1, &DATA2)
    );
    assert_eq!(
        "{\"keys\":[{\"k\":\"AQIDBA\",\"kid\":\"AQI\",\"kty\":\"oct\"}]}",
        generate_jwk_set(&DATA2, &DATA1)
    );
    assert_eq!(
        "{\"keys\":[{\"k\":\"AQIDBAUGBwgJCgsMDQ4PEA\",\"kid\":\"AQIDBAUGBwgJCgsMDQ4PEA\",\"kty\":\"oct\"}]}",
        generate_jwk_set(&DATA3, &DATA3)
    );

    let mut keys = KeyIdAndKeyPairs::new();
    keys.push(make_key_id_and_key_pair(&DATA1, &DATA1));
    assert_eq!(
        "{\"keys\":[{\"k\":\"AQI\",\"kid\":\"AQI\",\"kty\":\"oct\"}],\"type\":\"temporary\"}",
        generate_jwk_set_for_keys(&keys, CdmSessionType::Temporary)
    );

    keys.push(make_key_id_and_key_pair(&DATA2, &DATA2));
    assert_eq!(
        "{\"keys\":[{\"k\":\"AQI\",\"kid\":\"AQI\",\"kty\":\"oct\"},{\"k\":\"AQIDBA\",\"kid\":\"AQIDBA\",\"kty\":\"oct\"}],\"type\":\"persistent-license\"}",
        generate_jwk_set_for_keys(&keys, CdmSessionType::PersistentLicense)
    );
}

#[test]
fn extract_valid_jwk_keys() {
    // Try an empty 'keys' dictionary.
    extract_jwk_keys_and_expect(b"{ \"keys\": [] }", true, 0);

    // Try a key list with one entry.
    let jwks_one_entry = "{  \"keys\": [    {      \"kty\": \"oct\",      \"kid\": \"AAECAwQFBgcICQoLDA0ODxAREhM\",      \"k\": \"FBUWFxgZGhscHR4fICEiIw\"    }  ]}";
    extract_jwk_keys_and_expect(jwks_one_entry.as_bytes(), true, 1);

    // Try a key list with multiple entries.
    let jwks_multiple_entries = "{  \"keys\": [    {      \"kty\": \"oct\",      \"kid\": \"AAECAwQFBgcICQoLDA0ODxAREhM\",      \"k\": \"FBUWFxgZGhscHR4fICEiIw\"    },    {      \"kty\": \"oct\",      \"kid\": \"JCUmJygpKissLS4vMA\",      \"k\":\"MTIzNDU2Nzg5Ojs8PT4_QA\"    }  ]}";
    extract_jwk_keys_and_expect(jwks_multiple_entries.as_bytes(), true, 2);

    // Try a key with no spaces and some \n plus additional fields.
    let jwks_no_spaces = "\n\n{\"something\":1,\"keys\":[{\n\n\"kty\":\"oct\",\"kid\":\"AAECAwQFBgcICQoLDA0ODxAREhM\",\"k\":\"GawgguFyGrWKav7AX4VKUg\",\"foo\":\"bar\"}]}\n\n";
    extract_jwk_keys_and_expect(jwks_no_spaces.as_bytes(), true, 1);

    // Try a list with multiple keys with the same kid.
    let jwks_duplicate_kids = "{  \"keys\": [    {      \"kty\": \"oct\",      \"kid\": \"JCUmJygpKissLS4vMA\",      \"k\": \"FBUWFxgZGhscHR4fICEiIw\"    },    {      \"kty\": \"oct\",      \"kid\": \"JCUmJygpKissLS4vMA\",      \"k\":\"MTIzNDU2Nzg5Ojs8PT4_QA\"    }  ]}";
    extract_jwk_keys_and_expect(jwks_duplicate_kids.as_bytes(), true, 2);
}

#[test]
fn extract_invalid_jwk_keys() {
    // Try a simple JWK key (i.e. not in a set).
    let jwk_simple = "{  \"kty\": \"oct\",  \"kid\": \"AAECAwQFBgcICQoLDA0ODxAREhM\",  \"k\": \"FBUWFxgZGhscHR4fICEiIw\"}";
    extract_jwk_keys_and_expect(jwk_simple.as_bytes(), false, 0);

    // Try some non-ASCII characters.
    extract_jwk_keys_and_expect(b"This is not ASCII due to \xff\xfe\xfd in it.", false, 0);

    // Try some non-ASCII characters in an otherwise valid JWK.
    let jwks_invalid_characters: &[u8] = b"\n\n{\"something\":1,\"keys\":[{\n\n\"kty\":\"oct\",\"kid\":\"AAECAwQFBgcICQoLDA0ODxAREhM\",\"k\":\"\xff\xfe\xfd\",\"foo\":\"bar\"}]}\n\n";
    extract_jwk_keys_and_expect(jwks_invalid_characters, false, 0);

    // Try a badly formatted key.
    extract_jwk_keys_and_expect(b"This is not a JSON key.", false, 0);

    // Try passing some valid JSON that is not a dictionary at the top level.
    extract_jwk_keys_and_expect(b"40", false, 0);

    // Try an empty dictionary.
    extract_jwk_keys_and_expect(b"{ }", false, 0);

    // Try with 'keys' not a dictionary.
    extract_jwk_keys_and_expect(b"{ \"keys\":\"1\" }", false, 0);

    // Try with 'keys' a list of integers.
    extract_jwk_keys_and_expect(b"{ \"keys\": [ 1, 2, 3 ] }", false, 0);

    // Try padding(=) at end of 'k' base64 string.
    let jwks_with_padded_key = "{  \"keys\": [    {      \"kty\": \"oct\",      \"kid\": \"AAECAw\",      \"k\": \"BAUGBwgJCgsMDQ4PEBESEw==\"    }  ]}";
    extract_jwk_keys_and_expect(jwks_with_padded_key.as_bytes(), false, 0);

    // Try padding(=) at end of 'kid' base64 string.
    let jwks_with_padded_key_id = "{  \"keys\": [    {      \"kty\": \"oct\",      \"kid\": \"AAECAw==\",      \"k\": \"BAUGBwgJCgsMDQ4PEBESEw\"    }  ]}";
    extract_jwk_keys_and_expect(jwks_with_padded_key_id.as_bytes(), false, 0);

    // Try a key with invalid base64 encoding.
    let jwks_with_invalid_base64 = "{  \"keys\": [    {      \"kty\": \"oct\",      \"kid\": \"!@#$%^&*()\",      \"k\": \"BAUGBwgJCgsMDQ4PEBESEw\"    }  ]}";
    extract_jwk_keys_and_expect(jwks_with_invalid_base64.as_bytes(), false, 0);

    // Empty key id.
    let jwks_with_empty_key_id = "{  \"keys\": [    {      \"kty\": \"oct\",      \"kid\": \"\",      \"k\": \"BAUGBwgJCgsMDQ4PEBESEw\"    }  ]}";
    extract_jwk_keys_and_expect(jwks_with_empty_key_id.as_bytes(), false, 0);
}

#[test]
fn key_type() {
    // Valid key type.
    let jwks_with_valid_key_type = "{  \"keys\": [    {      \"kty\": \"oct\",      \"kid\": \"AAECAwQFBgcICQoLDA0ODxAREhM\",      \"k\": \"BAUGBwgJCgsMDQ4PEBESEw\"    }  ]}";
    extract_jwk_keys_and_expect(jwks_with_valid_key_type.as_bytes(), true, 1);

    // Empty key type.
    let jwks_with_empty_key_type = "{  \"keys\": [    {      \"kty\": \"\",      \"kid\": \"AAECAwQFBgcICQoLDA0ODxAREhM\",      \"k\": \"BAUGBwgJCgsMDQ4PEBESEw\"    }  ]}";
    extract_jwk_keys_and_expect(jwks_with_empty_key_type.as_bytes(), false, 0);

    // Key type is case sensitive.
    let jwks_with_uppercase_key_type = "{  \"keys\": [    {      \"kty\": \"OCT\",      \"kid\": \"AAECAwQFBgcICQoLDA0ODxAREhM\",      \"k\": \"BAUGBwgJCgsMDQ4PEBESEw\"    }  ]}";
    extract_jwk_keys_and_expect(jwks_with_uppercase_key_type.as_bytes(), false, 0);

    // Wrong key type.
    let jwks_with_wrong_key_type = "{  \"keys\": [    {      \"kty\": \"RSA\",      \"kid\": \"AAECAwQFBgcICQoLDA0ODxAREhM\",      \"k\": \"BAUGBwgJCgsMDQ4PEBESEw\"    }  ]}";
    extract_jwk_keys_and_expect(jwks_with_wrong_key_type.as_bytes(), false, 0);
}

#[test]
fn alg() {
    // 'alg' is ignored, so verify that anything is allowed.
    // Valid alg.
    let jwks_with_valid_alg = "{  \"keys\": [    {      \"kty\": \"oct\",      \"alg\": \"A128KW\",      \"kid\": \"AAECAwQFBgcICQoLDA0ODxAREhM\",      \"k\": \"BAUGBwgJCgsMDQ4PEBESEw\"    }  ]}";
    extract_jwk_keys_and_expect(jwks_with_valid_alg.as_bytes(), true, 1);

    // Empty alg.
    let jwks_with_empty_alg = "{  \"keys\": [    {      \"kty\": \"oct\",      \"alg\": \"\",      \"kid\": \"AAECAwQFBgcICQoLDA0ODxAREhM\",      \"k\": \"BAUGBwgJCgsMDQ4PEBESEw\"    }  ]}";
    extract_jwk_keys_and_expect(jwks_with_empty_alg.as_bytes(), true, 1);

    // Alg is case sensitive.
    let jwks_with_lowercase_alg = "{  \"keys\": [    {      \"kty\": \"oct\",      \"alg\": \"a128kw\",      \"kid\": \"AAECAwQFBgcICQoLDA0ODxAREhM\",      \"k\": \"BAUGBwgJCgsMDQ4PEBESEw\"    }  ]}";
    extract_jwk_keys_and_expect(jwks_with_lowercase_alg.as_bytes(), true, 1);

    // Wrong alg.
    let jwks_with_wrong_alg = "{  \"keys\": [    {      \"kty\": \"oct\",      \"alg\": \"RS256\",      \"kid\": \"AAECAwQFBgcICQoLDA0ODxAREhM\",      \"k\": \"BAUGBwgJCgsMDQ4PEBESEw\"    }  ]}";
    extract_jwk_keys_and_expect(jwks_with_wrong_alg.as_bytes(), true, 1);
}

#[test]
fn cdm_session_type() {
    extract_session_type_and_expect(
        b"{\"keys\":[{\"k\":\"AQI\",\"kid\":\"AQI\",\"kty\":\"oct\"}]}",
        true,
        CdmSessionType::Temporary,
    );
    extract_session_type_and_expect(
        b"{\"keys\":[{\"k\":\"AQI\",\"kid\":\"AQI\",\"kty\":\"oct\"}],\"type\":\"temporary\"}",
        true,
        CdmSessionType::Temporary,
    );
    extract_session_type_and_expect(
        b"{\"keys\":[{\"k\":\"AQI\",\"kid\":\"AQI\",\"kty\":\"oct\"}],\"type\":\"persistent-license\"}",
        true,
        CdmSessionType::PersistentLicense,
    );
    extract_session_type_and_expect(
        b"{\"keys\":[{\"k\":\"AQI\",\"kid\":\"AQI\",\"kty\":\"oct\"}],\"type\":\"unknown\"}",
        false,
        CdmSessionType::Temporary,
    );
    extract_session_type_and_expect(
        b"{\"keys\":[{\"k\":\"AQI\",\"kid\":\"AQI\",\"kty\":\"oct\"}],\"type\":3}",
        false,
        CdmSessionType::Temporary,
    );
}

#[test]
fn create_license() {
    create_license_and_expect(
        &DATA1,
        CdmSessionType::Temporary,
        "{\"kids\":[\"AQI\"],\"type\":\"temporary\"}",
    );
    create_license_and_expect(
        &DATA1,
        CdmSessionType::PersistentLicense,
        "{\"kids\":[\"AQI\"],\"type\":\"persistent-license\"}",
    );
    create_license_and_expect(
        &DATA2,
        CdmSessionType::Temporary,
        "{\"kids\":[\"AQIDBA\"],\"type\":\"temporary\"}",
    );
    create_license_and_expect(
        &DATA3,
        CdmSessionType::PersistentLicense,
        "{\"kids\":[\"AQIDBAUGBwgJCgsMDQ4PEA\"],\"type\":\"persistent-license\"}",
    );
}

#[test]
fn extract_license() {
    extract_key_from_license_and_expect(
        b"{\"kids\":[\"AQI\"],\"type\":\"temporary\"}",
        true,
        &DATA1,
    );
    extract_key_from_license_and_expect(
        b"{\"kids\":[\"AQIDBA\"],\"type\":\"temporary\"}",
        true,
        &DATA2,
    );
    extract_key_from_license_and_expect(
        b"{\"kids\":[\"AQIDBAUGBwgJCgsMDQ4PEA\"],\"type\":\"persistent\"}",
        true,
        &DATA3,
    );

    // Try some incorrect JSON.
    extract_key_from_license_and_expect(b"", false, &[]);
    extract_key_from_license_and_expect(b"!@#$%^&*()", false, &[]);

    // Valid JSON, but not a dictionary.
    extract_key_from_license_and_expect(b"6", false, &[]);
    extract_key_from_license_and_expect(b"[\"AQI\"]", false, &[]);

    // Dictionary, but missing expected tag.
    extract_key_from_license_and_expect(b"{\"kid\":[\"AQI\"]}", false, &[]);

    // Correct tag, but empty list.
    extract_key_from_license_and_expect(b"{\"kids\":[]}", false, &[]);

    // Correct tag, but list doesn't contain a string.
    extract_key_from_license_and_expect(b"{\"kids\":[[\"AQI\"]]}", false, &[]);

    // Correct tag, but invalid base64 encoding.
    extract_key_from_license_and_expect(b"{\"kids\":[\"!@#$%^&*()\"]}", false, &[]);
}

#[test]
fn base64url_encoding() {
    let data1: [u8; 7] = [0xfb, 0xfd, 0xfb, 0xfd, 0xfb, 0xfd, 0xfb];

    // Verify that `data1` contains invalid base64url characters '+' and '/' and
    // is padded with = when converted to base64.
    let encoded_text = chromium_base::strings::base64_encode(&data1);
    assert_eq!(encoded_text, "+/37/fv9+w==");
    assert!(encoded_text.contains('+'));
    assert!(encoded_text.contains('/'));
    assert!(encoded_text.contains('='));

    // base64url characters '-' and '_' not in base64 encoding.
    assert!(!encoded_text.contains('-'));
    assert!(!encoded_text.contains('_'));

    create_license_and_expect(
        &data1,
        CdmSessionType::Temporary,
        "{\"kids\":[\"-_37_fv9-w\"],\"type\":\"temporary\"}",
    );
    extract_key_from_license_and_expect(
        b"{\"kids\":[\"-_37_fv9-w\"],\"type\":\"temporary\"}",
        true,
        &data1,
    );
}

#[test]
fn multiple_keys() {
    let key_ids: KeyIdList = vec![DATA1.to_vec(), DATA2.to_vec(), DATA3.to_vec()];
    let result = create_license_request(&key_ids, CdmSessionType::Temporary);
    assert_eq!(
        "{\"kids\":[\"AQI\",\"AQIDBA\",\"AQIDBAUGBwgJCgsMDQ4PEA\"],\"type\":\"temporary\"}",
        String::from_utf8(result).expect("ASCII")
    );
}

#[test]
fn extract_key_ids() {
    let mut key_ids = KeyIdList::new();
    let mut error_message = String::new();

    assert!(extract_key_ids_from_key_ids_init_data(
        b"{\"kids\":[\"AQI\"]}",
        &mut key_ids,
        &mut error_message
    ));
    assert_eq!(1, key_ids.len());
    assert_eq!(0, error_message.len());
    verify_key_id(&key_ids[0], &DATA1);

    assert!(extract_key_ids_from_key_ids_init_data(
        b"{\"kids\":[\"AQI\",\"AQIDBA\",\"AQIDBAUGBwgJCgsMDQ4PEA\"]}",
        &mut key_ids,
        &mut error_message
    ));
    assert_eq!(3, key_ids.len());
    assert_eq!(0, error_message.len());
    verify_key_id(&key_ids[0], &DATA1);
    verify_key_id(&key_ids[1], &DATA2);
    verify_key_id(&key_ids[2], &DATA3);

    // Expect failure when non-ascii.
    assert!(!extract_key_ids_from_key_ids_init_data(
        b"This is not ASCII due to \xff\xfe\x0a in it.",
        &mut key_ids,
        &mut error_message
    ));
    assert_eq!(3, key_ids.len()); // `key_ids` should be unchanged.
    assert_eq!(
        error_message,
        "Non ASCII: This is not ASCII due to \\u00FF\\u00FE\\n in it."
    );

    // Expect failure when not JSON or not a dictionary.
    assert!(!extract_key_ids_from_key_ids_init_data(
        b"This is invalid.",
        &mut key_ids,
        &mut error_message
    ));
    assert_eq!(3, key_ids.len());
    assert_eq!(error_message, "Not valid JSON: This is invalid.");

    assert!(!extract_key_ids_from_key_ids_init_data(
        b"6",
        &mut key_ids,
        &mut error_message
    ));
    assert_eq!(3, key_ids.len());
    assert_eq!(error_message, "Not valid JSON: 6");

    assert!(!extract_key_ids_from_key_ids_init_data(
        b"This is a very long string that is longer than 64 characters and is invalid.",
        &mut key_ids,
        &mut error_message
    ));
    assert_eq!(3, key_ids.len());
    assert_eq!(
        error_message,
        "Not valid JSON: This is a very long string that is longer than 64 characters ..."
    );

    // Expect failure when "kids" not specified.
    assert!(!extract_key_ids_from_key_ids_init_data(
        b"{\"keys\":[\"AQI\"]}",
        &mut key_ids,
        &mut error_message
    ));
    assert_eq!(3, key_ids.len());
    assert_eq!(error_message, "Missing 'kids' parameter or not a list");

    // Expect failure when invalid key_ids specified.
    assert!(!extract_key_ids_from_key_ids_init_data(
        b"{\"kids\":[1]}",
        &mut key_ids,
        &mut error_message
    ));
    assert_eq!(3, key_ids.len());
    assert_eq!(error_message, "'kids'[0] is not string.");

    assert!(!extract_key_ids_from_key_ids_init_data(
        b"{\"kids\": {\"id\":\"AQI\" }}",
        &mut key_ids,
        &mut error_message
    ));
    assert_eq!(3, key_ids.len());
    assert_eq!(error_message, "Missing 'kids' parameter or not a list");

    // Expect failure when non-base64 key_ids specified.
    assert!(!extract_key_ids_from_key_ids_init_data(
        b"{\"kids\":[\"AQI+\"]}",
        &mut key_ids,
        &mut error_message
    ));
    assert_eq!(3, key_ids.len());
    assert_eq!(
        error_message,
        "'kids'[0] is not valid base64url encoded. Value: AQI+"
    );

    assert!(!extract_key_ids_from_key_ids_init_data(
        b"{\"kids\":[\"AQI\",\"AQI/\"]}",
        &mut key_ids,
        &mut error_message
    ));
    assert_eq!(3, key_ids.len());
    assert_eq!(
        error_message,
        "'kids'[1] is not valid base64url encoded. Value: AQI/"
    );
}

#[test]
fn create_init_data() {
    let mut key_ids = KeyIdList::new();
    key_ids.push(DATA1.to_vec());
    let init_data1 = create_key_ids_init_data(&key_ids);
    assert_eq!(init_data1, b"{\"kids\":[\"AQI\"]}");

    key_ids.push(DATA2.to_vec());
    let init_data2 = create_key_ids_init_data(&key_ids);
    assert_eq!(init_data2, b"{\"kids\":[\"AQI\",\"AQIDBA\"]}");

    key_ids.push(DATA3.to_vec());
    let init_data3 = create_key_ids_init_data(&key_ids);
    assert_eq!(
        init_data3,
        b"{\"kids\":[\"AQI\",\"AQIDBA\",\"AQIDBAUGBwgJCgsMDQ4PEA\"]}"
    );

    // The release message has the same content as the init data.
    assert_eq!(create_license_release_message(&key_ids), init_data3);
}
