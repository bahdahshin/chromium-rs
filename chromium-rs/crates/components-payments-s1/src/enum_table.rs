// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A bidirectional mapping between enum values and strings, from
//! `components/media_router/common/providers/cast/channel/enum_table.h` and
//! `.cc`.
//!
//! The C++ `EnumTable<E>` is a global table of `E` and strings. Here it is a
//! value. A table for an enum `E` is returned by [`EnumTableInstance::table`],
//! which is the C++ `EnumTable<E>::GetInstance()`, and is usually kept in a
//! `OnceLock`.
//!
//! The C++ checks in debug builds (`DCHECK`) are `debug_assert!`s here. The
//! C++ `NOTREACHED` in the string lookup by constant is a panic. The
//! `static_assert` on the size of the enum is not needed, because the values
//! are `i32` by [`EnumValue::as_i32`].

/// An enum whose values are stored in an [`EnumTable`]. In C++ these are
/// `enum class` values, whose underlying value is at most 32 bits.
pub trait EnumValue: Copy + PartialEq {
    /// The numeric value of the enum, as `static_cast<int32_t>`.
    fn as_i32(self) -> i32;
}

/// One entry of an [`EnumTable`]: an enum value and its string, if any. The
/// C++ `EnumTable<E>::Entry` with no string is a placeholder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnumTableEntry<E> {
    pub value: E,
    pub string: Option<&'static str>,
}

impl<E> EnumTableEntry<E> {
    /// A regular entry, `{value, "str"}`.
    pub const fn new(value: E, string: &'static str) -> Self {
        Self {
            value,
            string: Some(string),
        }
    }

    /// A placeholder entry with no string, `{value}`.
    pub const fn placeholder(value: E) -> Self {
        Self {
            value,
            string: None,
        }
    }

    /// C++ `has_str()`: whether the entry has a string.
    pub const fn has_str(&self) -> bool {
        self.string.is_some()
    }
}

/// The largest number of entries that a table may have. C++ `DCHECK`s
/// `data.size() <= 32` in debug builds, and the linear search relies on it.
const MAX_TABLE_SIZE: usize = 32;

/// C++ `EnumTable<E>`: a table of entries, sorted (where `data[i].value == i`)
/// or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnumTable<E: EnumValue> {
    data: Vec<EnumTableEntry<E>>,
    is_sorted: bool,
}

impl<E: EnumValue> EnumTable<E> {
    /// C++ `EnumTable(data, max_value)`: the entries are sorted, with
    /// `data[i].value == i`, and the last entry is `max_value`. A table with
    /// this constructor looks up a value by its index.
    pub fn new(data: Vec<EnumTableEntry<E>>, max_value: E) -> Self {
        let table = Self::with_sorted(data, true);
        debug_assert!(
            table.find_non_consecutive_entry().is_none(),
            "Entries' numerical values must be consecutive integers starting from 0"
        );
        debug_assert!(
            table
                .data
                .last()
                .is_some_and(|entry| entry.value.as_i32() == max_value.as_i32()),
            "Missing entry for enum value {}",
            max_value.as_i32()
        );
        table
    }

    /// C++ `EnumTable(data, NonConsecutiveEnumTable)`: the values are not
    /// consecutive. A lookup by value is a linear search.
    pub fn new_non_consecutive(data: Vec<EnumTableEntry<E>>) -> Self {
        let table = Self::with_sorted(data, false);
        debug_assert!(
            table.find_non_consecutive_entry().is_some(),
            "Don't use this constructor for sorted entries."
        );
        table
    }

    /// The private constructor, with the checks that run in debug builds.
    fn with_sorted(data: Vec<EnumTableEntry<E>>, is_sorted: bool) -> Self {
        debug_assert!(data.len() <= MAX_TABLE_SIZE, "Table too large.");
        for (i, ei) in data.iter().enumerate() {
            for (j, ej) in data.iter().enumerate().skip(i + 1) {
                debug_assert!(
                    ei.value.as_i32() != ej.value.as_i32(),
                    "Found duplicate enum values at indices {i} and {j}"
                );
                debug_assert!(
                    !(matches!((ei.string, ej.string), (Some(a), Some(b)) if a == b)),
                    "Found duplicate strings at indices {i} and {j}"
                );
            }
        }
        Self { data, is_sorted }
    }

