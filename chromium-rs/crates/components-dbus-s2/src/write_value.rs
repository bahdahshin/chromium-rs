// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/dbus/utils/write_value.h`.
//!
//! `WriteValue` of the C++ code is [`write_value`]. The types implement
//! [`WriteToMessage`], for the types that `IsSupportedDBusType` accepts. See
//! `read_value.rs` for the reading side.

use std::collections::BTreeMap;

use components_dbus_s1::types::{DBusType, ScopedFd, Signature};
use components_dbus_s1::variant::Variant;
use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::MessageWriter;
use dbus_s1::object_path::ObjectPath;

/// A type that can be written to a D-Bus message. Implemented for the types
/// that `IsSupportedDBusType` accepts in the C++ code.
pub trait WriteToMessage: DBusType {
    /// Writes the value to `writer`.
    fn write_to<L: LibDbus>(&self, writer: &mut MessageWriter<L>);
}

/// Writes a D-Bus `value` to `writer`. A [`Variant`] that is empty cannot be
/// written: see [`Variant::write`].
pub fn write_value<L: LibDbus, T: WriteToMessage>(writer: &mut MessageWriter<L>, value: &T) {
    value.write_to(writer);
}

macro_rules! impl_write_primitive {
    ($ty:ty, $append:ident) => {
        impl WriteToMessage for $ty {
            fn write_to<L: LibDbus>(&self, writer: &mut MessageWriter<L>) {
                writer.$append(*self);
            }
        }
    };
}

impl_write_primitive!(i16, append_int16);
impl_write_primitive!(u16, append_uint16);
impl_write_primitive!(i32, append_int32);
impl_write_primitive!(u32, append_uint32);
impl_write_primitive!(i64, append_int64);
impl_write_primitive!(u64, append_uint64);
impl_write_primitive!(bool, append_bool);
impl_write_primitive!(f64, append_double);
impl_write_primitive!(u8, append_byte);

impl WriteToMessage for String {
    fn write_to<L: LibDbus>(&self, writer: &mut MessageWriter<L>) {
        writer.append_string(self);
    }
}

impl WriteToMessage for ObjectPath {
    fn write_to<L: LibDbus>(&self, writer: &mut MessageWriter<L>) {
        writer.append_object_path(self);
    }
}

impl WriteToMessage for Signature {
    fn write_to<L: LibDbus>(&self, writer: &mut MessageWriter<L>) {
        writer.append_signature(self.value());
    }
}

impl WriteToMessage for ScopedFd {
    fn write_to<L: LibDbus>(&self, writer: &mut MessageWriter<L>) {
        writer.append_file_descriptor(self.get());
    }
}

impl WriteToMessage for Variant {
    fn write_to<L: LibDbus>(&self, writer: &mut MessageWriter<L>) {
        self.write(writer);
    }
}

impl<E: WriteToMessage> WriteToMessage for Vec<E> {
    /// The array case of `WriteValue`. The element type is the signature of
    /// `E`, so an empty vector still has a type.
    fn write_to<L: LibDbus>(&self, writer: &mut MessageWriter<L>) {
        let mut array_writer = MessageWriter::new(None);
        writer.open_array(&E::signature(), &mut array_writer);
        for element in self {
            write_value(&mut array_writer, element);
        }
        writer.close_container(&mut array_writer);
    }
}

impl<K: WriteToMessage + Ord, V: WriteToMessage> WriteToMessage for BTreeMap<K, V> {
    /// The dictionary case of `WriteValue`: an array of dictionary entries.
    fn write_to<L: LibDbus>(&self, writer: &mut MessageWriter<L>) {
        let mut array_writer = MessageWriter::new(None);
        writer.open_array(
            &format!("{{{}{}}}", K::signature(), V::signature()),
            &mut array_writer,
        );
        for (key, value) in self {
            let mut dict_entry_writer = MessageWriter::new(None);
            array_writer.open_dict_entry(&mut dict_entry_writer);
            write_value(&mut dict_entry_writer, key);
            write_value(&mut dict_entry_writer, value);
            array_writer.close_container(&mut dict_entry_writer);
        }
        writer.close_container(&mut array_writer);
    }
}

macro_rules! impl_write_tuple {
    ($($name:ident $idx:tt),+) => {
        impl<$($name: WriteToMessage),+> WriteToMessage for ($($name,)+) {
            /// The struct case of `WriteValue`: the members in order.
            fn write_to<L: LibDbus>(&self, writer: &mut MessageWriter<L>) {
                let mut struct_writer = MessageWriter::new(None);
                writer.open_struct(&mut struct_writer);
                $(write_value(&mut struct_writer, &self.$idx);)+
                writer.close_container(&mut struct_writer);
            }
        }
    };
}

impl_write_tuple!(A 0);
impl_write_tuple!(A 0, B 1);
impl_write_tuple!(A 0, B 1, C 2);
impl_write_tuple!(A 0, B 1, C 2, D 3);
impl_write_tuple!(A 0, B 1, C 2, D 3, E 4);
impl_write_tuple!(A 0, B 1, C 2, D 3, E 4, F 5);
impl_write_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
impl_write_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);
