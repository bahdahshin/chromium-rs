// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cbor/values.h` and `values.cc`: CBOR values.
//!
//! The C++ `Value` is a tagged union of the types below. Here it is an enum,
//! and the C++ `Visit` is a `match`. `MapValue` is a sorted vector ordered by
//! [`Less`], which is what `base::flat_map` is.

use std::cmp::Ordering;

/// `Value::BinaryValue`.
pub type BinaryValue = Vec<u8>;

/// `Value::ArrayValue`.
pub type ArrayValue = Vec<Value>;

/// A CBOR value. Indefinite-length encodings and tags are not supported.
///
/// `InvalidUtf8` is a text string whose bytes are not valid UTF-8. The reader
/// produces it only when asked to, and the writer encodes it only with
/// `allow_invalid_utf8_for_testing`.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// `Value::null`.
    Null,
    /// `Value::undefined`.
    Undefined,
    /// A boolean, encoded as a simple value.
    Bool(bool),
    /// An integer in the range of `i64`. Negative values are encoded as
    /// `Type::Negative`.
    Integer(i64),
    /// A byte string, `Type::ByteString`.
    ByteString(BinaryValue),
    /// A text string, `Type::String`. Its bytes are valid UTF-8.
    String(String),
    /// An array, `Type::Array`.
    Array(ArrayValue),
    /// A map, `Type::Map`.
    Map(MapValue),
    /// A text string whose bytes are not valid UTF-8, `Type::InvalidUtf8`.
    InvalidUtf8(BinaryValue),
}

/// `Value::Type`. The discriminants are the CBOR major types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Type {
    Unsigned = 0,
    Negative = 1,
    ByteString = 2,
    String = 3,
    Array = 4,
    Map = 5,
    // TAG = 6, but not actually supported.
    SimpleValue = 7,
    InvalidUtf8 = -2,
}

impl std::fmt::Display for Type {
    /// `operator<<(std::ostream&, Value::Type)`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Type::Unsigned => "UNSIGNED",
            Type::Negative => "NEGATIVE",
            Type::ByteString => "BYTE_STRING",
            Type::String => "STRING",
            Type::Array => "ARRAY",
            Type::Map => "MAP",
            Type::SimpleValue => "SIMPLE_VALUE",
            Type::InvalidUtf8 => "INVALID_UTF8",
        };
        f.write_str(name)
    }
}

/// `Value::Less`: the order of map keys required by the CTAP2 canonical CBOR
/// encoding form.
#[derive(Clone, Copy, Debug, Default)]
pub struct Less;

impl Less {
    /// `Value::Less::operator()`. Keys must be integers, text strings, byte
    /// strings or invalid UTF-8 strings.
    pub fn call(&self, a: &Value, b: &Value) -> bool {
        Self::ordering(a, b) == Ordering::Less
    }

    /// The ordering that [`Less::call`] implements, as a three-way result.
    pub fn ordering(a: &Value, b: &Value) -> Ordering {
        debug_assert!(is_map_key(a) && is_map_key(b));

        // Per CTAP2 canonical CBOR encoding form:
        // *  If the major types are different, the one with the lower value
        //    in numerical order sorts earlier.
        let a_type = major_type(a);
        let b_type = major_type(b);
        if a_type != b_type {
            return (a_type as i32).cmp(&(b_type as i32));
        }

        // *  If two keys have different lengths, the shorter one sorts
        //    earlier;
        // *  If two keys have the same length, the one with the lower value
        //    in (byte-wise) lexical order sorts earlier.
        match a_type {
            Type::Unsigned => a.get_integer().cmp(&b.get_integer()),
            // For negative integers, the value closer to zero has shorter
            // length, and (byte-wise) lexical representation. So a sorts first
            // when it is greater.
            Type::Negative => b.get_integer().cmp(&a.get_integer()),
            Type::String => {
                let a_str = text_string(a);
                let b_str = text_string(b);
                (a_str.len(), a_str).cmp(&(b_str.len(), b_str))
            }
            Type::ByteString => {
                let a_bytes = a.get_bytestring();
                let b_bytes = b.get_bytestring();
                (a_bytes.len(), a_bytes).cmp(&(b_bytes.len(), b_bytes))
            }
            // `NOTREACHED()` in C++, which is fatal in every build.
            _ => panic!("not a map key type"),
        }
    }
}

