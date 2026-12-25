// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/decrypt_config_unittest.cc`.

use super::*;

const DEFAULT_KEY_ID: &[u8] = b"key_id";
const DEFAULT_IV: &[u8] = b"1234567890123456";
const ALTERNATE_KEY_ID: &[u8] = b"alternate";
const ALTERNATE_IV: &[u8] = b"abcdefghijklmnop";

fn sub(clear_bytes: u32, cypher_bytes: u32) -> SubsampleEntry {
    SubsampleEntry::new(clear_bytes, cypher_bytes)
}

fn pattern(crypt: u32, skip: u32) -> Option<EncryptionPattern> {
    EncryptionPattern::create(crypt, skip)
}

#[test]
fn cenc_construction() {
    let config = DecryptConfig::create_cenc_config(DEFAULT_KEY_ID, DEFAULT_IV, &[]);
    assert_eq!(config.key_id(), DEFAULT_KEY_ID);
    assert_eq!(config.iv(), DEFAULT_IV);
    assert_eq!(config.subsamples().len(), 0);
    assert_eq!(config.encryption_scheme(), EncryptionScheme::Cenc);

    // Now with single subsample entry.
    let config = DecryptConfig::create_cenc_config(ALTERNATE_KEY_ID, DEFAULT_IV, &[sub(1, 2)]);
    assert_eq!(config.key_id(), ALTERNATE_KEY_ID);
    assert_eq!(config.iv(), DEFAULT_IV);
    assert_eq!(config.subsamples().len(), 1);
    assert_eq!(config.subsamples()[0].clear_bytes, 1);
    assert_eq!(config.subsamples()[0].cypher_bytes, 2);
    assert_eq!(config.encryption_scheme(), EncryptionScheme::Cenc);

    // Now with multiple subsample entries.
    let config = DecryptConfig::create_cenc_config(
        DEFAULT_KEY_ID,
        ALTERNATE_IV,
        &[sub(1, 2), sub(3, 4), sub(5, 6), sub(7, 8)],
    );
    assert_eq!(config.key_id(), DEFAULT_KEY_ID);
    assert_eq!(config.iv(), ALTERNATE_IV);
    assert_eq!(config.subsamples().len(), 4);
    assert_eq!(config.subsamples()[1].clear_bytes, 3);
    assert_eq!(config.subsamples()[3].cypher_bytes, 8);
    assert_eq!(config.encryption_scheme(), EncryptionScheme::Cenc);
}

#[test]
fn cbcs_construction() {
    let config = DecryptConfig::create_cbcs_config(DEFAULT_KEY_ID, DEFAULT_IV, &[], pattern(1, 2));
    assert_eq!(config.key_id(), DEFAULT_KEY_ID);
    assert_eq!(config.iv(), DEFAULT_IV);
    assert_eq!(config.subsamples().len(), 0);
    assert_eq!(config.encryption_scheme(), EncryptionScheme::Cbcs);
    assert!(config.has_pattern());
    let p = config.encryption_pattern().expect("pattern");
    assert_eq!(p.crypt_byte_block(), 1);
    assert_eq!(p.skip_byte_block(), 2);

    // Now with multiple subsample entries.
    let config = DecryptConfig::create_cbcs_config(
        DEFAULT_KEY_ID,
        ALTERNATE_IV,
        &[sub(1, 2), sub(3, 4), sub(5, 6), sub(7, 8)],
        pattern(1, 0),
    );
    assert_eq!(config.key_id(), DEFAULT_KEY_ID);
    assert_eq!(config.iv(), ALTERNATE_IV);
    assert_eq!(config.subsamples().len(), 4);
    assert_eq!(config.subsamples()[0].clear_bytes, 1);
    assert_eq!(config.subsamples()[0].cypher_bytes, 2);
    assert_eq!(config.subsamples()[3].clear_bytes, 7);
    assert_eq!(config.subsamples()[3].cypher_bytes, 8);
    assert_eq!(config.encryption_scheme(), EncryptionScheme::Cbcs);
    assert!(config.has_pattern());
    let p = config.encryption_pattern().expect("pattern");
    assert_eq!(p.crypt_byte_block(), 1);
    assert_eq!(p.skip_byte_block(), 0);

    // Now without pattern.
    let config =
        DecryptConfig::create_cbcs_config(ALTERNATE_KEY_ID, DEFAULT_IV, &[sub(1, 2)], None);
    assert_eq!(config.key_id(), ALTERNATE_KEY_ID);
    assert_eq!(config.iv(), DEFAULT_IV);
    assert_eq!(config.subsamples().len(), 1);
    assert_eq!(config.subsamples()[0].clear_bytes, 1);
    assert_eq!(config.subsamples()[0].cypher_bytes, 2);
    assert_eq!(config.encryption_scheme(), EncryptionScheme::Cbcs);
    assert!(!config.has_pattern());
}

