// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `google_keys.rs`, ported from `google_keys_unittest.cc`.

use super::*;

/// Expected 5-byte key IDs including the leading 0x00 byte.
const EXPECTED_DEFAULT_VA_ENCRYPTION_KEY_ID: [u8; 5] = [0x00, 0x4a, 0xe2, 0xdc, 0xae];
const EXPECTED_TEST_VA_ENCRYPTION_KEY_ID: [u8; 5] = [0x00, 0xef, 0x22, 0x0f, 0xb0];

#[test]
fn va_encryption_key_ids() {
    let google_keys = GoogleKeys::new();
    assert_eq!(
        google_keys.va_encryption_key(VAType::DefaultVa).key_id(),
        EXPECTED_DEFAULT_VA_ENCRYPTION_KEY_ID
    );
    assert_eq!(
        google_keys.va_encryption_key(VAType::TestVa).key_id(),
        EXPECTED_TEST_VA_ENCRYPTION_KEY_ID
    );
}

#[test]
fn va_signing_keys_have_no_key_id() {
    let google_keys = GoogleKeys::new();
    assert!(!google_keys.va_signing_key(VAType::DefaultVa).has_key_id());
    assert!(!google_keys.va_signing_key(VAType::TestVa).has_key_id());
}