fn is_map_key(v: &Value) -> bool {
    matches!(
        v,
        Value::Integer(_) | Value::String(_) | Value::ByteString(_) | Value::InvalidUtf8(_)
    )
}

// `Value::InvalidUTF8` is encoded as a text string (major type 3), so it sorts
// with `Value::Type::STRING` rather than by its negative enum value.
fn major_type(v: &Value) -> Type {
    match v {
        Value::InvalidUtf8(_) => Type::String,
        other => other.r#type(),
    }
}

fn text_string(v: &Value) -> &[u8] {
    match v {
        Value::String(s) => s.as_bytes(),
        Value::InvalidUtf8(bytes) => bytes,
        _ => &[],
    }
}

/// `Value::MapValue`: `base::flat_map<Value, Value, Less>`, a vector of
/// entries sorted by key, without duplicate keys.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapValue {
    entries: Vec<(Value, Value)>,
}

impl MapValue {
    /// Returns an empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the map has no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The entries in key order.
    pub fn iter(&self) -> impl Iterator<Item = (&Value, &Value)> {
        self.entries.iter().map(|(key, value)| (key, value))
    }

    /// The value for `key`, if there is one.
    pub fn get(&self, key: &Value) -> Option<&Value> {
        self.find(key)
            .ok()
            .and_then(|i| self.entries.get(i))
            .map(|(_, v)| v)
    }

    /// Whether `key` is in the map.
    pub fn contains_key(&self, key: &Value) -> bool {
        self.find(key).is_ok()
    }

    /// Inserts an entry. Like `flat_map::insert`, an existing entry is kept
    /// and the new one is dropped. Returns whether the entry was inserted.
    pub fn insert(&mut self, key: Value, value: Value) -> bool {
        match self.find(&key) {
            Ok(_) => false,
            Err(index) => {
                self.entries.insert(index, (key, value));
                true
            }
        }
    }

    /// Builds a map from entries that are already sorted by [`Less`] and have
    /// no duplicate keys, like `base::sorted_unique`. The order is checked in
    /// debug builds only.
    pub fn from_sorted_unique(entries: Vec<(Value, Value)>) -> Self {
        debug_assert!(entries
            .windows(2)
            .all(|pair| Less::call(&Less, &pair[0].0, &pair[1].0)));
        Self { entries }
    }

    fn find(&self, key: &Value) -> Result<usize, usize> {
        self.entries
            .binary_search_by(|(k, _)| Less::ordering(k, key))
    }
}

impl Value {
    /// `Value::InvalidUTF8StringValueForTesting` for a `&str`. The argument is
    /// valid UTF-8, so the value holds bytes that a `&str` can hold. To make an
    /// invalid string, use [`Value::invalid_utf8_string_value_for_testing_bytes`].
    /// It should never be used outside of tests, since encoding may yield
    /// invalid CBOR data.
    pub fn invalid_utf8_string_value_for_testing(in_string: &str) -> Value {
        Value::InvalidUtf8(in_string.as_bytes().to_vec())
    }

    /// `Value::InvalidUTF8StringValueForTesting` for any bytes, as the C++
    /// `std::string_view` argument takes them. The bytes may not be valid UTF-8,
    /// which is the point of the value. It should never be used outside of
    /// tests, since encoding may yield invalid CBOR data.
    pub fn invalid_utf8_string_value_for_testing_bytes(in_bytes: &[u8]) -> Value {
        Value::InvalidUtf8(in_bytes.to_vec())
    }