#[test]
fn matches() {
    let config1 = DecryptConfig::create_cenc_config(DEFAULT_KEY_ID, DEFAULT_IV, &[]);
    assert!(config1.matches(&config1));

    let config2 = DecryptConfig::create_cbcs_config(DEFAULT_KEY_ID, DEFAULT_IV, &[], pattern(1, 2));
    assert!(config2.matches(&config2));

    assert!(!config1.matches(&config2));
    assert!(!config2.matches(&config1));
}

#[test]
fn cenc_matches() {
    let config1 = DecryptConfig::create_cenc_config(DEFAULT_KEY_ID, DEFAULT_IV, &[]);
    assert!(config1.matches(&config1));

    // Different key_id.
    let config2 = DecryptConfig::create_cenc_config(ALTERNATE_KEY_ID, DEFAULT_IV, &[]);
    assert!(!config1.matches(&config2));
    assert!(!config2.matches(&config1));

    // Different IV.
    let config3 = DecryptConfig::create_cenc_config(DEFAULT_KEY_ID, ALTERNATE_IV, &[]);
    assert!(!config1.matches(&config3));
    assert!(!config2.matches(&config3));
    assert!(!config3.matches(&config1));
    assert!(!config3.matches(&config2));

    // Different subsamples.
    let config4 = DecryptConfig::create_cenc_config(
        DEFAULT_KEY_ID,
        DEFAULT_IV,
        &[sub(1, 2), sub(3, 4), sub(5, 6), sub(7, 8)],
    );
    assert!(!config1.matches(&config4));
    assert!(!config2.matches(&config4));
    assert!(!config3.matches(&config4));
    assert!(!config4.matches(&config1));
    assert!(!config4.matches(&config2));
    assert!(!config4.matches(&config3));
}

#[test]
fn cbcs_matches() {
    let config1 = DecryptConfig::create_cbcs_config(DEFAULT_KEY_ID, DEFAULT_IV, &[], pattern(1, 2));
    assert!(config1.matches(&config1));

    // Different key_id.
    let config2 =
        DecryptConfig::create_cbcs_config(ALTERNATE_KEY_ID, DEFAULT_IV, &[], pattern(1, 2));
    assert!(!config1.matches(&config2));
    assert!(!config2.matches(&config1));

    // Different IV.
    let config3 =
        DecryptConfig::create_cbcs_config(DEFAULT_KEY_ID, ALTERNATE_IV, &[], pattern(1, 2));
    assert!(!config1.matches(&config3));
    assert!(!config2.matches(&config3));
    assert!(!config3.matches(&config1));
    assert!(!config3.matches(&config2));

    // Different subsamples.
    let config4 = DecryptConfig::create_cbcs_config(
        DEFAULT_KEY_ID,
        DEFAULT_IV,
        &[sub(1, 2), sub(3, 4), sub(5, 6)],
        pattern(1, 2),
    );
    assert!(!config1.matches(&config4));
    assert!(!config2.matches(&config4));
    assert!(!config3.matches(&config4));
    assert!(!config4.matches(&config1));
    assert!(!config4.matches(&config2));
    assert!(!config4.matches(&config3));

    // Different pattern.
    let config5 = DecryptConfig::create_cbcs_config(DEFAULT_KEY_ID, DEFAULT_IV, &[], pattern(5, 6));
    assert!(!config1.matches(&config5));
    assert!(!config2.matches(&config5));
    assert!(!config3.matches(&config5));
    assert!(!config4.matches(&config5));
    assert!(!config5.matches(&config1));
    assert!(!config5.matches(&config2));
    assert!(!config5.matches(&config3));
    assert!(!config5.matches(&config4));

    // Without pattern.
    let config6 = DecryptConfig::create_cbcs_config(DEFAULT_KEY_ID, DEFAULT_IV, &[], None);
    assert!(!config1.matches(&config6));
    assert!(!config5.matches(&config6));
    assert!(!config6.matches(&config1));
    assert!(!config6.matches(&config5));
}

