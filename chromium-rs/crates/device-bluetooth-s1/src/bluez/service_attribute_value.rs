// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluez/bluetooth_service_attribute_value_bluez.h` and `.cc`.
//!
//! The C++ `CHECK` in the constructor that takes a type, a size and a value
//! is an `Option` result here: [`BluetoothServiceAttributeValueBlueZ::new`]
//! returns `None` for a sequence. The C++ accessors `value()` and `sequence()`
//! dereference an optional or a pointer that may be empty, which is undefined
//! behaviour there. Here they return a null value and an empty sequence.

use chromium_base::value::Value;

/// `BluetoothServiceAttributeValueBlueZ::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Type {
    #[default]
    Null = 0,
    Uint = 1,
    Int = 2,
    Uuid = 3,
    String = 4,
    Bool = 5,
    Sequence = 6,
    Url = 7,
}

/// `BluetoothServiceAttributeValueBlueZ::Sequence`.
pub type Sequence = Vec<BluetoothServiceAttributeValueBlueZ>;

/// The value that `value()` gives where the C++ would dereference an empty
/// optional.
static NULL_VALUE: Value = Value::Null;

/// One attribute of a service record.
#[derive(Debug)]
pub struct BluetoothServiceAttributeValueBlueZ {
    /// `type_`.
    type_: Type,
    /// `size_`.
    size: usize,
    /// `value_`: empty for sequences.
    value: Option<Value>,
    /// `sequence_`: set only for sequences.
    sequence: Option<Box<Sequence>>,
}

impl Clone for BluetoothServiceAttributeValueBlueZ {
    /// The copy constructor. A sequence is copied element by element, and has
    /// no value; any other attribute has a copy of its value.
    fn clone(&self) -> Self {
        Self {
            type_: self.type_,
            size: self.size,
            value: self.value.clone(),
            sequence: self.sequence.clone(),
        }
    }

    /// The copy assignment `operator=`.
    fn clone_from(&mut self, source: &Self) {
        *self = source.clone();
    }
}

impl Default for BluetoothServiceAttributeValueBlueZ {
    /// The default constructor: a null value of size 0.
    fn default() -> Self {
        Self {
            type_: Type::Null,
            size: 0,
            value: Some(Value::Null),
            sequence: None,
        }
    }
}

impl BluetoothServiceAttributeValueBlueZ {
    /// `BluetoothServiceAttributeValueBlueZ(type, size, value)`. A sequence
    /// needs [`Self::from_sequence`], so `Type::Sequence` gives `None`, where
    /// the C++ `CHECK_NE` fails.
    pub fn new(type_: Type, size: usize, value: Option<Value>) -> Option<Self> {
        if type_ == Type::Sequence {
            return None;
        }
        Some(Self {
            type_,
            size,
            value,
            sequence: None,
        })
    }

    /// `BluetoothServiceAttributeValueBlueZ(std::unique_ptr<Sequence>)`. The
    /// size is the number of elements.
    pub fn from_sequence(sequence: Box<Sequence>) -> Self {
        Self {
            type_: Type::Sequence,
            size: sequence.len(),
            value: None,
            sequence: Some(sequence),
        }
    }

    /// `type()`.
    pub fn type_(&self) -> Type {
        self.type_
    }

    /// `size()`.
    pub fn size(&self) -> usize {
        self.size
    }

    /// `is_sequence()`.
    pub fn is_sequence(&self) -> bool {
        self.type_ == Type::Sequence
    }

    /// `sequence()`: the elements, or an empty slice when this is not a
    /// sequence.
    pub fn sequence(&self) -> &[BluetoothServiceAttributeValueBlueZ] {
        self.sequence.as_deref().map_or(&[], Vec::as_slice)
    }

