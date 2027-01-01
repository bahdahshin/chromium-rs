// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/renderer/bindings/api_invocation_errors.{h,cc}`: the
//! error strings and the helpers that build them when an API call is parsed.
//!
//! The C++ `std::set<std::string>` becomes a `BTreeSet<String>`, which keeps
//! the same byte-wise order. The C++ `%s` formatting of `std::string_view`
//! becomes `format!` with `&str`.

use std::collections::BTreeSet;

/// Strings for the expected types.
pub const TYPE_STRING: &str = "string";
pub const TYPE_DOUBLE: &str = "number";
pub const TYPE_BOOLEAN: &str = "boolean";
pub const TYPE_INTEGER: &str = "integer";
pub const TYPE_OBJECT: &str = "object";
pub const TYPE_LIST: &str = "array";
pub const TYPE_BINARY: &str = "binary";
pub const TYPE_FUNCTION: &str = "function";
pub const TYPE_UNDEFINED: &str = "undefined";
pub const TYPE_NULL: &str = "null";
pub const TYPE_ANY: &str = "any";

/// Returns a message that lists the valid values of an enum.
pub fn invalid_enum_value(valid_enums: &BTreeSet<String>) -> String {
    let options: Vec<&str> = valid_enums.iter().map(String::as_str).collect();
    format!("Value must be one of {}.", options.join(", "))
}

/// Returns a message that a required property is missing.
pub fn missing_required_property(property_name: &str) -> String {
    format!("Missing required property '{property_name}'.")
}

/// Returns a message that a property is not expected.
pub fn unexpected_property(property_name: &str) -> String {
    format!("Unexpected property: '{property_name}'.")
}

/// Returns a message that an array has fewer items than required.
pub fn too_few_array_items(minimum: i32, found: i32) -> String {
    format!("Array must have at least {minimum} items; found {found}.")
}

/// Returns a message that an array has more items than allowed.
pub fn too_many_array_items(maximum: i32, found: i32) -> String {
    format!("Array must have at most {maximum} items; found {found}.")
}

/// Returns a message that a string is shorter than required.
pub fn too_few_string_chars(minimum: i32, found: i32) -> String {
    format!("String must have at least {minimum} characters; found {found}.")
}

/// Returns a message that a string is longer than allowed.
pub fn too_many_string_chars(maximum: i32, found: i32) -> String {
    format!("String must have at most {maximum} characters; found {found}.")
}

/// Returns a message that a number is below the minimum.
pub fn number_too_small(minimum: i32) -> String {
    format!("Value must be at least {minimum}.")
}

/// Returns a message that a number is above the maximum.
pub fn number_too_large(maximum: i32) -> String {
    format!("Value must be at most {maximum}.")
}

/// Returns a message that a number is NaN or infinite.
pub fn number_is_nan_or_infinity() -> String {
    "Value must not be NaN or Infinity.".to_string()
}

/// Returns a message that a value has the wrong type.
pub fn invalid_type(expected_type: &str, actual_type: &str) -> String {
    format!("Invalid type: expected {expected_type}, found {actual_type}.")
}

/// Returns a message that a value is not an instance of the given type.
pub fn not_an_instance(instance_type: &str) -> String {
    format!("Value must be an instance of {instance_type}.")
}

/// Returns a message that a value matched none of the choices.
pub fn invalid_choice() -> &'static str {
    "Value did not match any choice."
}

/// Returns a message that a value cannot be serialized.
pub fn unserializable_value() -> &'static str {
    "Value is unserializable."
}

/// Returns a message that a script threw an error.
pub fn script_threw_error() -> &'static str {
    "Script threw an error."
}

/// Returns a message that too many arguments were passed.
pub fn too_many_arguments() -> &'static str {
    "Too many arguments."
}

/// Returns a message that no signature of the API matches.
pub fn no_matching_signature() -> &'static str {
    "No matching signature."
}

/// Returns a message that a required argument is missing.
pub fn missing_required_argument(argument_name: &str) -> String {
    format!("Missing required argument '{argument_name}'.")
}

/// Returns a message that an error was found at an index in an array.
pub fn index_error(index: u32, error: &str) -> String {
    format!("Error at index {index}: {error}")
}

/// Returns a message that an error was found at a property of an object.
pub fn property_error(property_name: &str, error: &str) -> String {
    format!("Error at property '{property_name}': {error}")
}

/// Returns a message that an error was found at a parameter of a signature.
pub fn argument_error(parameter_name: &str, error: &str) -> String {
    format!("Error at parameter '{parameter_name}': {error}")
}

