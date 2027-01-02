// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/indexeddb/indexeddb_key.h`.
//!
//! The methods that the C++ defines in `indexeddb_key.cc` are ported here too,
//! because the equality and the size estimate depend on them.

use chromium_base::strings::hex_encode;
use chromium_mojom::third_party::blink::public::mojom::indexeddb::indexeddb::IDBKeyType;
use std::hash::{Hash, Hasher};

/// The size of the bookkeeping of a key, in bytes (`kOverheadSize`).
const OVERHEAD_SIZE: usize = 16;

/// `blink::IndexedDBKey`: a key of an object store or an index.
///
/// The C++ copy constructor is deleted, and `Clone()` makes the explicit copy.
/// Here the explicit copy is `Clone`. Strings are UTF-16 code units, and
/// binary keys are bytes that need not be UTF-8.
#[derive(Clone, Debug)]
pub struct IndexedDBKey {
    key_type: IDBKeyType,
    array: Vec<IndexedDBKey>,
    binary: Vec<u8>,
    string: Vec<u16>,
    number: f64,
    size_estimate: usize,
}

/// `IndexedDBKey::kMaximumDepth`: non-standard limit on nested arrays.
pub const MAXIMUM_DEPTH: usize = 2000;
/// `IndexedDBKey::kMaximumArraySize`: non-standard limit on array keys.
pub const MAXIMUM_ARRAY_SIZE: usize = 1_000_000;

/// `blink::IndexedDBIndexKeys`.
#[derive(Clone, Debug, Default)]
pub struct IndexedDBIndexKeys {
    pub id: i64,
    pub keys: Vec<IndexedDBKey>,
}

impl Default for IndexedDBKey {
    /// `IndexedDBKey()`: a key of type None.
    fn default() -> Self {
        Self::with_type(IDBKeyType::None)
    }
}

/// `Compare` in `indexeddb_key.cc`: uses only `<`, so NaN compares equal to
/// everything.
fn compare<T: PartialOrd>(a: &T, b: &T) -> i32 {
    if a < b {
        -1
    } else if b < a {
        1
    } else {
        0
    }
}

fn type_rank(key_type: IDBKeyType) -> i32 {
    key_type as i32
}

impl IndexedDBKey {
    /// `IndexedDBKey(IDBKeyType)`. The type must be None or Invalid.
    pub fn with_type(key_type: IDBKeyType) -> Self {
        let key = Self {
            key_type,
            array: Vec::new(),
            binary: Vec::new(),
            string: Vec::new(),
            number: 0.0,
            size_estimate: OVERHEAD_SIZE,
        };
        debug_assert!(!key.is_valid());
        key
    }

    /// `IndexedDBKey(double, IDBKeyType)`. The type must be Number or Date.
    pub fn from_number(number: f64, key_type: IDBKeyType) -> Self {
        debug_assert!(matches!(key_type, IDBKeyType::Number | IDBKeyType::Date));
        Self {
            key_type,
            array: Vec::new(),
            binary: Vec::new(),
            string: Vec::new(),
            number,
            size_estimate: OVERHEAD_SIZE + std::mem::size_of::<f64>(),
        }
    }

    /// `IndexedDBKey(KeyArray)`.
    pub fn from_array(array: Vec<IndexedDBKey>) -> Self {
        let size_estimate =
            OVERHEAD_SIZE + array.iter().map(|key| key.size_estimate).sum::<usize>();
        Self {
            key_type: IDBKeyType::Array,
            array,
            binary: Vec::new(),
            string: Vec::new(),
            number: 0.0,
            size_estimate,
        }
    }

    /// `IndexedDBKey(std::string)`: a binary key.
    pub fn from_binary(binary: Vec<u8>) -> Self {
        let size_estimate = OVERHEAD_SIZE + binary.len();
        Self {
            key_type: IDBKeyType::Binary,
            array: Vec::new(),
            binary,
            string: Vec::new(),
            number: 0.0,
            size_estimate,
        }
    }

    /// `IndexedDBKey(std::u16string)`: a string key.
    pub fn from_string(string: Vec<u16>) -> Self {
        let size_estimate = OVERHEAD_SIZE + string.len() * std::mem::size_of::<u16>();
        Self {
            key_type: IDBKeyType::String,
            array: Vec::new(),
            binary: Vec::new(),
            string,
            number: 0.0,
            size_estimate,
        }
    }

    /// `IndexedDBKey::type()`.
    pub fn key_type(&self) -> IDBKeyType {
        self.key_type
    }