    /// `value()`: the value, or null for a sequence.
    pub fn value(&self) -> &Value {
        self.value.as_ref().unwrap_or(&NULL_VALUE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVICE_UUID: &str = "00001801-0000-1000-8000-00805f9b34fb";

    fn check_uuid_value(value: &BluetoothServiceAttributeValueBlueZ, uuid: &str) {
        assert_eq!(Type::Uuid, value.type_());
        assert!(matches!(value.value(), Value::String(_)));
        assert_eq!(Some(uuid), value.value().as_str());
    }

    fn check_int_value(value: &BluetoothServiceAttributeValueBlueZ, val: u32) {
        assert_eq!(Type::Int, value.type_());
        assert!(matches!(value.value(), Value::Int(_)));
        assert_eq!(val, value.value().as_int().map_or(0, |v| v as u32));
    }

    fn uuid_value() -> BluetoothServiceAttributeValueBlueZ {
        BluetoothServiceAttributeValueBlueZ::new(
            Type::Uuid,
            16,
            Some(Value::String(SERVICE_UUID.to_string())),
        )
        .unwrap_or_default()
    }

    fn int_value(val: i32) -> BluetoothServiceAttributeValueBlueZ {
        BluetoothServiceAttributeValueBlueZ::new(Type::Int, 4, Some(Value::Int(val)))
            .unwrap_or_default()
    }

    #[test]
    fn basic_value() {
        let value1 = uuid_value();
        let value2 = value1.clone();
        check_uuid_value(&value2, SERVICE_UUID);
    }

    #[test]
    fn sequence() {
        let value1 = uuid_value();
        let value2 = int_value(0x1337);
        let value3 = int_value(0x7331);
        let value4 = Box::new(vec![value1, value2, value3]);
        let value = BluetoothServiceAttributeValueBlueZ::from_sequence(value4);
        assert_eq!(3, value.size());
        let s = value.sequence();
        assert_eq!(3, s.len());
        check_uuid_value(&s[0], SERVICE_UUID);
        check_int_value(&s[2], 0x7331);
        check_int_value(&s[1], 0x1337);
    }

    #[test]
    fn nested_value() {
        let value1 = uuid_value();
        let value2 = int_value(0x1337);
        let value3 = BluetoothServiceAttributeValueBlueZ::from_sequence(Box::new(vec![
            value1.clone(),
            value2.clone(),
        ]));
        let value4 =
            BluetoothServiceAttributeValueBlueZ::from_sequence(Box::new(vec![value3.clone()]));
        let value = BluetoothServiceAttributeValueBlueZ::from_sequence(Box::new(vec![
            value1, value2, value3, value4,
        ]));
        // Check outer layer first.
        assert_eq!(4, value.size());
        let v5 = value.sequence();
        assert_eq!(4, v5.len());
        check_uuid_value(&v5[0], SERVICE_UUID);
        check_int_value(&v5[1], 0x1337);
        // Check value3.
        assert_eq!(2, v5[2].size());
        assert_eq!(Type::Sequence, v5[2].type_());
        let v3 = v5[2].sequence();
        assert_eq!(2, v3.len());
        check_uuid_value(&v3[0], SERVICE_UUID);
        check_int_value(&v3[1], 0x1337);
        // Check value4 now.
        assert_eq!(1, v5[3].size());
        assert_eq!(Type::Sequence, v5[3].type_());
        let v4 = v5[3].sequence();
        assert_eq!(1, v4.len());
        // Check value3 again.
        assert_eq!(2, v4[0].size());
        assert_eq!(Type::Sequence, v4[0].type_());
        let v31 = v4[0].sequence();
        assert_eq!(2, v31.len());
        check_uuid_value(&v31[0], SERVICE_UUID);
        check_int_value(&v31[1], 0x1337);
    }

    #[test]
    fn copy_assignment() {
        let value1 = uuid_value();
        let value2 = int_value(0x1337);
        let value3 = int_value(0x7331);
        let value4 = BluetoothServiceAttributeValueBlueZ::from_sequence(Box::new(vec![
            value1, value2, value3,
        ]));
        let value = value4.clone();
        drop(value4);
        assert_eq!(3, value.size());
        let s = value.sequence();
        assert_eq!(3, s.len());
        check_uuid_value(&s[0], SERVICE_UUID);
        check_int_value(&s[2], 0x7331);
        check_int_value(&s[1], 0x1337);
    }

    #[test]
    fn sequence_type_needs_from_sequence() {
        assert!(BluetoothServiceAttributeValueBlueZ::new(Type::Sequence, 0, None).is_none());
    }
}