/// Returns a message that an API method was called with an invalid signature.
pub fn invocation_error(method_name: &str, expected_signature: &str, error: &str) -> String {
    format!("Error in invocation of {method_name}({expected_signature}): {error}")
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tests chaining errors for more complicated errors. More of a set of
    // example strings than a test of the logic itself (which is pretty simple).
    #[test]
    fn chained_errors() {
        assert_eq!(
            "Error at index 0: Invalid type: expected string, found integer.",
            index_error(0, &invalid_type(TYPE_STRING, TYPE_INTEGER))
        );
        assert_eq!(
            "Error at property 'foo': Invalid type: expected string, found integer.",
            property_error("foo", &invalid_type(TYPE_STRING, TYPE_INTEGER))
        );
        assert_eq!(
            "Error at property 'foo': Error at index 1: \
             Invalid type: expected string, found integer.",
            property_error(
                "foo",
                &index_error(1, &invalid_type(TYPE_STRING, TYPE_INTEGER))
            )
        );

        assert_eq!(
            "Error at parameter 'foo': Invalid type: expected string, found integer.",
            argument_error("foo", &invalid_type(TYPE_STRING, TYPE_INTEGER))
        );
        assert_eq!(
            "Error at parameter 'foo': Error at index 0: \
             Invalid type: expected string, found integer.",
            argument_error(
                "foo",
                &index_error(0, &invalid_type(TYPE_STRING, TYPE_INTEGER))
            )
        );

        assert_eq!(
            "Error in invocation of tabs.query(\
             object details, function callback): \
             Error at parameter 'details': Unexpected property: 'foo'.",
            invocation_error(
                "tabs.query",
                "object details, function callback",
                &argument_error("details", &unexpected_property("foo"))
            )
        );
    }

    #[test]
    fn type_names_match_cpp() {
        assert_eq!(TYPE_STRING, "string");
        assert_eq!(TYPE_DOUBLE, "number");
        assert_eq!(TYPE_BOOLEAN, "boolean");
        assert_eq!(TYPE_INTEGER, "integer");
        assert_eq!(TYPE_OBJECT, "object");
        assert_eq!(TYPE_LIST, "array");
        assert_eq!(TYPE_BINARY, "binary");
        assert_eq!(TYPE_FUNCTION, "function");
        assert_eq!(TYPE_UNDEFINED, "undefined");
        assert_eq!(TYPE_NULL, "null");
        assert_eq!(TYPE_ANY, "any");
    }

    #[test]
    fn invalid_enum_value_lists_sorted_values() {
        let valid: BTreeSet<String> = ["b", "a", "c"].iter().map(|s| s.to_string()).collect();
        assert_eq!("Value must be one of a, b, c.", invalid_enum_value(&valid));
        assert_eq!(
            "Value must be one of .",
            invalid_enum_value(&BTreeSet::new())
        );
    }

    #[test]
    fn number_and_array_messages() {
        assert_eq!(
            "Array must have at least 2 items; found 1.",
            too_few_array_items(2, 1)
        );
        assert_eq!(
            "Array must have at most 3 items; found 4.",
            too_many_array_items(3, 4)
        );
        assert_eq!(
            "String must have at least 5 characters; found 2.",
            too_few_string_chars(5, 2)
        );
        assert_eq!(
            "String must have at most 6 characters; found 7.",
            too_many_string_chars(6, 7)
        );
        assert_eq!("Value must be at least -1.", number_too_small(-1));
        assert_eq!("Value must be at most 10.", number_too_large(10));
        assert_eq!(
            "Value must not be NaN or Infinity.",
            number_is_nan_or_infinity()
        );
    }

    #[test]
    fn fixed_messages() {
        assert_eq!("Value did not match any choice.", invalid_choice());
        assert_eq!("Value is unserializable.", unserializable_value());
        assert_eq!("Script threw an error.", script_threw_error());
        assert_eq!("Too many arguments.", too_many_arguments());
        assert_eq!("No matching signature.", no_matching_signature());
    }

    #[test]
    fn argument_and_property_messages() {
        assert_eq!(
            "Missing required property 'bar'.",
            missing_required_property("bar")
        );
        assert_eq!("Unexpected property: 'bar'.", unexpected_property("bar"));
        assert_eq!(
            "Missing required argument 'url'.",
            missing_required_argument("url")
        );
        assert_eq!(
            "Value must be an instance of Date.",
            not_an_instance("Date")
        );
    }
}
