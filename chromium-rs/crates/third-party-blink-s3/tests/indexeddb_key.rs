// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/indexeddb/indexeddb_key_unittest.cc`, for the
//! key type of `third_party-blink-s1`, which is `indexeddb_key.cc`.

use chromium_mojom::third_party::blink::public::mojom::indexeddb::indexeddb::IDBKeyType;
use third_party_blink_s1::indexeddb_key::IndexedDBKey;

// The value 3.14159 is the C++ test input; the estimate does not depend on it.
#[allow(clippy::approx_constant)]
#[test]
fn key_size_estimates() {
    let mut keys = Vec::new();
    let mut estimates = Vec::new();

    keys.push(IndexedDBKey::default());
    estimates.push(16); // Overhead.

    keys.push(IndexedDBKey::with_type(IDBKeyType::None));
    estimates.push(16);

    let number = 3.14159;
    keys.push(IndexedDBKey::from_number(number, IDBKeyType::Number));
    estimates.push(24); // Overhead + sizeof(double).

    let date = 1370884329.0;
    keys.push(IndexedDBKey::from_number(date, IDBKeyType::Date));
    estimates.push(24); // Overhead + sizeof(double).

    let string = vec![u16::from(b'X'); 1024];
    keys.push(IndexedDBKey::from_string(string));
    // Overhead + string length * sizeof(char16_t).
    estimates.push(2064);

    let array_size = 1024;
    let value = 123.456;
    let array: Vec<IndexedDBKey> = (0..array_size)
        .map(|_| IndexedDBKey::from_number(value, IDBKeyType::Number))
        .collect();
    keys.push(IndexedDBKey::from_array(array));
    // Overhead + array length * (Overhead + sizeof(double)).
    estimates.push(24592);

    assert_eq!(keys.len(), estimates.len());
    for (estimate, key) in estimates.iter().zip(keys.iter()) {
        assert_eq!(*estimate, key.size_estimate());
    }
}

#[test]
fn numeric_validity() {
    let nan = f64::NAN;
    let infinity = f64::INFINITY;
    assert!(IndexedDBKey::from_number(0.0, IDBKeyType::Number).is_valid());
    assert!(IndexedDBKey::from_number(infinity, IDBKeyType::Number).is_valid());
    assert!(IndexedDBKey::from_number(-infinity, IDBKeyType::Number).is_valid());
    assert!(!IndexedDBKey::from_number(nan, IDBKeyType::Number).is_valid());
    assert!(IndexedDBKey::from_number(0.0, IDBKeyType::Date).is_valid());
    assert!(!IndexedDBKey::from_number(infinity, IDBKeyType::Date).is_valid());
    assert!(!IndexedDBKey::from_number(-infinity, IDBKeyType::Date).is_valid());
    assert!(!IndexedDBKey::from_number(nan, IDBKeyType::Date).is_valid());
}

#[test]
fn array_validity() {
    let array = vec![
        IndexedDBKey::from_number(1.0, IDBKeyType::Number),
        IndexedDBKey::from_number(f64::NAN, IDBKeyType::Number),
    ];
    assert!(!IndexedDBKey::from_array(array).is_valid());
}
