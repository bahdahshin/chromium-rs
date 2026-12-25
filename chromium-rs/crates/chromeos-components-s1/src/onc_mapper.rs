// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/onc/onc_mapper.h` and `onc_mapper.cc`.
//!
//! [`Mapper`] walks an ONC value along its [`OncValueSignature`]. Each method
//! has a default, which is the C++ default. An implementation overrides the
//! methods it needs, and calls the default of a method with the matching
//! `*_default` function, which is what `Mapper::MapField()` and the other base
//! calls do in C++.
//!
//! The C++ methods return `base::Value` and `base::DictValue`. A field that is
//! not mapped returns [`Value::Null`], which C++ calls a value of type `NONE`.

use chromium_base::value::{Dict, List, Value};

use crate::onc_signature::{get_field_signature, OncValueSignature, ValueType};

/// Maps an ONC value according to its signature, dropping unknown fields.
/// `Mapper` in C++.
pub trait Mapper {
    /// Calls [`Mapper::map_object`], [`Mapper::map_array`] or
    /// [`Mapper::map_primitive`] according to the type of `onc_value`. Sets
    /// `error` only on an error, and then the result is `Null`, `Mapper::MapValue()`.
    fn map_value(
        &self,
        signature: &OncValueSignature,
        onc_value: &Value,
        error: &mut bool,
    ) -> Value {
        map_value_default(self, signature, onc_value, error)
    }

    /// Maps a dictionary. By default it calls [`Mapper::map_fields`], which
    /// drops unknown fields. In this implementation only unknown fields are
    /// errors. `Mapper::MapObject()`.
    fn map_object(
        &self,
        signature: &OncValueSignature,
        onc_object: &Dict,
        error: &mut bool,
    ) -> Dict {
        map_object_default(self, signature, onc_object, error)
    }

    /// Maps a primitive value, which is every value but dictionaries and lists.
    /// By default it copies `onc_primitive`. `Mapper::MapPrimitive()`.
    fn map_primitive(
        &self,
        signature: &OncValueSignature,
        onc_primitive: &Value,
        error: &mut bool,
    ) -> Value {
        map_primitive_default(self, signature, onc_primitive, error)
    }

    /// Maps each field of `onc_object` with [`Mapper::map_field`], and adds the
    /// mapped fields to `result`. Sets `found_unknown_field` if the dictionary
    /// has an unknown field, and `nested_error` only if a nested mapping failed.
    /// `Mapper::MapFields()`.
    fn map_fields(
        &self,
        object_signature: &OncValueSignature,
        onc_object: &Dict,
        found_unknown_field: &mut bool,
        nested_error: &mut bool,
        result: &mut Dict,
    ) {
        map_fields_default(
            self,
            object_signature,
            onc_object,
            found_unknown_field,
            nested_error,
            result,
        )
    }

    /// Maps the value of field `field_name` according to its field signature
    /// in `object_signature`, with [`Mapper::map_value`]. Sets
    /// `found_unknown_field` and returns `Null` if the field is not in
    /// `object_signature`. `Mapper::MapField()`.
    fn map_field(
        &self,
        field_name: &str,
        object_signature: &OncValueSignature,
        onc_value: &Value,
        found_unknown_field: &mut bool,
        error: &mut bool,
    ) -> Value {
        map_field_default(
            self,
            field_name,
            object_signature,
            onc_value,
            found_unknown_field,
            error,
        )
    }

    /// Maps an array, with [`Mapper::map_entry`] for each entry. An entry that
    /// fails is dropped, and sets `nested_error`. `Mapper::MapArray()`.
    fn map_array(
        &self,
        array_signature: &OncValueSignature,
        onc_array: &List,
        nested_error: &mut bool,
    ) -> List {
        map_array_default(self, array_signature, onc_array, nested_error)
    }

    /// Maps one entry of an array, with [`Mapper::map_value`]. `index` is the
    /// position of the entry in the array. `Mapper::MapEntry()`.
    fn map_entry(
        &self,
        index: usize,
        signature: &OncValueSignature,
        onc_value: &Value,
        error: &mut bool,
    ) -> Value {
        map_entry_default(self, index, signature, onc_value, error)
    }
}

/// `Mapper::MapValue()`, the default of [`Mapper::map_value`].
pub fn map_value_default<M: Mapper + ?Sized>(
    mapper: &M,
    signature: &OncValueSignature,
    onc_value: &Value,
    error: &mut bool,
) -> Value {
    match onc_value {
        Value::Dict(onc_object) => {
            if signature.onc_type != ValueType::Dict {
                *error = true;
                return Value::Null;
            }
            Value::Dict(mapper.map_object(signature, onc_object, error))
        }
        Value::List(onc_array) => {
            if signature.onc_type != ValueType::List {
                *error = true;
                return Value::Null;
            }
            Value::List(mapper.map_array(signature, onc_array, error))
        }
        _ => {
            if signature.onc_type == ValueType::Dict || signature.onc_type == ValueType::List {
                *error = true;
                return Value::Null;
            }
            mapper.map_primitive(signature, onc_value, error)
        }
    }
}