    /// `IndexedDBKey::array()`. The C++ DCHECKs the type.
    pub fn array(&self) -> &[IndexedDBKey] {
        debug_assert_eq!(self.key_type, IDBKeyType::Array);
        &self.array
    }

    /// `IndexedDBKey::binary()`. The C++ DCHECKs the type.
    pub fn binary(&self) -> &[u8] {
        debug_assert_eq!(self.key_type, IDBKeyType::Binary);
        &self.binary
    }

    /// `IndexedDBKey::string()`. The C++ DCHECKs the type.
    pub fn string(&self) -> &[u16] {
        debug_assert_eq!(self.key_type, IDBKeyType::String);
        &self.string
    }

    /// `IndexedDBKey::date()`. The C++ DCHECKs the type.
    pub fn date(&self) -> f64 {
        debug_assert_eq!(self.key_type, IDBKeyType::Date);
        self.number
    }

    /// `IndexedDBKey::number()`. The C++ DCHECKs the type.
    pub fn number(&self) -> f64 {
        debug_assert_eq!(self.key_type, IDBKeyType::Number);
        self.number
    }

    /// `IndexedDBKey::size_estimate()`.
    pub fn size_estimate(&self) -> usize {
        self.size_estimate
    }

    /// `IsValid()`.
    pub fn is_valid(&self) -> bool {
        match self.key_type {
            IDBKeyType::Array => self.array.iter().all(IndexedDBKey::is_valid),
            IDBKeyType::Binary | IDBKeyType::String => true,
            IDBKeyType::Date => self.number.is_finite(),
            IDBKeyType::Number => !self.number.is_nan(),
            IDBKeyType::Invalid | IDBKeyType::None | IDBKeyType::Min => false,
        }
    }

    /// `IsLessThan()`.
    pub fn is_less_than(&self, other: &IndexedDBKey) -> bool {
        self.compare_to(other) < 0
    }

    /// `Equals()`.
    pub fn equals(&self, other: &IndexedDBKey) -> bool {
        self.compare_to(other) == 0
    }

    /// `HasHoles()`: an array key with a None member, which stands for the
    /// primary key of the store.
    pub fn has_holes(&self) -> bool {
        if self.key_type != IDBKeyType::Array {
            return false;
        }
        self.array
            .iter()
            .any(|subkey| subkey.key_type == IDBKeyType::None)
    }

    /// `FillHoles()`: a copy of this array key, with each None member replaced
    /// by `primary_key`. A key that is not an array is copied as it is.
    #[must_use]
    pub fn fill_holes(&self, primary_key: &IndexedDBKey) -> IndexedDBKey {
        if self.key_type != IDBKeyType::Array {
            return self.clone();
        }
        let mut subkeys = Vec::with_capacity(self.array.len());
        for subkey in &self.array {
            if subkey.key_type == IDBKeyType::None {
                subkeys.push(primary_key.clone());
            } else {
                // Holes exist only at the top level of an array key.
                debug_assert!(!subkey.has_holes());
                subkeys.push(subkey.clone());
            }
        }
        IndexedDBKey::from_array(subkeys)
    }

    /// `DebugString()`. Numbers are written with Rust's `Display` format, not
    /// with the default format of the C++ `ostream`.
    pub fn debug_string(&self) -> String {
        let mut result = String::from("IDBKey{");
        match self.key_type {
            IDBKeyType::Array => {
                result.push_str("array: [");
                for (i, key) in self.array.iter().enumerate() {
                    result.push_str(&key.debug_string());
                    if i + 1 != self.array.len() {
                        result.push_str(", ");
                    }
                }
                result.push(']');
            }
            IDBKeyType::Binary => {
                result.push_str("binary: 0x");
                result.push_str(&hex_encode(&self.binary));
            }
            IDBKeyType::String => {
                result.push_str("string: ");
                result.push_str(&String::from_utf16_lossy(&self.string));
            }
            IDBKeyType::Date => result.push_str(&format!("date: {}", self.number)),
            IDBKeyType::Number => result.push_str(&format!("number: {}", self.number)),
            IDBKeyType::Invalid => result.push_str("Invalid"),
            IDBKeyType::None => result.push_str("None"),
            IDBKeyType::Min => result.push_str("Min"),
        }
        result.push('}');
        result
    }