    /// C++ `FindNonConsecutiveEntry`: the first index `i` where
    /// `data[i].value != i`.
    fn find_non_consecutive_entry(&self) -> Option<usize> {
        self.data
            .iter()
            .enumerate()
            .find(|(i, entry)| entry.value.as_i32() != i32::try_from(*i).unwrap_or(i32::MAX))
            .map(|(i, _)| i)
    }

    /// C++ `GetString(E)`: the string of the value, if the table has one.
    pub fn get_string(&self, value: E) -> Option<&'static str> {
        if self.is_sorted {
            let index = usize::try_from(value.as_i32()).ok()?;
            return self.data.get(index).and_then(|entry| entry.string);
        }
        self.find_by_value(value)
    }

    /// C++ `GetString<Value>()`: the string of a value that the table must
    /// have.
    ///
    /// # Panics
    ///
    /// Panics if the table has no string for `value`. This is the C++
    /// `NOTREACHED`.
    pub fn get_string_or_notreached(&self, value: E) -> &'static str {
        match self.find_by_value(value) {
            Some(string) => string,
            None => panic!("No string for enum value: {}", value.as_i32()),
        }
    }

    /// C++ `GetEnum(string)`: the value whose string is `str`.
    pub fn get_enum(&self, str: &str) -> Option<E> {
        self.find_by_string(str).map(|entry| entry.value)
    }

    /// C++ `GenericEnumTableEntry::FindByString`: the first entry with the
    /// string, by linear search.
    fn find_by_string(&self, str: &str) -> Option<&EnumTableEntry<E>> {
        self.data
            .iter()
            .find(|entry| entry.has_str() && entry.string == Some(str))
    }

    /// C++ `GenericEnumTableEntry::FindByValue`: the first entry with the value
    /// and a string, by linear search.
    fn find_by_value(&self, value: E) -> Option<&'static str> {
        self.data
            .iter()
            .find(|entry| entry.value == value && entry.has_str())
            .and_then(|entry| entry.string)
    }
}

/// C++ `EnumTable<E>::GetInstance()`: the default table of an enum. Implement
/// it for each enum that [`enum_to_string`] and [`string_to_enum`] are used
/// with.
pub trait EnumTableInstance: EnumValue + Sized + 'static {
    /// The default table of the enum.
    fn table() -> &'static EnumTable<Self>;
}

/// C++ `EnumToString(E)`: the string of the value, in the default table.
pub fn enum_to_string<E: EnumTableInstance>(value: E) -> Option<&'static str> {
    E::table().get_string(value)
}

/// C++ `EnumToString<Value>()`: the string of a value that the default table
/// must have.
///
/// # Panics
///
/// Panics if the table has no string for `value`. This is the C++
/// `NOTREACHED`.
pub fn enum_to_string_constant<E: EnumTableInstance>(value: E) -> &'static str {
    E::table().get_string_or_notreached(value)
}