/// `Mapper::MapObject()`, the default of [`Mapper::map_object`].
pub fn map_object_default<M: Mapper + ?Sized>(
    mapper: &M,
    signature: &OncValueSignature,
    onc_object: &Dict,
    error: &mut bool,
) -> Dict {
    let mut result = Dict::new();
    let mut found_unknown_field = false;
    mapper.map_fields(
        signature,
        onc_object,
        &mut found_unknown_field,
        error,
        &mut result,
    );
    if found_unknown_field {
        *error = true;
    }
    result
}

/// `Mapper::MapPrimitive()`, the default of [`Mapper::map_primitive`]. It copies
/// the value.
pub fn map_primitive_default<M: Mapper + ?Sized>(
    _mapper: &M,
    _signature: &OncValueSignature,
    onc_primitive: &Value,
    _error: &mut bool,
) -> Value {
    onc_primitive.clone()
}

/// `Mapper::MapFields()`, the default of [`Mapper::map_fields`].
pub fn map_fields_default<M: Mapper + ?Sized>(
    mapper: &M,
    object_signature: &OncValueSignature,
    onc_object: &Dict,
    found_unknown_field: &mut bool,
    nested_error: &mut bool,
    result: &mut Dict,
) {
    for (field_name, onc_value) in onc_object {
        let mut current_field_unknown = false;
        let result_value = mapper.map_field(
            field_name,
            object_signature,
            onc_value,
            &mut current_field_unknown,
            nested_error,
        );
        if current_field_unknown {
            *found_unknown_field = true;
        } else if !matches!(result_value, Value::Null) {
            result.insert(field_name.clone(), result_value);
        }
        // Otherwise the field maps to nothing, which C++ only allows after a
        // nested error (DCHECK(*nested_error)).
    }
}

/// `Mapper::MapField()`, the default of [`Mapper::map_field`].
pub fn map_field_default<M: Mapper + ?Sized>(
    mapper: &M,
    field_name: &str,
    object_signature: &OncValueSignature,
    onc_value: &Value,
    found_unknown_field: &mut bool,
    error: &mut bool,
) -> Value {
    match get_field_signature(object_signature, field_name) {
        Some(field_signature) => {
            mapper.map_value(field_signature.value_signature, onc_value, error)
        }
        None => {
            *found_unknown_field = true;
            Value::Null
        }
    }
}

/// `Mapper::MapArray()`, the default of [`Mapper::map_array`].
///
/// The C++ code `DCHECK`s that the array has an entry signature. Here a missing entry signature is an error for every entry.
pub fn map_array_default<M: Mapper + ?Sized>(
    mapper: &M,
    array_signature: &OncValueSignature,
    onc_array: &List,
    nested_error: &mut bool,
) -> List {
    let Some(entry_signature) = array_signature.onc_array_entry_signature else {
        if !onc_array.is_empty() {
            *nested_error = true;
        }
        return List::new();
    };
    let mut result_array = List::new();
    for (original_index, entry) in onc_array.iter().enumerate() {
        let mut error = false;
        let result_entry = mapper.map_entry(original_index, entry_signature, entry, &mut error);
        if !error {
            result_array.push(result_entry);
        }
        *nested_error |= error;
    }
    result_array
}

/// `Mapper::MapEntry()`, the default of [`Mapper::map_entry`]. It calls
/// [`Mapper::map_value`].
pub fn map_entry_default<M: Mapper + ?Sized>(
    mapper: &M,
    _index: usize,
    signature: &OncValueSignature,
    onc_value: &Value,
    error: &mut bool,
) -> Value {
    mapper.map_value(signature, onc_value, error)
}

/// A mapper with no overrides. It drops unknown fields and copies the rest.
pub struct DefaultMapper;

impl Mapper for DefaultMapper {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::onc_signature::{EAP_SIGNATURE, WIFI_SIGNATURE};

    #[test]
    fn default_mapper_copies_known_fields() {
        let mut dict = Dict::new();
        dict.insert("Identity".to_string(), Value::String("me".to_string()));
        let mut error = false;
        let mapped = DefaultMapper.map_object(&EAP_SIGNATURE, &dict, &mut error);
        assert!(!error);
        assert_eq!(mapped, dict);
    }

    #[test]
    fn default_mapper_drops_unknown_fields_and_errors() {
        let mut dict = Dict::new();
        dict.insert("Identity".to_string(), Value::String("me".to_string()));
        dict.insert("NotAField".to_string(), Value::Bool(true));
        let mut error = false;
        let mapped = DefaultMapper.map_object(&EAP_SIGNATURE, &dict, &mut error);
        assert!(error);
        assert!(mapped.contains_key("Identity"));
        assert!(!mapped.contains_key("NotAField"));
    }

    #[test]
    fn default_mapper_rejects_a_string_where_a_dict_is_expected() {
        let mut error = false;
        let mapped = DefaultMapper.map_value(
            &EAP_SIGNATURE,
            &Value::String("text".to_string()),
            &mut error,
        );
        assert!(error);
        assert!(matches!(mapped, Value::Null));
    }

    #[test]
    fn default_mapper_rejects_a_list_in_a_dict_signature() {
        let mut error = false;
        let mapped =
            DefaultMapper.map_value(&WIFI_SIGNATURE, &Value::List(List::new()), &mut error);
        assert!(error);
        assert!(matches!(mapped, Value::Null));
    }
}