    /// `CompareTo()`: negative, zero or positive as this key sorts before,
    /// with, or after `other`.
    fn compare_to(&self, other: &IndexedDBKey) -> i32 {
        debug_assert!(self.is_valid());
        debug_assert!(other.is_valid());
        if self.key_type != other.key_type {
            return if type_rank(self.key_type) > type_rank(other.key_type) {
                -1
            } else {
                1
            };
        }
        match self.key_type {
            IDBKeyType::Array => {
                for (a, b) in self.array.iter().zip(other.array.iter()) {
                    let result = a.compare_to(b);
                    if result != 0 {
                        return result;
                    }
                }
                compare(&self.array.len(), &other.array.len())
            }
            IDBKeyType::Binary => match self.binary.cmp(&other.binary) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            },
            IDBKeyType::String => match self.string.cmp(&other.string) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            },
            IDBKeyType::Date | IDBKeyType::Number => compare(&self.number, &other.number),
            // The C++ reaches NOTREACHED() for these types, which are never
            // valid, and the DCHECKs above exclude them.
            IDBKeyType::Invalid | IDBKeyType::None | IDBKeyType::Min => {
                panic!(
                    "IndexedDBKey::CompareTo: key type {:?} is not comparable",
                    self.key_type
                )
            }
        }
    }
}

impl PartialEq for IndexedDBKey {
    /// `operator==`, which is `Equals()`. Two numbers that are NaN compare equal.
    fn eq(&self, other: &Self) -> bool {
        self.equals(other)
    }
}