    /// `Value::type`: the major type of the value. Simple values have
    /// `Type::SimpleValue`, and integers are `Unsigned` or `Negative`.
    pub fn r#type(&self) -> Type {
        match self {
            Value::Null | Value::Undefined | Value::Bool(_) => Type::SimpleValue,
            Value::Integer(value) => {
                if *value >= 0 {
                    Type::Unsigned
                } else {
                    Type::Negative
                }
            }
            Value::ByteString(_) => Type::ByteString,
            Value::String(_) => Type::String,
            Value::Array(_) => Type::Array,
            Value::Map(_) => Type::Map,
            Value::InvalidUtf8(_) => Type::InvalidUtf8,
        }
    }

    /// `Value::is_invalid_utf8`.
    pub fn is_invalid_utf8(&self) -> bool {
        matches!(self, Value::InvalidUtf8(_))
    }

    /// `Value::is_simple`: a boolean, null or undefined.
    pub fn is_simple(&self) -> bool {
        self.is_bool() || self.is_null() || self.is_undefined()
    }

    /// `Value::is_bool`.
    pub fn is_bool(&self) -> bool {
        matches!(self, Value::Bool(_))
    }

    /// `Value::is_unsigned`: an integer that is not negative.
    pub fn is_unsigned(&self) -> bool {
        matches!(self, Value::Integer(n) if *n >= 0)
    }

    /// `Value::is_negative`: an integer below zero.
    pub fn is_negative(&self) -> bool {
        matches!(self, Value::Integer(n) if *n < 0)
    }

    /// `Value::is_integer`.
    pub fn is_integer(&self) -> bool {
        matches!(self, Value::Integer(_))
    }

    /// `Value::is_bytestring`.
    pub fn is_bytestring(&self) -> bool {
        matches!(self, Value::ByteString(_))
    }

    /// `Value::is_string`: a text string with valid UTF-8.
    pub fn is_string(&self) -> bool {
        matches!(self, Value::String(_))
    }

    /// `Value::is_array`.
    pub fn is_array(&self) -> bool {
        matches!(self, Value::Array(_))
    }

    /// `Value::is_map`.
    pub fn is_map(&self) -> bool {
        matches!(self, Value::Map(_))
    }

    /// `Value::is_null`.
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }

    /// `Value::is_undefined`.
    pub fn is_undefined(&self) -> bool {
        matches!(self, Value::Undefined)
    }

    /// `Value::GetBool`.
    ///
    /// # Panics
    ///
    /// If the value is not a boolean.
    pub fn get_bool(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            _ => panic!("Value is not a boolean"),
        }
    }

    /// `Value::GetInteger`.
    ///
    /// # Panics
    ///
    /// If the value is not an integer.
    pub fn get_integer(&self) -> i64 {
        match self {
            Value::Integer(n) => *n,
            _ => panic!("Value is not an integer"),
        }
    }

    /// `Value::GetUnsigned`.
    ///
    /// # Panics
    ///
    /// If the value is not an unsigned integer.
    pub fn get_unsigned(&self) -> i64 {
        assert!(self.is_unsigned(), "Value is not unsigned");
        self.get_integer()
    }

    /// `Value::GetNegative`.
    ///
    /// # Panics
    ///
    /// If the value is not a negative integer.
    pub fn get_negative(&self) -> i64 {
        assert!(self.is_negative(), "Value is not negative");
        self.get_integer()
    }

    /// `Value::GetBytestring`.
    ///
    /// # Panics
    ///
    /// If the value is not a byte string.
    pub fn get_bytestring(&self) -> &[u8] {
        match self {
            Value::ByteString(bytes) => bytes,
            _ => panic!("Value is not a byte string"),
        }
    }

    /// `Value::GetBytestringAsString`. The C++ string view may hold any bytes,
    /// so the bytes are returned as they are.
    ///
    /// # Panics
    ///
    /// If the value is not a byte string.
    pub fn get_bytestring_as_string(&self) -> &[u8] {
        self.get_bytestring()
    }

    /// `Value::GetString`. The string may contain NUL characters.
    ///
    /// # Panics
    ///
    /// If the value is not a text string with valid UTF-8.
    pub fn get_string(&self) -> &str {
        match self {
            Value::String(s) => s,
            _ => panic!("Value is not a string"),
        }
    }

    /// `Value::GetArray`.
    ///
    /// # Panics
    ///
    /// If the value is not an array.
    pub fn get_array(&self) -> &ArrayValue {
        match self {
            Value::Array(array) => array,
            _ => panic!("Value is not an array"),
        }
    }

    /// `Value::GetArray()` for a mutable value.
    ///
    /// # Panics
    ///
    /// If the value is not an array.
    pub fn get_array_mut(&mut self) -> &mut ArrayValue {
        match self {
            Value::Array(array) => array,
            _ => panic!("Value is not an array"),
        }
    }

    /// `Value::GetMap`.
    ///
    /// # Panics
    ///
    /// If the value is not a map.
    pub fn get_map(&self) -> &MapValue {
        match self {
            Value::Map(map) => map,
            _ => panic!("Value is not a map"),
        }
    }

    /// `Value::GetMap()` for a mutable value.
    ///
    /// # Panics
    ///
    /// If the value is not a map.
    pub fn get_map_mut(&mut self) -> &mut MapValue {
        match self {
            Value::Map(map) => map,
            _ => panic!("Value is not a map"),
        }
    }

    /// `Value::GetInvalidUTF8`.
    ///
    /// # Panics
    ///
    /// If the value is not an invalid UTF-8 string.
    pub fn get_invalid_utf8(&self) -> &[u8] {
        match self {
            Value::InvalidUtf8(bytes) => bytes,
            _ => panic!("Value is not an invalid UTF-8 string"),
        }
    }

    /// `Value::Visit`: calls `visitor` with the view of the stored value. The
    /// visitor receives a [`ValueView`], which has one variant per stored type.
    pub fn visit<R>(&self, visitor: impl FnOnce(ValueView<'_>) -> R) -> R {
        visitor(ValueView::from(self))
    }
}

