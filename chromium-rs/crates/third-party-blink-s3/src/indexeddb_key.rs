// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/indexeddb/indexeddb_key.cc`.
//!
//! The methods of `blink::IndexedDBKey` are in `third_party_blink_s1::indexeddb_key`,
//! with the data of the key. The constructors, `IsValid`, `IsLessThan`,
//! `Equals`, `HasHoles`, `Clone`, `FillHoles` and `DebugString` are those
//! methods. This module has what the `.cc` file adds: the helpers of its
//! anonymous namespace, `kOverheadSize`, and `CompareTo`, which is private in
//! the other crate and is given here by its public methods.

use chromium_mojom::third_party::blink::public::mojom::indexeddb::indexeddb::IDBKeyType;
pub use third_party_blink_s1::indexeddb_key::IndexedDBKey;

/// `kOverheadSize`: the bookkeeping of a key, in bytes. The size estimates of
/// `third_party_blink_s1::indexeddb_key` use the same value, and a test checks
/// it.
pub const OVERHEAD_SIZE: usize = 16;

/// `CalculateArraySize`: the sum of the size estimates of the keys, in the
/// order of the list. The sum wraps, as the C++ `size_t` sum does.
pub fn calculate_array_size(keys: &[IndexedDBKey]) -> usize {
    keys.iter()
        .fold(0usize, |size, key| size.wrapping_add(key.size_estimate()))
}

/// `Compare`: uses only `<`, so NaN compares equal to every value.
pub fn compare<T: PartialOrd>(a: &T, b: &T) -> i32 {
    if a < b {
        -1
    } else if b < a {
        1
    } else {
        0
    }
}

/// `IndexedDBKey::CompareTo`: negative, zero or positive as `key` sorts before,
/// with, or after `other`. The method of the key type that is private to the
/// other crate gives the same sign as `equals` and `is_less_than`, which are
/// public and are defined by it.
pub fn compare_to(key: &IndexedDBKey, other: &IndexedDBKey) -> i32 {
    if key.equals(other) {
        0
    } else if key.is_less_than(other) {
        -1
    } else {
        1
    }
}

/// `IndexedDBKey()`: a key of type None.
pub fn key_default() -> IndexedDBKey {
    IndexedDBKey::default()
}

/// `IndexedDBKey(IDBKeyType)`. The type must be None or Invalid.
pub fn key_with_type(key_type: IDBKeyType) -> IndexedDBKey {
    IndexedDBKey::with_type(key_type)
}

/// `IndexedDBKey(double, IDBKeyType)`. The type must be Number or Date.
pub fn key_from_number(number: f64, key_type: IDBKeyType) -> IndexedDBKey {
    IndexedDBKey::from_number(number, key_type)
}

/// `IndexedDBKey(KeyArray)`.
pub fn key_from_array(array: Vec<IndexedDBKey>) -> IndexedDBKey {
    IndexedDBKey::from_array(array)
}

/// `IndexedDBKey(std::string)`: a binary key.
pub fn key_from_binary(binary: Vec<u8>) -> IndexedDBKey {
    IndexedDBKey::from_binary(binary)
}

/// `IndexedDBKey(std::u16string)`: a string key.
pub fn key_from_string(string: Vec<u16>) -> IndexedDBKey {
    IndexedDBKey::from_string(string)
}

/// `IndexedDBKey::IsValid`.
pub fn is_valid(key: &IndexedDBKey) -> bool {
    key.is_valid()
}

/// `IndexedDBKey::IsLessThan`.
pub fn is_less_than(key: &IndexedDBKey, other: &IndexedDBKey) -> bool {
    key.is_less_than(other)
}

/// `IndexedDBKey::Equals`.
pub fn equals(key: &IndexedDBKey, other: &IndexedDBKey) -> bool {
    key.equals(other)
}

/// `IndexedDBKey::HasHoles`.
pub fn has_holes(key: &IndexedDBKey) -> bool {
    key.has_holes()
}

/// `IndexedDBKey::FillHoles`.
pub fn fill_holes(key: &IndexedDBKey, primary_key: &IndexedDBKey) -> IndexedDBKey {
    key.fill_holes(primary_key)
}