#[test]
fn output() {
    // The C++ test only streams the configs and checks nothing. Here the output
    // is checked against the format that the C++ `Print` writes.
    let config = DecryptConfig::create_cenc_config(DEFAULT_KEY_ID, DEFAULT_IV, &[]);
    assert_eq!(
        config.to_string(),
        "key_id:'6B65795F6964' iv:'31323334353637383930313233343536' scheme:CENC subsamples:[]"
    );

    let config = DecryptConfig::create_cenc_config(
        ALTERNATE_KEY_ID,
        ALTERNATE_IV,
        &[sub(1, 2), sub(3, 4), sub(5, 6)],
    );
    assert_eq!(
        config.to_string(),
        "key_id:'616C7465726E617465' iv:'6162636465666768696A6B6C6D6E6F70' scheme:CENC \
         subsamples:[(clear:1, cypher:2)(clear:3, cypher:4)(clear:5, cypher:6)]"
    );

    let config = DecryptConfig::create_cbcs_config(DEFAULT_KEY_ID, DEFAULT_IV, &[], None);
    assert_eq!(
        config.to_string(),
        "key_id:'6B65795F6964' iv:'31323334353637383930313233343536' scheme:CBCS subsamples:[]"
    );

    let config = DecryptConfig::create_cbcs_config(
        ALTERNATE_KEY_ID,
        ALTERNATE_IV,
        &[sub(1, 2), sub(3, 4), sub(5, 6), sub(7, 8)],
        pattern(1, 2),
    );
    assert_eq!(
        config.to_string(),
        "key_id:'616C7465726E617465' iv:'6162636465666768696A6B6C6D6E6F70' scheme:CBCS \
         pattern:1:2 subsamples:[(clear:1, cypher:2)(clear:3, cypher:4)(clear:5, cypher:6)(clear:7, cypher:8)]"
    );
}

#[test]
#[should_panic]
fn empty_key_id_panics() {
    let _ = DecryptConfig::create_cenc_config(b"", DEFAULT_IV, &[]);
}

#[test]
#[should_panic]
fn short_iv_panics() {
    let _ = DecryptConfig::create_cenc_config(DEFAULT_KEY_ID, b"short", &[]);
}

#[test]
#[should_panic]
fn pattern_for_cenc_panics() {
    let _ = DecryptConfig::new(
        EncryptionScheme::Cenc,
        DEFAULT_KEY_ID,
        DEFAULT_IV,
        &[],
        pattern(1, 2),
    );
}

#[test]
fn copy_new_subsamples_iv_keeps_scheme_and_pattern() {
    let config = DecryptConfig::create_cbcs_config(DEFAULT_KEY_ID, DEFAULT_IV, &[], pattern(1, 2));
    let copy = config.copy_new_subsamples_iv(&[sub(4, 5)], ALTERNATE_IV);
    assert_eq!(copy.key_id(), DEFAULT_KEY_ID);
    assert_eq!(copy.iv(), ALTERNATE_IV);
    assert_eq!(copy.subsamples(), &[sub(4, 5)]);
    assert_eq!(copy.encryption_scheme(), EncryptionScheme::Cbcs);
    assert_eq!(copy.encryption_pattern(), pattern(1, 2));
}
