// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cbor/rust/wrapper/functions.h` and `functions.cc`.
//!
//! The functions write into a `cbor::Value` that the caller owns, as the C++
//! functions write into a `cbor::Value&`.

use std::cmp::Ordering;

use components_cbor_s1::values::{ArrayValue, Less, MapValue, Value};

/// `cbor::rust::MapBuilder`: collects the entries of a map, then builds the
/// map with [`MapBuilder::finish_into`].
#[derive(Debug, Default)]
pub struct MapBuilder {
    entries: Vec<(Value, Value)>,
}

impl MapBuilder {
    /// `MapBuilder::MapBuilder`.
    pub fn new() -> Self {
        MapBuilder {
            entries: Vec::new(),
        }
    }

    /// `MapBuilder::InsertInt`: adds an entry with an integer key and returns
    /// the value slot, which the caller sets.
    pub fn insert_int(&mut self, key: i64) -> &mut Value {
        self.push_entry(Value::Integer(key))
    }

    /// `MapBuilder::InsertBytestring`: adds an entry with a byte string key.
    pub fn insert_bytestring(&mut self, key: &[u8]) -> &mut Value {
        self.push_entry(Value::ByteString(key.to_vec()))
    }

    /// `MapBuilder::InsertString`: adds an entry with a text string key.
    pub fn insert_string(&mut self, key: &str) -> &mut Value {
        self.push_entry(Value::String(key.to_string()))
    }

    /// `MapBuilder::FinishInto`: builds the map into `out`. The entries are
    /// taken from the builder, as `std::move` does in C++. The builder is then
    /// empty.
    pub fn finish_into(&mut self, out: &mut Value) {
        let entries = std::mem::take(&mut self.entries);
        *out = Value::Map(MapValue::from_sorted_unique(entries));
    }

    /// Returns the value slot of `key`. A new key is added with a null value
    /// in its sorted place. A key that is already there gives its existing
    /// slot, so the map keeps one entry for each key.
    fn push_entry(&mut self, key: Value) -> &mut Value {
        let less = Less;
        let search = self.entries.binary_search_by(|(existing, _)| {
            if less.call(existing, &key) {
                Ordering::Less
            } else if less.call(&key, existing) {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        });
        let index = match search {
            Ok(index) => index,
            Err(index) => {
                self.entries.insert(index, (key, Value::Null));
                index
            }
        };
        &mut self.entries[index].1
    }
}

/// `cbor::rust::set_int`.
pub fn set_int(out: &mut Value, val: i64) {
    *out = Value::Integer(val);
}

/// `cbor::rust::set_bool`.
pub fn set_bool(out: &mut Value, val: bool) {
    *out = Value::Bool(val);
}

/// `cbor::rust::set_null`.
pub fn set_null(out: &mut Value) {
    *out = Value::Null;
}

/// `cbor::rust::set_undefined`.
pub fn set_undefined(out: &mut Value) {
    *out = Value::Undefined;
}

/// `cbor::rust::set_bytestring`: the bytes are copied as they are.
pub fn set_bytestring(out: &mut Value, val: &[u8]) {
    *out = Value::ByteString(val.to_vec());
}

/// `cbor::rust::set_string`.
pub fn set_string(out: &mut Value, val: &str) {
    *out = Value::String(val.to_string());
}

/// `cbor::rust::set_invalid_utf8`: a text string whose bytes are not UTF-8.
pub fn set_invalid_utf8(out: &mut Value, val: &[u8]) {
    *out = Value::InvalidUtf8(val.to_vec());
}

/// `cbor::rust::init_array`: makes `out` an empty array.
pub fn init_array(out: &mut Value) {
    *out = Value::Array(ArrayValue::new());
}

/// `cbor::rust::array_append`: appends a null value to `array` and returns the
/// new slot.
///
/// # Panics
///
/// Panics if `array` is not an array, as the C++ `GetArray()` CHECKs.
pub fn array_append(array: &mut Value) -> &mut Value {
    match array {
        Value::Array(items) => {
            items.push(Value::Null);
            match items.last_mut() {
                Some(slot) => slot,
                // The item was pushed just above.
                None => unreachable!("an item was pushed just before"),
            }
        }
        _ => panic!("array_append needs an array value"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_builder_sorts_and_keeps_values() {
        let mut builder = MapBuilder::new();
        *builder.insert_string("b") = Value::Integer(2);
        *builder.insert_int(1) = Value::Bool(true);
        builder.insert_bytestring(b"a").clone_from(&Value::Null);
        let mut out = Value::Null;
        builder.finish_into(&mut out);
        let Value::Map(map) = &out else {
            panic!("the builder makes a map");
        };
        assert_eq!(map.len(), 3);
        assert_eq!(map.get(&Value::Integer(1)), Some(&Value::Bool(true)));
        assert_eq!(
            map.get(&Value::String("b".to_string())),
            Some(&Value::Integer(2))
        );
        assert_eq!(
            map.get(&Value::ByteString(b"a".to_vec())),
            Some(&Value::Null)
        );
        // The builder is empty after it is finished.
        let mut second = Value::Null;
        builder.finish_into(&mut second);
        let Value::Map(empty) = &second else {
            panic!("the builder makes a map");
        };
        assert!(empty.is_empty());
    }

    #[test]
    fn setters_write_the_expected_values() {
        let mut value = Value::Null;
        set_int(&mut value, -7);
        assert_eq!(value, Value::Integer(-7));
        set_bool(&mut value, false);
        assert_eq!(value, Value::Bool(false));
        set_null(&mut value);
        assert_eq!(value, Value::Null);
        set_undefined(&mut value);
        assert_eq!(value, Value::Undefined);
        set_bytestring(&mut value, &[0xff, 0x00]);
        assert_eq!(value, Value::ByteString(vec![0xff, 0x00]));
        set_string(&mut value, "text");
        assert_eq!(value, Value::String("text".to_string()));
        set_invalid_utf8(&mut value, &[0xc3, 0x28]);
        assert_eq!(value, Value::InvalidUtf8(vec![0xc3, 0x28]));
    }

    #[test]
    fn array_append_adds_null_slots_in_order() {
        let mut array = Value::Null;
        init_array(&mut array);
        set_int(array_append(&mut array), 1);
        set_string(array_append(&mut array), "two");
        assert_eq!(
            array,
            Value::Array(vec![Value::Integer(1), Value::String("two".to_string())])
        );
    }

    #[test]
    #[should_panic(expected = "array_append needs an array value")]
    fn array_append_panics_on_a_non_array() {
        let mut value = Value::Integer(1);
        array_append(&mut value);
    }
}