/// C++ `StringToEnum<E>(str)`: the value of the string, in the default table.
pub fn string_to_enum<E: EnumTableInstance>(str: &str) -> Option<E> {
    E::table().get_enum(str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum MyEnum {
        Zero = 0,
        One = 1,
        Two = 2,
    }

    impl EnumValue for MyEnum {
        fn as_i32(self) -> i32 {
            self as i32
        }
    }

    /// A value that is not a variant of [`MyEnum`], such as the C++
    /// `static_cast<MyEnum>(kMaxValue + 1)`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Raw(i32);

    impl EnumValue for Raw {
        fn as_i32(self) -> i32 {
            self.0
        }
    }

    impl EnumTableInstance for Raw {
        fn table() -> &'static EnumTable<Raw> {
            static INSTANCE: OnceLock<EnumTable<Raw>> = OnceLock::new();
            INSTANCE.get_or_init(|| {
                EnumTable::new(
                    vec![
                        EnumTableEntry::new(Raw(0), "ZERO_RAW"),
                        EnumTableEntry::new(Raw(1), "ONE_RAW"),
                        EnumTableEntry::new(Raw(2), "TWO_RAW"),
                    ],
                    Raw(2),
                )
            })
        }
    }

    impl EnumTableInstance for MyEnum {
        fn table() -> &'static EnumTable<MyEnum> {
            static INSTANCE: OnceLock<EnumTable<MyEnum>> = OnceLock::new();
            INSTANCE.get_or_init(|| {
                EnumTable::new(
                    vec![
                        EnumTableEntry::new(MyEnum::Zero, "ZERO_DEFAULT"),
                        EnumTableEntry::new(MyEnum::One, "ONE_DEFAULT"),
                        EnumTableEntry::new(MyEnum::Two, "TWO_DEFAULT"),
                    ],
                    MyEnum::Two,
                )
            })
        }
    }

    fn sorted() -> EnumTable<MyEnum> {
        EnumTable::new(
            vec![
                EnumTableEntry::new(MyEnum::Zero, "ZERO"),
                EnumTableEntry::new(MyEnum::One, "ONE"),
                EnumTableEntry::new(MyEnum::Two, "TWO"),
            ],
            MyEnum::Two,
        )
    }

    fn unsorted() -> EnumTable<MyEnum> {
        EnumTable::new_non_consecutive(vec![
            EnumTableEntry::new(MyEnum::One, "ONE"),
            EnumTableEntry::new(MyEnum::Zero, "ZERO"),
            EnumTableEntry::new(MyEnum::Two, "TWO"),
        ])
    }

    fn sorted_missing() -> EnumTable<MyEnum> {
        EnumTable::new(
            vec![
                EnumTableEntry::new(MyEnum::Zero, "ZERO"),
                EnumTableEntry::placeholder(MyEnum::One),
                EnumTableEntry::new(MyEnum::Two, "TWO"),
            ],
            MyEnum::Two,
        )
    }

    fn unsorted_missing() -> EnumTable<MyEnum> {
        EnumTable::new_non_consecutive(vec![
            EnumTableEntry::new(MyEnum::One, "ONE"),
            EnumTableEntry::placeholder(MyEnum::Zero),
            EnumTableEntry::new(MyEnum::Two, "TWO"),
        ])
    }

    #[test]
    fn test_get_string() {
        let table = sorted();
        assert_eq!(Some("ZERO"), table.get_string(MyEnum::Zero));
        assert_eq!(Some("ONE"), table.get_string(MyEnum::One));
        assert_eq!(Some("TWO"), table.get_string(MyEnum::Two));
    }

    #[test]
    fn test_get_string_unsorted() {
        let table = unsorted();
        assert_eq!(Some("ZERO"), table.get_string(MyEnum::Zero));
        assert_eq!(Some("ONE"), table.get_string(MyEnum::One));
        assert_eq!(Some("TWO"), table.get_string(MyEnum::Two));
    }

    #[test]
    fn test_get_missing_string() {
        let table = sorted_missing();
        assert_eq!(Some("ZERO"), table.get_string(MyEnum::Zero));
        assert_eq!(None, table.get_string(MyEnum::One));
        assert_eq!(Some("TWO"), table.get_string(MyEnum::Two));
    }

    #[test]
    fn test_get_missing_string_unsorted() {
        let table = unsorted_missing();
        assert_eq!(None, table.get_string(MyEnum::Zero));
        assert_eq!(Some("ONE"), table.get_string(MyEnum::One));
        assert_eq!(Some("TWO"), table.get_string(MyEnum::Two));
    }

    #[test]
    fn test_enum_to_string_global() {
        assert_eq!(Some("ZERO_DEFAULT"), enum_to_string(MyEnum::Zero));
        assert_eq!(Some("ONE_DEFAULT"), enum_to_string(MyEnum::One));
        assert_eq!(Some("TWO_DEFAULT"), enum_to_string(MyEnum::Two));
    }

    #[test]
    fn test_static_get_string() {
        let table = sorted();
        assert_eq!("ZERO", table.get_string_or_notreached(MyEnum::Zero));
        assert_eq!("ONE", table.get_string_or_notreached(MyEnum::One));
        assert_eq!("TWO", table.get_string_or_notreached(MyEnum::Two));
    }

    #[test]
    fn test_static_enum_to_string_global() {
        assert_eq!("ZERO_DEFAULT", enum_to_string_constant(MyEnum::Zero));
        assert_eq!("ONE_DEFAULT", enum_to_string_constant(MyEnum::One));
        assert_eq!("TWO_DEFAULT", enum_to_string_constant(MyEnum::Two));
    }

    #[test]
    fn test_get_enum() {
        let table = sorted();
        assert_eq!(Some(MyEnum::Zero), table.get_enum("ZERO"));
        assert_eq!(Some(MyEnum::One), table.get_enum("ONE"));
        assert_eq!(Some(MyEnum::Two), table.get_enum("TWO"));
        assert_eq!(None, table.get_enum("THREE"));
        assert_eq!(None, table.get_enum(""));
    }

    #[test]
    fn test_string_to_enum_global() {
        assert_eq!(Some(MyEnum::Zero), string_to_enum::<MyEnum>("ZERO_DEFAULT"));
        assert_eq!(Some(MyEnum::One), string_to_enum::<MyEnum>("ONE_DEFAULT"));
        assert_eq!(Some(MyEnum::Two), string_to_enum::<MyEnum>("TWO_DEFAULT"));
        assert_eq!(None, string_to_enum::<MyEnum>("THREE"));
        assert_eq!(None, string_to_enum::<MyEnum>(""));
    }

    // The death tests of the C++ are DCHECKs, which run in debug builds only.

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn max_value_too_small() {
        let _ = EnumTable::new(
            vec![
                EnumTableEntry::new(MyEnum::Zero, "ZERO"),
                EnumTableEntry::new(MyEnum::One, "ONE"),
                EnumTableEntry::new(MyEnum::Two, "TWO"),
            ],
            MyEnum::One,
        );
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn max_value_too_large() {
        let _ = EnumTable::new(
            vec![
                EnumTableEntry::new(MyEnum::Zero, "ZERO"),
                EnumTableEntry::new(MyEnum::One, "ONE"),
            ],
            MyEnum::Two,
        );
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn sorted_entries_out_of_order() {
        let _ = EnumTable::new(
            vec![
                EnumTableEntry::new(MyEnum::Zero, "ZERO"),
                EnumTableEntry::new(MyEnum::Two, "TWO"),
                EnumTableEntry::new(MyEnum::One, "ONE"),
            ],
            MyEnum::Two,
        );
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn unsorted_entries_are_sorted() {
        let _ = EnumTable::new_non_consecutive(vec![
            EnumTableEntry::new(MyEnum::Zero, "ZERO"),
            EnumTableEntry::new(MyEnum::One, "ONE"),
            EnumTableEntry::new(MyEnum::Two, "TWO"),
        ]);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn duplicate_enums() {
        let _ = EnumTable::new_non_consecutive(vec![
            EnumTableEntry::new(MyEnum::Zero, "ZERO"),
            EnumTableEntry::new(MyEnum::Two, "TWO"),
            EnumTableEntry::new(MyEnum::One, "ONE"),
            EnumTableEntry::new(MyEnum::Zero, "ZERO"),
        ]);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn duplicate_strings() {
        let _ = EnumTable::new(
            vec![
                EnumTableEntry::new(MyEnum::Zero, "FOO"),
                EnumTableEntry::new(MyEnum::One, "ONE"),
                EnumTableEntry::new(MyEnum::Two, "FOO"),
            ],
            MyEnum::Two,
        );
    }

    #[test]
    #[should_panic(expected = "No string for enum value: 3")]
    fn enum_to_string_invalid_value_is_notreached() {
        let table = EnumTable::new(
            vec![
                EnumTableEntry::new(Raw(0), "ZERO"),
                EnumTableEntry::new(Raw(1), "ONE"),
                EnumTableEntry::new(Raw(2), "TWO"),
            ],
            Raw(2),
        );
        let _ = table.get_string_or_notreached(Raw(3));
    }

    #[test]
    #[should_panic(expected = "No string for enum value: 3")]
    fn static_enum_to_string_invalid_value_is_notreached() {
        let _ = enum_to_string_constant(Raw(3));
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn huge_enum() {
        // Distinct strings, as in the C++ test, so that only the size check fails.
        const NAMES: [&str; 33] = [
            "k0", "k1", "k2", "k3", "k4", "k5", "k6", "k7", "k8", "k9", "k10", "k11", "k12", "k13",
            "k14", "k15", "k16", "k17", "k18", "k19", "k20", "k21", "k22", "k23", "k24", "k25",
            "k26", "k27", "k28", "k29", "k30", "k31", "k32",
        ];
        let data: Vec<EnumTableEntry<Raw>> = (0..33)
            .map(|i| EnumTableEntry::new(Raw(i), NAMES[i as usize]))
            .collect();
        let _ = EnumTable::new(data, Raw(32));
    }
}
