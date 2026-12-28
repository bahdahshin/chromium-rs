// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base/json/json_string_value_serializer.h` and `.cc`: the serializer and
//! deserializer that work on a JSON string.

use crate::json_writer::{write_with_options, OPTIONS_OMIT_BINARY_VALUES, OPTIONS_PRETTY_PRINT};
use chromium_base::value::{JsonOptions, Value};

/// `ValueSerializer`, the base class of [`JsonStringValueSerializer`]. It is
/// not in any crate, so it is written here.
pub trait ValueSerializer {
    /// `ValueSerializer::Serialize`. Returns true on success.
    fn serialize(&mut self, root: &Value) -> bool;
}

/// `ValueDeserializer`, the base class of [`JsonStringValueDeserializer`].
pub trait ValueDeserializer {
    /// `ValueDeserializer::Deserialize`. On failure, `error_code` and
    /// `error_message` are set if they are given.
    fn deserialize(
        &mut self,
        error_code: Option<&mut i32>,
        error_message: Option<&mut String>,
    ) -> Option<Value>;
}

/// `ValueDeserializer::kErrorCodeInvalidFormat`.
pub const ERROR_CODE_INVALID_FORMAT: i32 = 1;

/// `base::JSON_PARSE_CHROMIUM_EXTENSIONS`, the default `options` of
/// [`JsonStringValueDeserializer::new`].
pub const JSON_PARSE_CHROMIUM_EXTENSIONS: i32 = (1 << 2) | (1 << 4) | (1 << 5);

/// Use this type to work with code that takes a [`ValueSerializer`]. To only
/// serialize a JSON string, use [`crate::json_writer`] instead.
pub struct JsonStringValueSerializer<'a> {
    /// Owned by the caller of the constructor.
    json_string: &'a mut String,
    /// If true, serialization spans multiple lines.
    pretty_print: bool,
}

impl<'a> JsonStringValueSerializer<'a> {
    /// `JSONStringValueSerializer(std::string*)`. The string is overwritten by
    /// each serialization.
    pub fn new(json_string: &'a mut String) -> Self {
        Self {
            json_string,
            pretty_print: false,
        }
    }

    /// `SerializeAndOmitBinaryValues`: as [`ValueSerializer::serialize`], with
    /// binary values left out. `Value` has no binary type, so this is the same
    /// as `serialize`.
    pub fn serialize_and_omit_binary_values(&mut self, root: &Value) -> bool {
        self.serialize_internal(root, true)
    }

    pub fn set_pretty_print(&mut self, new_value: bool) {
        self.pretty_print = new_value;
    }

    pub fn pretty_print(&self) -> bool {
        self.pretty_print
    }

    fn serialize_internal(&mut self, root: &Value, omit_binary_values: bool) -> bool {
        let mut options = 0;
        if omit_binary_values {
            options |= OPTIONS_OMIT_BINARY_VALUES;
        }
        if self.pretty_print {
            options |= OPTIONS_PRETTY_PRINT;
        }
        write_with_options(root, options, self.json_string, MAX_DEPTH)
    }
}

/// The `max_depth` default of `WriteJsonWithOptions`.
const MAX_DEPTH: usize = crate::json_writer::ABSOLUTE_MAX_DEPTH;

impl ValueSerializer for JsonStringValueSerializer<'_> {
    fn serialize(&mut self, root: &Value) -> bool {
        self.serialize_internal(root, false)
    }
}

/// Use this type to work with code that takes a [`ValueDeserializer`]. To only
/// read a JSON string, use `Value::from_json_with` in `chromium_base` instead.
pub struct JsonStringValueDeserializer<'a> {
    /// Owned by the caller of the constructor.
    json_string: &'a str,
    options: i32,
}

impl<'a> JsonStringValueDeserializer<'a> {
    /// `JSONStringValueDeserializer(string_view, int options)`. The text must
    /// outlive the deserializer. `options` is a bitmask of `JSONParserOptions`.
    /// Only the bits `JSON_ALLOW_TRAILING_COMMAS` (1), `JSON_ALLOW_COMMENTS`
    /// (4), `JSON_ALLOW_X_ESCAPES` (16) and `JSON_ALLOW_NEWLINES_IN_STRINGS`
    /// (32) are read. Other bits have no effect here.
    pub fn new(json_string: &'a str, options: i32) -> Self {
        Self {
            json_string,
            options,
        }
    }

    /// `JSONStringValueDeserializer(string_view)` with
    /// `JSON_PARSE_CHROMIUM_EXTENSIONS`.
    pub fn with_default_options(json_string: &'a str) -> Self {
        Self::new(json_string, JSON_PARSE_CHROMIUM_EXTENSIONS)
    }

    fn json_options(&self) -> JsonOptions {
        JsonOptions {
            trailing_commas: self.options & 1 != 0,
            comments: self.options & (1 << 2) != 0,
            x_escapes: self.options & (1 << 4) != 0,
            newlines_in_strings: self.options & (1 << 5) != 0,
        }
    }
}

impl ValueDeserializer for JsonStringValueDeserializer<'_> {
    /// Returns the value, or `None` with the error code and message set. The
    /// message is a fixed text: `chromium_base` does not give the line and
    /// column that `JSONReader` reports.
    fn deserialize(
        &mut self,
        error_code: Option<&mut i32>,
        error_message: Option<&mut String>,
    ) -> Option<Value> {
        match Value::from_json_with(self.json_string, self.json_options()) {
            Some(value) => Some(value),
            None => {
                if let Some(code) = error_code {
                    *code = ERROR_CODE_INVALID_FORMAT;
                }
                if let Some(message) = error_message {
                    "Invalid JSON".clone_into(message);
                }
                None
            }
        }
    }
}