impl Hash for IndexedDBKey {
    /// `AbslHashValue`: hashes the type, then the value that the type uses.
    fn hash<H: Hasher>(&self, state: &mut H) {
        type_rank(self.key_type).hash(state);
        match self.key_type {
            IDBKeyType::Array => self.array.hash(state),
            IDBKeyType::Binary => self.binary.hash(state),
            IDBKeyType::String => self.string.hash(state),
            IDBKeyType::Date | IDBKeyType::Number => {
                // Zero and negative zero are equal numbers, so they hash alike.
                let number = if self.number == 0.0 { 0.0 } else { self.number };
                number.to_bits().hash(state);
            }
            IDBKeyType::Invalid | IDBKeyType::None | IDBKeyType::Min => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::hash_map::DefaultHasher;

    fn hash_of(key: &IndexedDBKey) -> u64 {
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        hasher.finish()
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn default_key_is_none_and_has_overhead_only() {
        let key = IndexedDBKey::default();
        assert_eq!(key.key_type(), IDBKeyType::None);
        assert!(!key.is_valid());
        assert_eq!(key.size_estimate(), OVERHEAD_SIZE);
    }

    #[test]
    fn size_estimates_follow_the_cpp_formulas() {
        assert_eq!(
            IndexedDBKey::from_number(1.0, IDBKeyType::Number).size_estimate(),
            24
        );
        assert_eq!(IndexedDBKey::from_binary(vec![1, 2, 3]).size_estimate(), 19);
        assert_eq!(IndexedDBKey::from_string(utf16("abc")).size_estimate(), 22);
        let array = IndexedDBKey::from_array(vec![
            IndexedDBKey::from_binary(vec![1, 2]),
            IndexedDBKey::from_number(2.0, IDBKeyType::Date),
        ]);
        assert_eq!(array.size_estimate(), 16 + (16 + 2) + 24);
    }

    #[test]
    fn validity_rules() {
        assert!(IndexedDBKey::from_binary(vec![0xff]).is_valid());
        assert!(IndexedDBKey::from_string(Vec::new()).is_valid());
        assert!(IndexedDBKey::from_number(0.0, IDBKeyType::Number).is_valid());
        assert!(!IndexedDBKey::from_number(f64::NAN, IDBKeyType::Number).is_valid());
        assert!(!IndexedDBKey::from_number(f64::INFINITY, IDBKeyType::Date).is_valid());
        assert!(IndexedDBKey::from_number(f64::INFINITY, IDBKeyType::Number).is_valid());
        let bad = IndexedDBKey::from_array(vec![IndexedDBKey::default()]);
        assert!(!bad.is_valid());
    }

    #[test]
    fn types_sort_by_their_rank() {
        // A higher type value sorts first, as in the C++ CompareTo: Number (5)
        // is before String (3) in the order.
        let string = IndexedDBKey::from_string(utf16("a"));
        let number = IndexedDBKey::from_number(1.0, IDBKeyType::Number);
        assert!(number.is_less_than(&string));
        assert!(!string.is_less_than(&number));
        assert!(!string.equals(&number));
    }

    #[test]
    fn numbers_and_strings_compare_by_value() {
        let one = IndexedDBKey::from_number(1.0, IDBKeyType::Number);
        let two = IndexedDBKey::from_number(2.0, IDBKeyType::Number);
        assert!(one.is_less_than(&two));
        assert!(one.equals(&IndexedDBKey::from_number(1.0, IDBKeyType::Number)));
        let a = IndexedDBKey::from_string(utf16("a"));
        let ab = IndexedDBKey::from_string(utf16("ab"));
        assert!(a.is_less_than(&ab));
    }

    #[test]
    fn arrays_compare_element_then_length() {
        let short =
            IndexedDBKey::from_array(vec![IndexedDBKey::from_number(1.0, IDBKeyType::Number)]);
        let long = IndexedDBKey::from_array(vec![
            IndexedDBKey::from_number(1.0, IDBKeyType::Number),
            IndexedDBKey::from_number(0.0, IDBKeyType::Number),
        ]);
        assert!(short.is_less_than(&long));
        assert!(!long.equals(&short));
    }

    #[test]
    fn nan_is_not_a_valid_key() {
        // CompareTo DCHECKs IsValid(), so NaN keys are never compared.
        let nan = IndexedDBKey::from_number(f64::NAN, IDBKeyType::Number);
        assert!(!nan.is_valid());
    }

    #[test]
    fn hash_follows_equality_for_zero_signs() {
        let zero = IndexedDBKey::from_number(0.0, IDBKeyType::Number);
        let negative = IndexedDBKey::from_number(-0.0, IDBKeyType::Number);
        assert!(zero == negative);
        assert_eq!(hash_of(&zero), hash_of(&negative));
    }

    #[test]
    fn holes_are_filled_with_the_primary_key() {
        let primary = IndexedDBKey::from_string(utf16("pk"));
        let array = IndexedDBKey::from_array(vec![
            IndexedDBKey::default(),
            IndexedDBKey::from_number(3.0, IDBKeyType::Number),
        ]);
        assert!(array.has_holes());
        let filled = array.fill_holes(&primary);
        assert!(!filled.has_holes());
        assert_eq!(filled.array()[0], primary);
        assert_eq!(
            filled.array()[1],
            IndexedDBKey::from_number(3.0, IDBKeyType::Number)
        );
        let plain = primary.fill_holes(&array);
        assert_eq!(plain, primary);
    }

    #[test]
    fn debug_string_names_each_type() {
        assert_eq!(IndexedDBKey::default().debug_string(), "IDBKey{None}");
        assert_eq!(
            IndexedDBKey::from_binary(vec![0xab, 0x01]).debug_string(),
            "IDBKey{binary: 0xAB01}"
        );
        assert_eq!(
            IndexedDBKey::from_array(vec![IndexedDBKey::from_string(utf16("x"))]).debug_string(),
            "IDBKey{array: [IDBKey{string: x}]}"
        );
    }

    #[test]
    fn key_size_estimates_of_the_cpp_test() {
        // `KeySizeEstimates`: the overhead is 16, a number adds sizeof(double),
        // a string adds 2 bytes a unit, and an array adds its members.
        let mut keys = vec![IndexedDBKey::default()];
        let mut estimates = vec![16usize];

        keys.push(IndexedDBKey::with_type(IDBKeyType::None));
        estimates.push(16);

        // The C++ value 3.14159. The division gives the same double as the
        // literal, and keeps clippy from taking it for an approximation of PI.
        keys.push(IndexedDBKey::from_number(
            314_159.0 / 100_000.0,
            IDBKeyType::Number,
        ));
        estimates.push(24);

        keys.push(IndexedDBKey::from_number(1370884329.0, IDBKeyType::Date));
        estimates.push(24);

        keys.push(IndexedDBKey::from_string(vec![u16::from(b'X'); 1024]));
        estimates.push(2064);

        let array: Vec<IndexedDBKey> = (0..1024)
            .map(|_| IndexedDBKey::from_number(123.456, IDBKeyType::Number))
            .collect();
        keys.push(IndexedDBKey::from_array(array));
        estimates.push(24592);

        assert_eq!(keys.len(), estimates.len());
        for (key, estimate) in keys.iter().zip(estimates) {
            assert_eq!(key.size_estimate(), estimate);
        }
    }

    #[test]
    fn numeric_validity_of_the_cpp_test() {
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
    fn array_with_a_nan_member_is_not_valid_of_the_cpp_test() {
        let array = IndexedDBKey::from_array(vec![
            IndexedDBKey::from_number(1.0, IDBKeyType::Number),
            IndexedDBKey::from_number(f64::NAN, IDBKeyType::Number),
        ]);
        assert!(!array.is_valid());
    }

    #[test]
    fn binary_keys_keep_non_utf8_bytes() {
        let key = IndexedDBKey::from_binary(vec![0xff, 0x00]);
        assert_eq!(key.binary(), &[0xff, 0x00]);
    }
}