/// `IndexedDBKey::DebugString`.
pub fn debug_string(key: &IndexedDBKey) -> String {
    key.debug_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructors_and_methods_are_the_key_methods() {
        let none = key_with_type(IDBKeyType::None);
        assert!(!is_valid(&none));
        assert_eq!(key_default().size_estimate(), none.size_estimate());

        let number = key_from_number(2.5, IDBKeyType::Number);
        assert!(is_valid(&number));
        assert_eq!(number.number(), 2.5);
        let binary = key_from_binary(vec![0xfe, 0x00]);
        assert_eq!(binary.binary(), &[0xfe, 0x00]);
        let string = key_from_string(vec![0x0041, 0xd800]);
        assert_eq!(string.string(), &[0x0041, 0xd800]);
        let array = key_from_array(vec![none.clone(), number.clone()]);
        assert!(has_holes(&array));
        assert!(!has_holes(&number));
        let filled = fill_holes(&array, &string);
        assert_eq!(filled.array()[0].string(), string.string());
        assert!(equals(&number, &key_from_number(2.5, IDBKeyType::Number)));
        assert!(!is_less_than(&number, &number));
        assert_eq!(debug_string(&number), "IDBKey{number: 2.5}");
    }

    #[test]
    fn overhead_is_the_size_of_a_key_without_data() {
        assert_eq!(IndexedDBKey::default().size_estimate(), OVERHEAD_SIZE);
        assert_eq!(
            IndexedDBKey::with_type(IDBKeyType::None).size_estimate(),
            OVERHEAD_SIZE
        );
    }

    #[test]
    fn calculate_array_size_sums_the_estimates() {
        let keys = vec![
            IndexedDBKey::default(),
            IndexedDBKey::from_number(1.0, IDBKeyType::Number),
            IndexedDBKey::from_binary(vec![1, 2, 3]),
        ];
        // 16 + 24 + (16 + 3)
        assert_eq!(calculate_array_size(&keys), 59);
        assert_eq!(calculate_array_size(&[]), 0);
        let array = IndexedDBKey::from_array(keys.clone());
        assert_eq!(array.size_estimate(), OVERHEAD_SIZE + 59);
    }

    #[test]
    fn compare_uses_only_less_than() {
        assert_eq!(compare(&1, &2), -1);
        assert_eq!(compare(&2, &1), 1);
        assert_eq!(compare(&2, &2), 0);
        // A NaN is neither less nor greater, so it compares equal.
        assert_eq!(compare(&f64::NAN, &1.0), 0);
        assert_eq!(compare(&1.0, &f64::NAN), 0);
    }

    #[test]
    fn compare_to_has_the_sign_of_equals_and_less_than() {
        let one = IndexedDBKey::from_number(1.0, IDBKeyType::Number);
        let two = IndexedDBKey::from_number(2.0, IDBKeyType::Number);
        assert_eq!(compare_to(&one, &two), -1);
        assert_eq!(compare_to(&two, &one), 1);
        assert_eq!(compare_to(&one, &one), 0);

        let keys = [
            IndexedDBKey::from_number(1.0, IDBKeyType::Number),
            IndexedDBKey::from_number(1.0, IDBKeyType::Date),
            IndexedDBKey::from_binary(vec![0x00, 0xff]),
            IndexedDBKey::from_string(vec![0x61]),
            IndexedDBKey::from_array(vec![one.clone()]),
            IndexedDBKey::from_array(vec![one.clone(), two.clone()]),
        ];
        for a in &keys {
            for b in &keys {
                let ordering = compare_to(a, b);
                assert_eq!(ordering, -compare_to(b, a));
                assert_eq!(ordering == 0, a.equals(b));
                assert_eq!(ordering < 0, a.is_less_than(b));
            }
        }
    }

    #[test]
    fn compare_to_orders_binary_keys_by_their_bytes() {
        let short = IndexedDBKey::from_binary(vec![0x01]);
        let long = IndexedDBKey::from_binary(vec![0x01, 0x00]);
        // A key that is a prefix of another sorts first.
        assert_eq!(compare_to(&short, &long), -1);
        let high = IndexedDBKey::from_binary(vec![0xff]);
        assert_eq!(compare_to(&high, &long), 1);
    }
}
