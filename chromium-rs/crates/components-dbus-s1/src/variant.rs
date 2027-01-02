// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/dbus/utils/variant.h` and `variant.cc`.
//!
//! A [`Variant`] holds one D-Bus value together with its signature. It can be
//! wrapped from a Rust value, taken back as a value of a given type, and
//! written to or read from a D-Bus message.

use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::{DataType, MessageReader, MessageWriter};
use dbus_s1::object_path::ObjectPath;

use crate::types::{DBusType, ScopedFd, Signature};

/// The value held by a [`Variant`]. This is the state of the C++ `std::variant`.
#[doc(hidden)]
#[derive(Debug, Default, PartialEq)]
pub enum State {
    /// Default-constructed or moved-from.
    #[default]
    Empty,
    Bool(bool),
    Byte(u8),
    Int16(i16),
    Uint16(u16),
    Int32(i32),
    Uint32(u32),
    Int64(i64),
    Uint64(u64),
    Double(f64),
    String(String),
    ObjectPath(ObjectPath),
    Signature(Signature),
    UnixFd(ScopedFd),
    /// A dictionary, as a list of key and value pairs in order.
    Dictionary(Vec<(Variant, Variant)>),
    /// An array or a struct.
    Sequence(Vec<Variant>),
    /// A variant that holds another variant.
    Nested(Box<Variant>),
}

/// A D-Bus value of any type, with its signature.
///
/// A variant that has been taken from, or that was never filled, has an empty
/// signature. A variant cannot be copied, but it can be moved.
#[derive(Debug, Default)]
pub struct Variant {
    /// The D-Bus signature of the value. It is needed for empty arrays and
    /// dictionaries, whose element type cannot be read from the value.
    signature: String,
    state: State,
}

/// As `Variant::operator==` of the C++ code, two variants are equal when the
/// values they hold are equal. The signatures are not compared, so two empty
/// arrays of different element types are equal.
impl PartialEq for Variant {
    fn eq(&self, other: &Self) -> bool {
        self.state == other.state
    }
}

impl Variant {
    /// Creates an empty variant.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a variant that holds `value`, with the signature of its type.
    pub fn wrap<T: DBusType>(value: T) -> Self {
        Self {
            signature: T::signature(),
            state: value.into_state(),
        }
    }

    /// Takes the value out as a `T`. Returns `None` if the signature is not the
    /// signature of `T`, or if a nested value does not convert. In both cases
    /// the variant is empty afterwards.
    ///
    /// # Panics
    ///
    /// Panics if the held value is of another kind than its signature says.
    /// That cannot happen for variants made by this crate.
    pub fn take<T: DBusType>(&mut self) -> Option<T> {
        let state = std::mem::take(&mut self.state);
        let signature = std::mem::take(&mut self.signature);
        if signature != T::signature() {
            return None;
        }
        T::from_state(state)
    }

    /// Returns the D-Bus signature of the value. It is empty for an empty
    /// variant.
    pub fn signature(&self) -> &str {
        &self.signature
    }

    /// Writes the variant to `writer`. The variant must not be empty.
    ///
    /// # Panics
    ///
    /// Panics if the variant is empty. The C++ code calls `NOTREACHED` there.
    pub fn write<L: LibDbus>(&self, writer: &mut MessageWriter<L>) {
        let mut variant_writer = MessageWriter::new(None);
        writer.open_variant(&self.signature, &mut variant_writer);
        self.write_content(&mut variant_writer);
        writer.close_container(&mut variant_writer);
    }

    /// Reads a variant from `reader` into `self`. Returns true on success.
    pub fn read<L: LibDbus>(&mut self, reader: &mut MessageReader<L>) -> bool {
        let mut variant_reader = MessageReader::new(None);
        if !reader.pop_variant(&mut variant_reader) {
            return false;
        }
        let signature = variant_reader.get_data_signature();
        if !self.read_content(&mut variant_reader) || variant_reader.has_more_data() {
            return false;
        }
        self.signature = signature;
        true
    }

