// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/dbus/utils/read_value.h`.
//!
//! `ReadValue<T>` of the C++ code is [`read_value`]. The C++ templates are
//! selected by type. Here the types implement [`ReadFromMessage`], and the
//! implementations are in this file, for the types that `IsSupportedDBusType`
//! accepts: the primitives, strings, object paths, signatures, file
//! descriptors, vectors (arrays), `BTreeMap` (dictionaries), tuples (structs)
//! and [`Variant`].

use std::collections::BTreeMap;

use components_dbus_s1::types::{DBusType, ScopedFd, Signature};
use components_dbus_s1::variant::Variant;
use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::MessageReader;
use dbus_s1::object_path::ObjectPath;

/// A type that can be read from a D-Bus message. Implemented for the types
/// that `IsSupportedDBusType` accepts in the C++ code.
pub trait ReadFromMessage: DBusType {
    /// Reads a value of this type from `reader`. Returns `None` if the value
    /// could not be read. On success the reader is advanced past the value.
    fn read_from<L: LibDbus>(reader: &mut MessageReader<L>) -> Option<Self>;
}

/// Deserializes a D-Bus type `T` from `reader`. Returns `None` if the value
/// could not be read. `reader` is advanced on success or failure.
pub fn read_value<L: LibDbus, T: ReadFromMessage>(reader: &mut MessageReader<L>) -> Option<T> {
    T::read_from(reader)
}

macro_rules! impl_read_primitive {
    ($ty:ty, $pop:ident) => {
        impl ReadFromMessage for $ty {
            fn read_from<L: LibDbus>(reader: &mut MessageReader<L>) -> Option<Self> {
                let mut value: $ty = Default::default();
                if reader.$pop(&mut value) {
                    Some(value)
                } else {
                    None
                }
            }
        }
    };
}

impl_read_primitive!(i16, pop_int16);
impl_read_primitive!(u16, pop_uint16);
impl_read_primitive!(i32, pop_int32);
impl_read_primitive!(u32, pop_uint32);
impl_read_primitive!(i64, pop_int64);
impl_read_primitive!(u64, pop_uint64);
impl_read_primitive!(bool, pop_bool);
impl_read_primitive!(f64, pop_double);
impl_read_primitive!(u8, pop_byte);
impl_read_primitive!(String, pop_string);
impl_read_primitive!(ObjectPath, pop_object_path);

impl ReadFromMessage for Signature {
    fn read_from<L: LibDbus>(reader: &mut MessageReader<L>) -> Option<Self> {
        let mut value = String::new();
        if !reader.pop_signature(&mut value) {
            return None;
        }
        Some(Signature::new(value))
    }
}

impl ReadFromMessage for ScopedFd {
    fn read_from<L: LibDbus>(reader: &mut MessageReader<L>) -> Option<Self> {
        reader.pop_file_descriptor().map(ScopedFd::new)
    }
}

impl ReadFromMessage for Variant {
    fn read_from<L: LibDbus>(reader: &mut MessageReader<L>) -> Option<Self> {
        let mut variant = Variant::new();
        if !variant.read(reader) {
            return None;
        }
        Some(variant)
    }
}

impl<E: ReadFromMessage> ReadFromMessage for Vec<E> {
    /// The array case of `ReadValue`: reads each element until the array is
    /// empty. Any element that fails makes the whole array fail.
    fn read_from<L: LibDbus>(reader: &mut MessageReader<L>) -> Option<Self> {
        let mut array_reader = MessageReader::new(None);
        if !reader.pop_array(&mut array_reader) {
            return None;
        }
        let mut result = Vec::new();
        while array_reader.has_more_data() {
            let element = read_value::<L, E>(&mut array_reader)?;
            result.push(element);
        }
        Some(result)
    }
}

impl<K: ReadFromMessage + Ord, V: ReadFromMessage> ReadFromMessage for BTreeMap<K, V> {
    /// The dictionary case of `ReadValue`. A key that is already present keeps
    /// its first value, as `std::map::emplace` does.
    fn read_from<L: LibDbus>(reader: &mut MessageReader<L>) -> Option<Self> {
        let mut array_reader = MessageReader::new(None);
        if !reader.pop_array(&mut array_reader) {
            return None;
        }
        let mut map = BTreeMap::new();
        while array_reader.has_more_data() {
            let mut dict_entry_reader = MessageReader::new(None);
            if !array_reader.pop_dict_entry(&mut dict_entry_reader) {
                return None;
            }
            let key = read_value::<L, K>(&mut dict_entry_reader)?;
            let value = read_value::<L, V>(&mut dict_entry_reader)?;
            map.entry(key).or_insert(value);
        }
        Some(map)
    }
}

macro_rules! impl_read_tuple {
    ($($name:ident),+) => {
        impl<$($name: ReadFromMessage),+> ReadFromMessage for ($($name,)+) {
            /// The struct case of `ReadValue`. The struct must end after its
            /// last member.
            fn read_from<L: LibDbus>(reader: &mut MessageReader<L>) -> Option<Self> {
                let mut struct_reader = MessageReader::new(None);
                if !reader.pop_struct(&mut struct_reader) {
                    return None;
                }
                let value = ($(read_value::<L, $name>(&mut struct_reader)?,)+);
                if struct_reader.has_more_data() {
                    return None;
                }
                Some(value)
            }
        }
    };
}

impl_read_tuple!(A);
impl_read_tuple!(A, B);
impl_read_tuple!(A, B, C);
impl_read_tuple!(A, B, C, D);
impl_read_tuple!(A, B, C, D, E);
impl_read_tuple!(A, B, C, D, E, F);
impl_read_tuple!(A, B, C, D, E, F, G);
impl_read_tuple!(A, B, C, D, E, F, G, H);