impl From<bool> for Value {
    fn from(boolean_value: bool) -> Self {
        Value::Bool(boolean_value)
    }
}

impl From<i32> for Value {
    fn from(integer_value: i32) -> Self {
        Value::Integer(i64::from(integer_value))
    }
}

impl From<i64> for Value {
    fn from(integer_value: i64) -> Self {
        Value::Integer(integer_value)
    }
}

impl From<&[u8]> for Value {
    fn from(in_bytes: &[u8]) -> Self {
        Value::ByteString(in_bytes.to_vec())
    }
}

impl From<BinaryValue> for Value {
    fn from(in_bytes: BinaryValue) -> Self {
        Value::ByteString(in_bytes)
    }
}

impl From<&str> for Value {
    fn from(in_string: &str) -> Self {
        Value::String(in_string.to_owned())
    }
}

impl From<String> for Value {
    fn from(in_string: String) -> Self {
        Value::String(in_string)
    }
}

impl From<ArrayValue> for Value {
    fn from(in_array: ArrayValue) -> Self {
        Value::Array(in_array)
    }
}

impl From<MapValue> for Value {
    fn from(in_map: MapValue) -> Self {
        Value::Map(in_map)
    }
}

/// `Value` viewed without copying, as `cbor::ValueView`. It is what the
/// writer and the diagnostic output take.
#[derive(Clone, Copy, Debug)]
pub enum ValueView<'a> {
    /// `Value::Null`.
    Null,
    /// `Value::Undefined`.
    Undefined,
    /// A boolean.
    Bool(bool),
    /// An integer.
    Integer(i64),
    /// A byte string.
    ByteString(&'a [u8]),
    /// A text string with valid UTF-8.
    String(&'a str),
    /// An array.
    Array(&'a [Value]),
    /// A map.
    Map(&'a MapValue),
    /// A text string with invalid UTF-8.
    InvalidUtf8(&'a [u8]),
}

impl<'a> ValueView<'a> {
    /// `ValueView::Visit`: calls `visitor` with the view. The C++ visitor gets
    /// the stored alternative; here the view is that alternative.
    pub fn visit<R>(self, visitor: impl FnOnce(ValueView<'a>) -> R) -> R {
        visitor(self)
    }
}

impl<'a> From<&'a Value> for ValueView<'a> {
    fn from(value: &'a Value) -> Self {
        match value {
            Value::Null => ValueView::Null,
            Value::Undefined => ValueView::Undefined,
            Value::Bool(b) => ValueView::Bool(*b),
            Value::Integer(n) => ValueView::Integer(*n),
            Value::ByteString(bytes) => ValueView::ByteString(bytes),
            Value::String(s) => ValueView::String(s),
            Value::Array(array) => ValueView::Array(array),
            Value::Map(map) => ValueView::Map(map),
            Value::InvalidUtf8(bytes) => ValueView::InvalidUtf8(bytes),
        }
    }
}

impl From<bool> for ValueView<'_> {
    fn from(boolean_value: bool) -> Self {
        ValueView::Bool(boolean_value)
    }
}

impl From<i32> for ValueView<'_> {
    fn from(integer_value: i32) -> Self {
        ValueView::Integer(i64::from(integer_value))
    }
}

impl From<i64> for ValueView<'_> {
    fn from(integer_value: i64) -> Self {
        ValueView::Integer(integer_value)
    }
}

impl<'a> From<&'a [u8]> for ValueView<'a> {
    fn from(value: &'a [u8]) -> Self {
        ValueView::ByteString(value)
    }
}