    /// Writes the held value, without the variant around it.
    fn write_content<L: LibDbus>(&self, writer: &mut MessageWriter<L>) {
        match &self.state {
            State::Empty => panic!("an empty variant cannot be written"),
            State::Bool(value) => writer.append_bool(*value),
            State::Byte(value) => writer.append_byte(*value),
            State::Int16(value) => writer.append_int16(*value),
            State::Uint16(value) => writer.append_uint16(*value),
            State::Int32(value) => writer.append_int32(*value),
            State::Uint32(value) => writer.append_uint32(*value),
            State::Int64(value) => writer.append_int64(*value),
            State::Uint64(value) => writer.append_uint64(*value),
            State::Double(value) => writer.append_double(*value),
            State::String(value) => writer.append_string(value),
            State::ObjectPath(value) => writer.append_object_path(value),
            State::Signature(value) => writer.append_signature(value.value()),
            State::UnixFd(value) => writer.append_file_descriptor(value.get()),
            State::Dictionary(pairs) => {
                let member_signature = self.signature.get(1..).unwrap_or_default();
                let mut array_writer = MessageWriter::new(None);
                writer.open_array(member_signature, &mut array_writer);
                for (key, value) in pairs {
                    let mut entry_writer = MessageWriter::new(None);
                    array_writer.open_dict_entry(&mut entry_writer);
                    key.write_content(&mut entry_writer);
                    value.write_content(&mut entry_writer);
                    array_writer.close_container(&mut entry_writer);
                }
                writer.close_container(&mut array_writer);
            }
            State::Sequence(members) => {
                if self.signature.starts_with('(') {
                    let mut struct_writer = MessageWriter::new(None);
                    writer.open_struct(&mut struct_writer);
                    for member in members {
                        member.write_content(&mut struct_writer);
                    }
                    writer.close_container(&mut struct_writer);
                } else {
                    assert!(
                        self.signature.starts_with('a'),
                        "a sequence has a struct or array signature"
                    );
                    let element_signature = self.signature.get(1..).unwrap_or_default();
                    let mut array_writer = MessageWriter::new(None);
                    writer.open_array(element_signature, &mut array_writer);
                    for element in members {
                        element.write_content(&mut array_writer);
                    }
                    writer.close_container(&mut array_writer);
                }
            }
            State::Nested(value) => value.write(writer),
        }
    }

    /// Reads the value at the reader's position into `self`. The signature is
    /// not set here: the caller sets it.
    fn read_content<L: LibDbus>(&mut self, reader: &mut MessageReader<L>) -> bool {
        // Reads a basic value with `pop`, and stores it in `state` on success.
        macro_rules! read_basic {
            ($pop:ident, $ty:ty, $variant:ident) => {{
                let mut value: $ty = Default::default();
                if !reader.$pop(&mut value) {
                    return false;
                }
                self.state = State::$variant(value);
                true
            }};
        }

        match reader.get_data_type() {
            DataType::Bool => read_basic!(pop_bool, bool, Bool),
            DataType::Byte => read_basic!(pop_byte, u8, Byte),
            DataType::Int16 => read_basic!(pop_int16, i16, Int16),
            DataType::Uint16 => read_basic!(pop_uint16, u16, Uint16),
            DataType::Int32 => read_basic!(pop_int32, i32, Int32),
            DataType::Uint32 => read_basic!(pop_uint32, u32, Uint32),
            DataType::Int64 => read_basic!(pop_int64, i64, Int64),
            DataType::Uint64 => read_basic!(pop_uint64, u64, Uint64),
            DataType::Double => read_basic!(pop_double, f64, Double),
            DataType::String => read_basic!(pop_string, String, String),
            DataType::ObjectPath => read_basic!(pop_object_path, ObjectPath, ObjectPath),
            DataType::Signature => {
                let mut value = String::new();
                if !reader.pop_signature(&mut value) {
                    return false;
                }
                self.state = State::Signature(Signature::new(value));
                true
            }
            DataType::UnixFd => match reader.pop_file_descriptor() {
                Some(fd) => {
                    self.state = State::UnixFd(ScopedFd::new(fd));
                    true
                }
                None => false,
            },
            DataType::Variant => {
                let mut nested = Variant::new();
                if !nested.read(reader) {
                    return false;
                }
                self.state = State::Nested(Box::new(nested));
                true
            }
            DataType::Array => {
                // An array of dictionary entries is a dictionary.
                let is_dictionary = reader.get_data_signature().as_bytes().get(1) == Some(&b'{');
                let mut array_reader = MessageReader::new(None);
                if !reader.pop_array(&mut array_reader) {
                    return false;
                }
                if is_dictionary {
                    let mut dictionary = Vec::new();
                    while array_reader.has_more_data() {
                        let mut entry_reader = MessageReader::new(None);
                        if !array_reader.pop_dict_entry(&mut entry_reader) {
                            return false;
                        }
                        let mut key = Variant::new();
                        let key_signature = entry_reader.get_data_signature();
                        if !key.read_content(&mut entry_reader) || !entry_reader.has_more_data() {
                            return false;
                        }
                        key.signature = key_signature;
                        let mut value = Variant::new();
                        let value_signature = entry_reader.get_data_signature();
                        if !value.read_content(&mut entry_reader) || entry_reader.has_more_data() {
                            return false;
                        }
                        value.signature = value_signature;
                        dictionary.push((key, value));
                    }
                    self.state = State::Dictionary(dictionary);
                } else {
                    let mut elements = Vec::new();
                    while array_reader.has_more_data() {
                        let mut element = Variant::new();
                        let element_signature = array_reader.get_data_signature();
                        if !element.read_content(&mut array_reader) {
                            return false;
                        }
                        element.signature = element_signature;
                        elements.push(element);
                    }
                    self.state = State::Sequence(elements);
                }
                true
            }
            DataType::Struct => {
                let mut struct_reader = MessageReader::new(None);
                if !reader.pop_struct(&mut struct_reader) {
                    return false;
                }
                let mut members = Vec::new();
                while struct_reader.has_more_data() {
                    let mut member = Variant::new();
                    let member_signature = struct_reader.get_data_signature();
                    if !member.read_content(&mut struct_reader) {
                        return false;
                    }
                    member.signature = member_signature;
                    members.push(member);
                }
                self.state = State::Sequence(members);
                true
            }
            DataType::DictEntry | DataType::InvalidData => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    // Port of `DBusVariantTest.DefaultConstruction`.
    #[test]
    fn default_construction() {
        let v = Variant::new();
        assert!(v.signature().is_empty());
    }

    // Port of `DBusVariantTest.WrapSignature`.
    #[test]
    fn wrap_signature() {
        type TestTuple = (i32, String);
        type TestMap = BTreeMap<u16, bool>;
        type TestVector = Vec<f64>;

        assert_eq!(Variant::wrap(true).signature(), "b");
        assert_eq!(Variant::wrap(1u8).signature(), "y");
        assert_eq!(Variant::wrap(2i16).signature(), "n");
        assert_eq!(Variant::wrap(3u16).signature(), "q");
        assert_eq!(Variant::wrap(4i32).signature(), "i");
        assert_eq!(Variant::wrap(5u32).signature(), "u");
        assert_eq!(Variant::wrap(6i64).signature(), "x");
        assert_eq!(Variant::wrap(7u64).signature(), "t");
        assert_eq!(Variant::wrap(8.0f64).signature(), "d");
        assert_eq!(Variant::wrap("nine".to_string()).signature(), "s");
        assert_eq!(Variant::wrap(ObjectPath::new("/ten")).signature(), "o");
        assert_eq!(Variant::wrap(Signature::new("a{sv}")).signature(), "g");
        assert_eq!(Variant::wrap(ScopedFd::default()).signature(), "h");

        // Containers.
        assert_eq!(Variant::wrap(TestVector::from([1.0])).signature(), "ad");
        assert_eq!(
            Variant::wrap(TestMap::from([(1, true)])).signature(),
            "a{qb}"
        );
        assert_eq!(
            Variant::wrap(TestTuple::from((1, "s".to_string()))).signature(),
            "(is)"
        );

        // Nested variant.
        let inner_variant = Variant::wrap("hello".to_string());
        let outer_variant = Variant::wrap(inner_variant);
        assert_eq!(outer_variant.signature(), "v");
    }

    // Port of `DBusVariantTest.ConstructorConvertsTypes`.
    #[test]
    fn constructor_converts_types() {
        let mut variant = Variant::wrap(123i32);
        assert_eq!(variant.signature(), "i");
        assert_eq!(variant.take::<i32>(), Some(123));

        variant = Variant::wrap(123i16);
        assert_eq!(variant.signature(), "n");
        assert_eq!(variant.take::<i16>(), Some(123));

        variant = Variant::wrap(123u8);
        assert_eq!(variant.signature(), "y");
        assert_eq!(variant.take::<u8>(), Some(123));
    }

    // Port of `DBusVariantTest.Equality`. The descriptors are plain numbers
    // here, as the C++ test uses pipes that are not needed to compare them.
    #[test]
    fn equality() {
        // Empty variants.
        assert_eq!(Variant::new(), Variant::new());

        // Primitives.
        assert_eq!(Variant::wrap(123i32), Variant::wrap(123i32));
        assert_ne!(Variant::wrap(123i32), Variant::wrap(456i32));

        // Different signature.
        assert_ne!(Variant::wrap(123i32), Variant::wrap(123u32));
        assert_ne!(Variant::wrap(123i32), Variant::new());
        assert_ne!(Variant::new(), Variant::wrap(123i32));
        assert_eq!(
            Variant::wrap("hello".to_string()),
            Variant::wrap("hello".to_string())
        );
        assert_ne!(
            Variant::wrap("hello".to_string()),
            Variant::wrap("world".to_string())
        );

        // Containers.
        let vec1 = vec![1i32, 2, 3];
        let vec2 = vec![1i32, 2, 3];
        let vec3 = vec![1i32, 2, 4];
        assert_eq!(Variant::wrap(vec1.clone()), Variant::wrap(vec2));
        assert_ne!(Variant::wrap(vec1), Variant::wrap(vec3));

        // Nested variants.
        assert_eq!(
            Variant::wrap(Variant::wrap(123i32)),
            Variant::wrap(Variant::wrap(123i32))
        );
        assert_ne!(
            Variant::wrap(Variant::wrap(123i32)),
            Variant::wrap(Variant::wrap(456i32))
        );

        // Moved-from variants are empty.
        let mut v1 = Variant::wrap(123i32);
        let v2 = std::mem::take(&mut v1);
        assert_eq!(v1, Variant::new());
        assert_eq!(v2, Variant::wrap(123i32));

        // Only the held values are compared, as in the C++ `operator==`: two
        // empty arrays of different element types hold the same (empty) value.
        assert_eq!(
            Variant::wrap(Vec::<i32>::new()),
            Variant::wrap(Vec::<String>::new())
        );
        assert_eq!(Variant::wrap(Vec::<i32>::new()).signature(), "ai");
        assert_eq!(Variant::wrap(Vec::<String>::new()).signature(), "as");

        // Descriptors compare by number.
        assert_ne!(
            Variant::wrap(ScopedFd::new(3)),
            Variant::wrap(ScopedFd::new(4))
        );
        assert_eq!(
            Variant::wrap(ScopedFd::default()),
            Variant::wrap(ScopedFd::default())
        );
    }

    // Port of the checks of `DBusVariantTest.VariantIsEmptyAfterSuccessfulTake`
    // and `VariantIsEmptyAfterFailedTake` that do not read a message.
    #[test]
    fn take_empties_the_variant() {
        let mut variant = Variant::wrap("text".to_string());
        assert_eq!(variant.take::<String>(), Some("text".to_string()));
        assert!(variant.signature().is_empty());

        let mut variant = Variant::wrap("text".to_string());
        assert_eq!(variant.take::<i32>(), None);
        assert!(variant.signature().is_empty());
    }
}