impl<'a> From<&'a Vec<u8>> for ValueView<'a> {
    fn from(value: &'a Vec<u8>) -> Self {
        ValueView::ByteString(value)
    }
}

impl<'a> From<&'a str> for ValueView<'a> {
    fn from(value: &'a str) -> Self {
        ValueView::String(value)
    }
}

impl<'a> From<&'a [Value]> for ValueView<'a> {
    fn from(value: &'a [Value]) -> Self {
        ValueView::Array(value)
    }
}

impl<'a> From<&'a ArrayValue> for ValueView<'a> {
    fn from(value: &'a ArrayValue) -> Self {
        ValueView::Array(value)
    }
}

impl<'a> From<&'a MapValue> for ValueView<'a> {
    fn from(value: &'a MapValue) -> Self {
        ValueView::Map(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(text: &str) -> Value {
        Value::from(text)
    }

    #[test]
    fn map_keys_are_ordered_by_type_then_length_then_bytes() {
        let mut map = MapValue::new();
        assert!(map.insert(s("b"), Value::Null));
        assert!(map.insert(Value::from(10), Value::Null));
        assert!(map.insert(Value::from(-1), Value::Null));
        assert!(map.insert(Value::from(vec![0u8]), Value::Null));
        assert!(map.insert(s("aa"), Value::Null));
        let keys: Vec<&Value> = map.iter().map(|(k, _)| k).collect();
        // Major types 0, 1, 2 and 3 in that order; then length, then bytes.
        assert_eq!(
            keys,
            vec![
                &Value::from(10),
                &Value::from(-1),
                &Value::from(vec![0u8]),
                &s("b"),
                &s("aa"),
            ]
        );
    }

    #[test]
    fn invalid_utf8_sorts_with_strings() {
        // "\u{e9}" is two bytes in UTF-8, so it sorts after the one-byte "z".
        let invalid = Value::invalid_utf8_string_value_for_testing("\u{e9}");
        assert!(Less.call(&s("z"), &invalid));
        assert!(!Less.call(&invalid, &s("z")));
        assert!(!Less.call(&invalid, &invalid));
    }

    #[test]
    #[should_panic]
    fn less_on_a_simple_value_key_panics() {
        // Keys are checked by a debug assertion first; in release builds the
        // `NOTREACHED()` branch panics instead.
        let _ = Less.call(&Value::Bool(true), &Value::Bool(false));
    }

    #[test]
    fn insert_keeps_the_first_entry() {
        let mut map = MapValue::new();
        assert!(map.insert(s("k"), Value::from(1)));
        assert!(!map.insert(s("k"), Value::from(2)));
        assert_eq!(map.get(&s("k")), Some(&Value::from(1)));
        assert_eq!(map.len(), 1);
        assert!(!map.contains_key(&s("missing")));
    }

    #[test]
    fn type_and_predicates() {
        assert_eq!(Value::from(5).r#type(), Type::Unsigned);
        assert_eq!(Value::from(-5).r#type(), Type::Negative);
        assert_eq!(Value::Undefined.r#type(), Type::SimpleValue);
        assert!(Value::from(0).is_unsigned());
        assert!(Value::from(-1).is_negative());
        assert!(Value::Bool(true).is_simple());
        assert!(!Value::Null.is_bool());
        assert_eq!(Type::InvalidUtf8.to_string(), "INVALID_UTF8");
    }

    #[test]
    fn value_view_from_value() {
        let value = Value::from(-3);
        assert!(matches!(ValueView::from(&value), ValueView::Integer(-3)));
    }

    #[test]
    fn visit_passes_the_stored_view() {
        let value = Value::from(-3);
        assert!(value.visit(|view| matches!(view, ValueView::Integer(-3))));
        let text = s("text");
        assert_eq!(
            text.visit(|view| match view {
                ValueView::String(string) => string.len(),
                _ => 0,
            }),
            4
        );
        assert!(ValueView::Bool(true).visit(|view| matches!(view, ValueView::Bool(true))));
    }

    #[test]
    #[should_panic(expected = "not unsigned")]
    fn get_unsigned_on_negative_panics() {
        let _ = Value::from(-1).get_unsigned();
    }
}
