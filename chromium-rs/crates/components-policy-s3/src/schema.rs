// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/schema.h` and `schema.cc`: the
//! schema of a policy. A [`Schema`] says what type a policy value has, and
//! checks and normalizes values against that type.
//!
//! A schema is parsed from JSON with [`Schema::parse`], or wrapped around
//! static tables with [`Schema::wrap`]. Each schema node is a clone-cheap
//! handle into shared storage, as in C++.
//!
//! Regular expressions (`"pattern"` and `"patternProperties"`) need a regular
//! expression engine, which is a third-party library (RE2 in C++). It is taken
//! as a [`RegexEngine`] trait that the caller supplies.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::sync::{Arc, Mutex, PoisonError};

use chromium_base::value::{Dict, JsonOptions, List, Value};
use components_policy_s1::json_schema_constants as schema;
use components_policy_s2::schema_internal::{
    PropertiesNode, PropertyNode, RestrictionNode, SchemaData, SchemaNode,
};
use components_prefs_s1::ValueType;

/// `kInvalid`: the index of a node that is not present.
const INVALID: i16 = -1;

/// `kSensitiveValueMask`: the string that hides sensitive policy values.
pub const SENSITIVE_VALUE_MASK: &str = "********";

/// `kSchemaOptionsNone`.
pub const SCHEMA_OPTIONS_NONE: i32 = 0;

/// `kSchemaOptionsIgnoreUnknownAttributes`.
pub const SCHEMA_OPTIONS_IGNORE_UNKNOWN_ATTRIBUTES: i32 = 1 << 0;

/// The error of an internal table that is inconsistent. C++ reports this when
/// the sizes of the tables do not match.
const CHROME_BUG: &str =
    "Failed to parse the schema due to a Chrome bug. Please file a new issue at http://crbug.com";

/// A regular expression engine, which compiles the patterns of a schema.
///
/// This stands for the RE2 library that C++ uses.
pub trait RegexEngine: Send + Sync {
    /// Compiles `pattern`. On failure returns the error text of the engine,
    /// which is part of the schema error message.
    fn compile(&self, pattern: &str) -> Result<Arc<dyn CompiledRegex>, String>;
}

/// A compiled regular expression, `re2::RE2`.
pub trait CompiledRegex: Send + Sync {
    /// `RE2::PartialMatch`: true if the pattern matches anywhere in `text`.
    fn partial_match(&self, text: &str) -> bool;
}

/// One entry of the error path of a validation failure: a list index or a
/// dictionary key. `PolicyErrorPath` in C++ is `std::variant<int, std::string>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErrorPathItem {
    /// A list index.
    Index(i32),
    /// A dictionary key.
    Key(String),
}

/// The error path, which leads to the error that was found. Members can be list
/// indices or dictionary keys.
pub type PolicyErrorPath = Vec<ErrorPathItem>;

/// Returns a formatted string for `error_path`, consisting of list indices and
/// dictionary keys. For example, `error_path_to_string("TestPolicy", [4,
/// "testField"])` is `"TestPolicy[4].testField"`.
pub fn error_path_to_string(policy_name: &str, error_path: &[ErrorPathItem]) -> String {
    if error_path.is_empty() {
        return String::new();
    }
    let mut out = policy_name.to_string();
    for entry in error_path {
        match entry {
            ErrorPathItem::Index(index) => {
                let _ = write!(out, "[{index}]");
            }
            ErrorPathItem::Key(key) => {
                out.push('.');
                out.push_str(key);
            }
        }
    }
    out
}

/// Describes the strategy for unknown properties and invalid values, for
/// `Schema::validate` and `Schema::normalize`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaOnErrorStrategy {
    /// No errors are allowed. Do not use this for policies: it stops future
    /// changes to the policy, since older clients reject a new field.
    SchemaStrict,
    /// Unknown properties in any dictionary are ignored.
    SchemaAllowUnknown,
    /// As `SchemaAllowUnknown`, and invalid list entries are ignored for all
    /// lists. Only use this where dropping list items is safe.
    SchemaAllowUnknownAndInvalidListEntry,
    /// As `SchemaAllowUnknown`, but unknown properties add no error message.
    SchemaAllowUnknownWithoutWarning,
}

/// One entry of a table from a schema key to the type of its value.
struct KeyToValueType {
    key: &'static str,
    value_type: ValueType,
}

/// `kSchemaTypesToValueTypes`. Sorted, for binary search.
const SCHEMA_TYPES_TO_VALUE_TYPES: &[KeyToValueType] = &[
    KeyToValueType {
        key: schema::ARRAY,
        value_type: ValueType::List,
    },
    KeyToValueType {
        key: schema::BOOLEAN,
        value_type: ValueType::Bool,
    },
    KeyToValueType {
        key: schema::INTEGER,
        value_type: ValueType::Int,
    },
    KeyToValueType {
        key: schema::NUMBER,
        value_type: ValueType::Double,
    },
    KeyToValueType {
        key: schema::OBJECT,
        value_type: ValueType::Dict,
    },
    KeyToValueType {
        key: schema::STRING,
        value_type: ValueType::String,
    },
];

/// `kAttributesAndTypesForArray`.
const ATTRIBUTES_AND_TYPES_FOR_ARRAY: &[KeyToValueType] = &[
    KeyToValueType {
        key: schema::DESCRIPTION,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::ID,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::ITEMS,
        value_type: ValueType::Dict,
    },
    KeyToValueType {
        key: schema::SENSITIVE_VALUE,
        value_type: ValueType::Bool,
    },
    KeyToValueType {
        key: schema::TITLE,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::TYPE,
        value_type: ValueType::String,
    },
];

/// `kAttributesAndTypesForBoolean`.
const ATTRIBUTES_AND_TYPES_FOR_BOOLEAN: &[KeyToValueType] = &[
    KeyToValueType {
        key: schema::DESCRIPTION,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::ID,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::SENSITIVE_VALUE,
        value_type: ValueType::Bool,
    },
    KeyToValueType {
        key: schema::TITLE,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::TYPE,
        value_type: ValueType::String,
    },
];

/// `kAttributesAndTypesForInteger`.
const ATTRIBUTES_AND_TYPES_FOR_INTEGER: &[KeyToValueType] = &[
    KeyToValueType {
        key: schema::DESCRIPTION,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::ENUM,
        value_type: ValueType::List,
    },
    KeyToValueType {
        key: schema::ID,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::MAXIMUM,
        value_type: ValueType::Double,
    },
    KeyToValueType {
        key: schema::MINIMUM,
        value_type: ValueType::Double,
    },
    KeyToValueType {
        key: schema::SENSITIVE_VALUE,
        value_type: ValueType::Bool,
    },
    KeyToValueType {
        key: schema::TITLE,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::TYPE,
        value_type: ValueType::String,
    },
];

/// `kAttributesAndTypesForNumber`.
const ATTRIBUTES_AND_TYPES_FOR_NUMBER: &[KeyToValueType] = &[
    KeyToValueType {
        key: schema::DESCRIPTION,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::ID,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::SENSITIVE_VALUE,
        value_type: ValueType::Bool,
    },
    KeyToValueType {
        key: schema::TITLE,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::TYPE,
        value_type: ValueType::String,
    },
];

/// `kAttributesAndTypesForObject`.
const ATTRIBUTES_AND_TYPES_FOR_OBJECT: &[KeyToValueType] = &[
    KeyToValueType {
        key: schema::ADDITIONAL_PROPERTIES,
        value_type: ValueType::Dict,
    },
    KeyToValueType {
        key: schema::DESCRIPTION,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::ID,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::PATTERN_PROPERTIES,
        value_type: ValueType::Dict,
    },
    KeyToValueType {
        key: schema::PROPERTIES,
        value_type: ValueType::Dict,
    },
    KeyToValueType {
        key: schema::REQUIRED,
        value_type: ValueType::List,
    },
    KeyToValueType {
        key: schema::SENSITIVE_VALUE,
        value_type: ValueType::Bool,
    },
    KeyToValueType {
        key: schema::TITLE,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::TYPE,
        value_type: ValueType::String,
    },
];

/// `kAttributesAndTypesForRef`. The C++ table is not sorted: `$ref` comes after
/// `description`. The lookup in `map_schema_key_to_value_type` is the C++ one,
/// so `$ref` is not found here, as in C++ (see the crate documentation).
const ATTRIBUTES_AND_TYPES_FOR_REF: &[KeyToValueType] = &[
    KeyToValueType {
        key: schema::DESCRIPTION,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::REF,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::TITLE,
        value_type: ValueType::String,
    },
];

/// `kAttributesAndTypesForString`.
const ATTRIBUTES_AND_TYPES_FOR_STRING: &[KeyToValueType] = &[
    KeyToValueType {
        key: schema::DESCRIPTION,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::ENUM,
        value_type: ValueType::List,
    },
    KeyToValueType {
        key: schema::ID,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::PATTERN,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::SENSITIVE_VALUE,
        value_type: ValueType::Bool,
    },
    KeyToValueType {
        key: schema::TITLE,
        value_type: ValueType::String,
    },
    KeyToValueType {
        key: schema::TYPE,
        value_type: ValueType::String,
    },
];

/// `std::lower_bound`, with the same probing as libc++ and libstdc++. Table
/// lookups use it, so an unsorted table gives the answer that C++ gives.
fn lower_bound<T>(items: &[T], is_less: impl Fn(&T) -> bool) -> usize {
    let mut first = 0;
    let mut len = items.len();
    while len > 0 {
        let half = len / 2;
        let middle = first + half;
        match items.get(middle) {
            Some(item) if is_less(item) => {
                first = middle + 1;
                len -= half + 1;
            }
            _ => len = half,
        }
    }
    first
}

/// `base::CompareCaseInsensitiveASCII`.
fn compare_case_insensitive_ascii(a: &str, b: &str) -> Ordering {
    a.bytes()
        .map(|c| c.to_ascii_lowercase())
        .cmp(b.bytes().map(|c| c.to_ascii_lowercase()))
}

/// The comparison of `std::lower_bound` over a table, `CompareToString`.
fn compare_to_string(entry: &KeyToValueType, key: &str) -> bool {
    entry.key < key
}

/// Returns the type of `schema_key` in `table`, the `MapSchemaKeyToValueType`
/// of C++. The table is searched with `lower_bound`.
fn map_schema_key_to_value_type(schema_key: &str, table: &[KeyToValueType]) -> Option<ValueType> {
    let index = lower_bound(table, |entry| compare_to_string(entry, schema_key));
    let entry = table.get(index)?;
    (entry.key == schema_key).then_some(entry.value_type)
}

/// `SchemaTypeToValueType`: the type named by a schema's `"type"`.
fn schema_type_to_value_type(schema_type: &str) -> Option<ValueType> {
    map_schema_key_to_value_type(schema_type, SCHEMA_TYPES_TO_VALUE_TYPES)
}

/// `StrategyAllowUnknown`.
fn strategy_allow_unknown(strategy: SchemaOnErrorStrategy) -> bool {
    strategy != SchemaOnErrorStrategy::SchemaStrict
}

/// `StrategyAllowInvalidListEntry`.
fn strategy_allow_invalid_list_entry(strategy: SchemaOnErrorStrategy) -> bool {
    strategy == SchemaOnErrorStrategy::SchemaAllowUnknownAndInvalidListEntry
}

/// `StrategyAllowUnknownWithoutWarning`.
fn strategy_allow_unknown_without_warning(strategy: SchemaOnErrorStrategy) -> bool {
    strategy == SchemaOnErrorStrategy::SchemaAllowUnknownWithoutWarning
}

/// `SchemaErrorFound`: clears the error path and sets the message.
fn schema_error_found(
    out_error_path: Option<&mut PolicyErrorPath>,
    out_error: Option<&mut String>,
    msg: &str,
) {
    if let Some(path) = out_error_path {
        path.clear();
    }
    if let Some(error) = out_error {
        *error = msg.to_string();
    }
}

/// `AddListIndexPrefixToPath`.
fn add_list_index_prefix_to_path(index: usize, path: Option<&mut PolicyErrorPath>) {
    if let Some(path) = path {
        let index = i32::try_from(index).unwrap_or(i32::MAX);
        path.insert(0, ErrorPathItem::Index(index));
    }
}

/// `AddDictKeyPrefixToPath`.
fn add_dict_key_prefix_to_path(key: &str, path: Option<&mut PolicyErrorPath>) {
    if let Some(path) = path {
        path.insert(0, ErrorPathItem::Key(key.to_string()));
    }
}

/// `IgnoreUnknownAttributes`.
fn ignore_unknown_attributes(options: i32) -> bool {
    options & SCHEMA_OPTIONS_IGNORE_UNKNOWN_ATTRIBUTES != 0
}

/// `CheckType`: the types are equal, or an integer is given for a double.
fn check_type(value: &Value, expected_type: ValueType) -> bool {
    ValueType::of(value) == expected_type
        || (matches!(value, Value::Int(_)) && expected_type == ValueType::Double)
}

/// `IsValidType`: whether `type_string` is a schema type.
fn is_valid_type(type_string: &str) -> bool {
    schema_type_to_value_type(type_string).is_some()
}

/// The attribute table for a schema type, as `ValidateAttributesAndTypes`
/// chooses it. An unknown type has no table, so each attribute is unknown; C++
/// reaches this only through `NOTREACHED`.
fn attributes_for_type(type_string: &str) -> &'static [KeyToValueType] {
    match type_string {
        schema::ARRAY => ATTRIBUTES_AND_TYPES_FOR_ARRAY,
        schema::BOOLEAN => ATTRIBUTES_AND_TYPES_FOR_BOOLEAN,
        schema::INTEGER => ATTRIBUTES_AND_TYPES_FOR_INTEGER,
        schema::NUMBER => ATTRIBUTES_AND_TYPES_FOR_NUMBER,
        schema::OBJECT => ATTRIBUTES_AND_TYPES_FOR_OBJECT,
        schema::REF => ATTRIBUTES_AND_TYPES_FOR_REF,
        schema::STRING => ATTRIBUTES_AND_TYPES_FOR_STRING,
        _ => &[],
    }
}

/// `ValidateAttributesAndTypes`: `dict` may only contain the attributes of
/// `type_string`, with the expected types. `options` can ignore unknown ones.
fn validate_attributes_and_types(
    dict: &Dict,
    type_string: &str,
    options: i32,
) -> Result<(), String> {
    let table = attributes_for_type(type_string);
    for (key, value) in dict {
        match map_schema_key_to_value_type(key, table) {
            Some(expected_type) => {
                if !check_type(value, expected_type) {
                    return Err(format!("Invalid type for attribute '{key}'"));
                }
            }
            None => {
                if !ignore_unknown_attributes(options) {
                    return Err(format!("Unknown attribute '{key}'"));
                }
            }
        }
    }
    Ok(())
}

/// `ValidateEnum`: `enum_list` is a non-empty list of items of `type_string`.
fn validate_enum(enum_list: &Value, type_string: &str) -> Result<(), String> {
    let Some(items) = enum_list.as_list().filter(|items| !items.is_empty()) else {
        return Err("Attribute 'enum' must be a non-empty list.".to_string());
    };
    let expected_item_type = schema_type_to_value_type(type_string).unwrap_or(ValueType::None);
    if items
        .iter()
        .any(|item| ValueType::of(item) != expected_item_type)
    {
        return Err(format!(
            "Attribute 'enum' for type '{type_string}' contains items with invalid types"
        ));
    }
    Ok(())
}

/// `ValidateProperties`: each value in `properties` is a valid schema.
fn validate_properties(properties: &Dict, options: i32) -> Result<(), String> {
    for (name, value) in properties {
        let Some(sub_schema) = value.as_dict() else {
            return Err(format!("Schema for property '{name}' must be a dict."));
        };
        is_valid_schema(sub_schema, options)?;
    }
    Ok(())
}

/// `IsFieldTypeObject`: `field` is a dictionary.
fn is_field_type_object(field: &Value, field_name: &str) -> Result<(), String> {
    if field.as_dict().is_none() {
        return Err(format!("Field '{field_name}' must be an object."));
    }
    Ok(())
}

/// `IsValidSchema`: checks that `dict` is a valid JSON schema. Values for
/// `"minimum"` and `"maximum"` can be int or double. Referenced IDs are not
/// checked for existence, and IDs are not checked for duplicates. The
/// `"pattern"` attribute and the keys of `"patternProperties"` are not checked
/// for valid regular expression syntax.
fn is_valid_schema(dict: &Dict, options: i32) -> Result<(), String> {
    // Validate '$ref'.
    if dict.contains_key(schema::REF) {
        return validate_attributes_and_types(dict, schema::REF, options);
    }

    // Validate 'type'.
    if !dict.contains_key(schema::TYPE) {
        return Err("Each schema must have a 'type' or '$ref'.".to_string());
    }
    let Some(type_string) = find_string(dict, schema::TYPE) else {
        return Err("Attribute 'type' must be a string.".to_string());
    };
    if !is_valid_type(type_string) {
        return Err(format!("Unknown type '{type_string}'."));
    }

    // Validate attributes and expected types.
    validate_attributes_and_types(dict, type_string, options)?;

    // Validate 'enum' attribute.
    if type_string == schema::STRING || type_string == schema::INTEGER {
        if let Some(enum_list) = dict.get(schema::ENUM) {
            validate_enum(enum_list, type_string)?;
        }
    }

    if type_string == schema::INTEGER {
        // Validate 'minimum' > 'maximum'.
        if let (Some(minimum), Some(maximum)) = (
            find_double(dict, schema::MINIMUM),
            find_double(dict, schema::MAXIMUM),
        ) {
            if minimum > maximum {
                return Err(format!(
                    "Invalid range specified [{minimum:.6};{maximum:.6}]."
                ));
            }
        }
    } else if type_string == schema::ARRAY {
        // Validate type 'array'.
        let Some(items) = find_dict(dict, schema::ITEMS) else {
            return Err(
                "Schema of type 'array' must have a schema in 'items' of type dictionary."
                    .to_string(),
            );
        };
        is_valid_schema(items, options)?;
    } else if type_string == schema::OBJECT {
        // Validate type 'object'.
        if let Some(properties) = dict.get(schema::PROPERTIES) {
            is_field_type_object(properties, schema::PROPERTIES)?;
            if let Some(properties) = properties.as_dict() {
                validate_properties(properties, options)?;
            }
        }

        if let Some(pattern_properties) = dict.get(schema::PATTERN_PROPERTIES) {
            is_field_type_object(pattern_properties, schema::PATTERN_PROPERTIES)?;
            if let Some(pattern_properties) = pattern_properties.as_dict() {
                validate_properties(pattern_properties, options)?;
            }
        }

        if let Some(additional_properties) = dict.get(schema::ADDITIONAL_PROPERTIES) {
            is_field_type_object(additional_properties, schema::ADDITIONAL_PROPERTIES)?;
            if let Some(additional_properties) = additional_properties.as_dict() {
                is_valid_schema(additional_properties, options)?;
            }
        }

        if let Some(required) = find_list(dict, schema::REQUIRED) {
            for item in required {
                let Some(property_name) = item.as_str() else {
                    return Err("Attribute 'required' may only contain strings.".to_string());
                };
                let known = find_dict(dict, schema::PROPERTIES)
                    .is_some_and(|properties| properties.contains_key(property_name));
                if !known {
                    return Err(format!(
                        "Attribute 'required' contains unknown property '{property_name}'."
                    ));
                }
            }
        }
    }

    Ok(())
}

/// `Dict::FindString`.
fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

/// `Dict::FindList`.
fn find_list<'a>(dict: &'a Dict, key: &str) -> Option<&'a List> {
    dict.get(key).and_then(Value::as_list)
}

/// `Dict::FindDict`.
fn find_dict<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    dict.get(key).and_then(Value::as_dict)
}

/// `Dict::FindBool`.
fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
    dict.get(key).and_then(Value::as_bool)
}

/// `Dict::FindInt`: only an int, not a double.
fn find_int(dict: &Dict, key: &str) -> Option<i32> {
    dict.get(key).and_then(Value::as_int)
}

/// `Dict::FindDouble`: an int or a double.
fn find_double(dict: &Dict, key: &str) -> Option<f64> {
    dict.get(key).and_then(Value::as_double)
}

/// Returns `value` as an index into a table, or `None` for `kInvalid`.
fn to_index(value: i16) -> Option<usize> {
    usize::try_from(value).ok()
}

/// Returns a count as an `int16_t` table index.
fn index16(value: usize) -> Result<i16, String> {
    i16::try_from(value).map_err(|_| format!("Can't have more than {} entries.", i16::MAX))
}

/// Returns a count as an `int` offset into an enumeration table.
fn index32(value: usize) -> Result<i32, String> {
    i32::try_from(value).map_err(|_| "Too many enumeration values.".to_string())
}

/// The error for an internal table that is inconsistent.
fn bug() -> String {
    CHROME_BUG.to_string()
}

/// `PropertiesNode` with the defaults of `{.additional = kInvalid}`.
fn empty_properties_node() -> PropertiesNode {
    PropertiesNode {
        begin: 0,
        end: 0,
        pattern_end: 0,
        required_begin: 0,
        required_end: 0,
        additional: INVALID,
        case_insensitive_lookup_begin: 0,
        case_insensitive_lookup_end: 0,
    }
}

/// The two halves of a `RestrictionNode`, as the C++ union overlays them. The
/// first is `offset_begin`, `max_value` or `pattern_index`; the second is
/// `offset_end`, `min_value` or `pattern_index_backup`.
fn restriction_slots(restriction: RestrictionNode) -> (i32, i32) {
    match restriction {
        RestrictionNode::Enumeration {
            offset_begin,
            offset_end,
        } => (offset_begin, offset_end),
        RestrictionNode::Ranged {
            max_value,
            min_value,
        } => (max_value, min_value),
        RestrictionNode::StringPattern {
            pattern_index,
            pattern_index_backup,
        } => (pattern_index, pattern_index_backup),
    }
}

/// `DetermineStorageSizes` counts. The C++ string pool is not counted: each
/// key is its own `String`.
#[derive(Default)]
struct StorageSizes {
    schema_nodes: usize,
    property_nodes: usize,
    properties_nodes: usize,
    restriction_nodes: usize,
    required_properties: usize,
    int_enums: usize,
    string_enums: usize,
    case_insensitive_lookup: usize,
}

/// `DetermineStorageSizes`: counts the nodes and table entries that `dict`
/// needs, so that [`InternalStorage::parse_schema`] can check its work.
fn determine_storage_sizes(dict: &Dict, sizes: &mut StorageSizes) {
    if find_string(dict, schema::REF).is_some() {
        // Schemas with a "$ref" attribute don't take additional storage.
        return;
    }

    let Some(value_type) = find_string(dict, schema::TYPE).and_then(schema_type_to_value_type)
    else {
        // This schema is invalid.
        return;
    };

    sizes.schema_nodes += 1;

    match value_type {
        ValueType::List => {
            if let Some(items) = find_dict(dict, schema::ITEMS) {
                determine_storage_sizes(items, sizes);
            }
        }
        ValueType::Dict => {
            sizes.properties_nodes += 1;

            if let Some(additional_properties) = find_dict(dict, schema::ADDITIONAL_PROPERTIES) {
                determine_storage_sizes(additional_properties, sizes);
            }

            if let Some(properties) = find_dict(dict, schema::PROPERTIES) {
                for property in properties.values() {
                    if let Some(property) = property.as_dict() {
                        determine_storage_sizes(property, sizes);
                    }
                    sizes.property_nodes += 1;
                    sizes.case_insensitive_lookup += 1;
                }
            }

            if let Some(pattern_properties) = find_dict(dict, schema::PATTERN_PROPERTIES) {
                for pattern_property in pattern_properties.values() {
                    if let Some(pattern_property) = pattern_property.as_dict() {
                        determine_storage_sizes(pattern_property, sizes);
                    }
                    sizes.property_nodes += 1;
                }
            }

            if let Some(required) = find_list(dict, schema::REQUIRED) {
                sizes.required_properties += required.len();
            }
        }
        _ => {
            if let Some(possible_values) = find_list(dict, schema::ENUM) {
                match value_type {
                    ValueType::Int => sizes.int_enums += possible_values.len(),
                    ValueType::String => sizes.string_enums += possible_values.len(),
                    _ => {}
                }
                sizes.restriction_nodes += 1;
            } else if value_type == ValueType::Int {
                if dict.contains_key(schema::MINIMUM) || dict.contains_key(schema::MAXIMUM) {
                    sizes.restriction_nodes += 1;
                }
            } else if value_type == ValueType::String && dict.contains_key(schema::PATTERN) {
                sizes.string_enums += 1;
                sizes.restriction_nodes += 1;
            }
        }
    }
}

/// `Schema::InternalStorage::SchemaData` as an owned table. Every node index is
/// an offset into one of these vectors, and `INVALID` is the absent index.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Tables {
    schema_nodes: Vec<SchemaNode>,
    property_nodes: Vec<PropertyEntry>,
    properties_nodes: Vec<PropertiesNode>,
    restriction_nodes: Vec<RestrictionNode>,
    required_properties: Vec<String>,
    int_enums: Vec<i32>,
    string_enums: Vec<String>,
    case_insensitive_lookup: Vec<i16>,
    validation_schema_root_index: i32,
}

/// `PropertyNode` with an owned key.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PropertyEntry {
    key: String,
    schema: i16,
}

/// Where a `$ref` gets its index once all the IDs are known.
#[derive(Clone, Copy, Debug)]
enum Target {
    /// `SchemaNode::extra` of the list node at this index.
    ListItems(usize),
    /// `PropertiesNode::additional` of this properties node.
    Additional(usize),
    /// `PropertyNode::schema` of this property.
    Property(usize),
}

/// `ReferencesAndIDs`.
#[derive(Default)]
struct ReferencesAndIds {
    /// Maps schema "id" attributes to the corresponding schema node index.
    id_map: BTreeMap<String, i16>,
    /// The references to assign once all the IDs are available.
    reference_list: Vec<(String, Target)>,
}

/// The result of parsing one schema: an index, or a `$ref` that is resolved
/// later.
enum Parsed {
    Index(i16),
    Reference(String),
}

/// `Schema::InternalStorage`: the internal data of a schema, shared by all the
/// [`Schema`]s that point into it.
pub struct InternalStorage {
    tables: Tables,
    regex_engine: Arc<dyn RegexEngine>,
    /// `regex_cache_`: each pattern is compiled once, and a failed compile is
    /// kept too.
    regex_cache: Mutex<BTreeMap<String, CompileResult>>,
}

/// The result of compiling one pattern.
type CompileResult = Result<Arc<dyn CompiledRegex>, String>;

impl InternalStorage {
    /// An empty storage, which the parser fills.
    fn new(regex_engine: Arc<dyn RegexEngine>) -> Self {
        Self {
            tables: Tables {
                schema_nodes: Vec::new(),
                property_nodes: Vec::new(),
                properties_nodes: Vec::new(),
                restriction_nodes: Vec::new(),
                required_properties: Vec::new(),
                int_enums: Vec::new(),
                string_enums: Vec::new(),
                case_insensitive_lookup: Vec::new(),
                validation_schema_root_index: -1,
            },
            regex_engine,
            regex_cache: Mutex::new(BTreeMap::new()),
        }
    }

    /// `InternalStorage::Wrap`. The tables are copied, since keys are owned.
    fn wrap(data: &SchemaData, regex_engine: Arc<dyn RegexEngine>) -> Self {
        let mut storage = Self::new(regex_engine);
        storage.tables = Tables {
            schema_nodes: data.schema_nodes.to_vec(),
            property_nodes: data
                .property_nodes
                .iter()
                .map(|property: &PropertyNode| PropertyEntry {
                    key: property.key.to_string(),
                    schema: property.schema,
                })
                .collect(),
            properties_nodes: data.properties_nodes.to_vec(),
            restriction_nodes: data.restriction_nodes.to_vec(),
            required_properties: data
                .required_properties
                .iter()
                .map(|name| name.to_string())
                .collect(),
            int_enums: data.int_enums.to_vec(),
            string_enums: data
                .string_enums
                .iter()
                .map(|name| name.to_string())
                .collect(),
            case_insensitive_lookup: data.case_insensitive_lookup.to_vec(),
            validation_schema_root_index: data.validation_schema_root_index,
        };
        storage
    }

    /// `ParseSchema`: parses the main schema `dict`.
    fn parse_schema(dict: &Dict, regex_engine: Arc<dyn RegexEngine>) -> Result<Self, String> {
        // Determine the expected sizes of the tables.
        let mut sizes = StorageSizes::default();
        determine_storage_sizes(dict, &mut sizes);

        let mut storage = Self::new(regex_engine);
        let mut references = ReferencesAndIds::default();

        let root_index = match storage.parse(dict, &mut references)? {
            Parsed::Index(index) => Some(index),
            Parsed::Reference(_) => None,
        };
        let Some(root_index) = root_index else {
            return Err("The main schema can't have a $ref".to_string());
        };

        // None of this should happen without having been detected before. If it
        // does, the tables do not describe the schema, so drop everything.
        let tables = &storage.tables;
        if root_index != 0
            || sizes.schema_nodes != tables.schema_nodes.len()
            || sizes.property_nodes != tables.property_nodes.len()
            || sizes.properties_nodes != tables.properties_nodes.len()
            || sizes.restriction_nodes != tables.restriction_nodes.len()
            || sizes.required_properties != tables.required_properties.len()
            || sizes.int_enums != tables.int_enums.len()
            || sizes.string_enums != tables.string_enums.len()
            || sizes.case_insensitive_lookup != tables.case_insensitive_lookup.len()
        {
            return Err(bug());
        }

        storage.resolve_references(&references)?;
        storage.find_sensitive_children();

        storage.tables.validation_schema_root_index = -1;
        Ok(storage)
    }

    /// `CompileRegex`: the compiled `pattern`, from the cache if it is there.
    fn compile_regex(&self, pattern: &str) -> Result<Arc<dyn CompiledRegex>, String> {
        let mut cache = self
            .regex_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = cache.get(pattern) {
            return entry.clone();
        }
        let entry = self.regex_engine.compile(pattern);
        cache.insert(pattern.to_string(), entry.clone());
        entry
    }

    /// `root_node`: the index of the root node, if there is one.
    fn root_node(&self) -> Option<usize> {
        (!self.tables.schema_nodes.is_empty()).then_some(0)
    }

    /// `validation_schema_root_node`: the index of the validation schema.
    fn validation_schema_root_node(&self) -> Option<usize> {
        let index = usize::try_from(self.tables.validation_schema_root_index).ok()?;
        (index < self.tables.schema_nodes.len()).then_some(index)
    }

    /// `schema`: the schema node at `index`.
    fn schema_node(&self, index: usize) -> Option<SchemaNode> {
        self.tables.schema_nodes.get(index).copied()
    }

    /// The properties node of schema node `node`.
    fn properties_of_node(&self, node: usize) -> Option<PropertiesNode> {
        let extra = self.schema_node(node)?.extra;
        self.properties_node(extra)
    }

    /// `properties`: the properties node at `index`.
    fn properties_node(&self, index: i16) -> Option<PropertiesNode> {
        let index = to_index(index)?;
        self.tables.properties_nodes.get(index).copied()
    }

    /// `property`: the property at `index`, as a key and a schema.
    fn property_key_at(&self, index: usize) -> &str {
        self.tables
            .property_nodes
            .get(index)
            .map_or("", |property| property.key.as_str())
    }

    /// The key of the property at `index`, or `""` if there is none.
    fn property_key(&self, index: i16) -> &str {
        to_index(index).map_or("", |index| self.property_key_at(index))
    }

    /// The properties with indices in `[begin, end)`.
    fn property_range(&self, begin: i16, end: i16) -> Option<&[PropertyEntry]> {
        let begin = to_index(begin)?;
        let end = to_index(end)?;
        self.tables.property_nodes.get(begin..end)
    }

    /// `restriction`: the restriction at `index`.
    fn restriction(&self, index: i16) -> Option<RestrictionNode> {
        let index = to_index(index)?;
        self.tables.restriction_nodes.get(index).copied()
    }

    /// `required_property` for the names in `[begin, end)`.
    fn required_properties_range(&self, begin: i16, end: i16) -> Option<&[String]> {
        let begin = to_index(begin)?;
        let end = to_index(end)?;
        self.tables.required_properties.get(begin..end)
    }

    /// `int_enums`: the integer enumeration values in `[begin, end)`.
    fn int_enum_range(&self, begin: i32, end: i32) -> &[i32] {
        let range = usize::try_from(begin)
            .ok()
            .zip(usize::try_from(end).ok())
            .and_then(|(begin, end)| self.tables.int_enums.get(begin..end));
        range.unwrap_or(&[])
    }

    /// `string_enums`: the string enumeration values in `[begin, end)`.
    fn string_enum_range(&self, begin: i32, end: i32) -> &[String] {
        let range = usize::try_from(begin)
            .ok()
            .zip(usize::try_from(end).ok())
            .and_then(|(begin, end)| self.tables.string_enums.get(begin..end));
        range.unwrap_or(&[])
    }

    /// `string_enums`: the string enumeration value at `index`.
    fn string_enum(&self, index: i32) -> Option<&str> {
        let index = usize::try_from(index).ok()?;
        self.tables.string_enums.get(index).map(String::as_str)
    }

    /// `case_insensitive_lookup`: `count` indices from `begin`.
    fn case_insensitive_lookup(&self, begin: i16, count: usize) -> Option<&[i16]> {
        let start = to_index(begin)?;
        let end = start.checked_add(count)?;
        self.tables.case_insensitive_lookup.get(start..end)
    }

    /// Parses the schema `dict`. A `$ref` is returned as
    /// [`Parsed::Reference`], to be resolved later.
    fn parse(&mut self, dict: &Dict, references: &mut ReferencesAndIds) -> Result<Parsed, String> {
        if let Some(reference) = find_string(dict, schema::REF) {
            if find_string(dict, schema::ID).is_some() {
                return Err("Schemas with a $ref can't have an id".to_string());
            }
            return Ok(Parsed::Reference(reference.to_string()));
        }

        let Some(type_string) = find_string(dict, schema::TYPE) else {
            return Err("The schema type must be declared.".to_string());
        };

        let Some(value_type) = schema_type_to_value_type(type_string) else {
            return Err(format!("Type not supported: {type_string}"));
        };

        let index = self.tables.schema_nodes.len();
        if index > usize::try_from(i16::MAX).unwrap_or(0) {
            return Err(format!("Can't have more than {} schema nodes.", i16::MAX));
        }
        let index16_value = index16(index)?;
        self.tables.schema_nodes.push(SchemaNode {
            value_type,
            extra: INVALID,
            is_sensitive_value: find_bool(dict, schema::SENSITIVE_VALUE).unwrap_or(false),
            has_sensitive_children: false,
        });

        match value_type {
            ValueType::Dict => self.parse_dictionary(dict, index, references)?,
            ValueType::List => self.parse_list(dict, index, references)?,
            _ if dict.contains_key(schema::ENUM) => {
                self.parse_enum(dict, value_type, index)?;
            }
            _ if dict.contains_key(schema::PATTERN) => {
                if value_type != ValueType::String {
                    return Err("Only strings can have a pattern".to_string());
                }
                self.parse_string_pattern(dict, index)?;
            }
            _ if dict.contains_key(schema::MINIMUM) || dict.contains_key(schema::MAXIMUM) => {
                if value_type != ValueType::Int {
                    return Err("Only integers can have minimum and maximum".to_string());
                }
                self.parse_ranged_int(dict, index)?;
            }
            _ => {}
        }

        if let Some(id) = find_string(dict, schema::ID) {
            if references.id_map.contains_key(id) {
                return Err(format!("Duplicated id: {id}"));
            }
            references.id_map.insert(id.to_string(), index16_value);
        }

        Ok(Parsed::Index(index16_value))
    }

    fn set_node_extra(&mut self, node: usize, value: i16) -> Result<(), String> {
        self.tables
            .schema_nodes
            .get_mut(node)
            .ok_or_else(bug)?
            .extra = value;
        Ok(())
    }

    fn props_mut(&mut self, index: usize) -> Result<&mut PropertiesNode, String> {
        self.tables.properties_nodes.get_mut(index).ok_or_else(bug)
    }

    fn set_property(&mut self, index: usize, key: &str, schema: Option<i16>) -> Result<(), String> {
        let property = self.tables.property_nodes.get_mut(index).ok_or_else(bug)?;
        property.key = key.to_string();
        if let Some(schema) = schema {
            property.schema = schema;
        }
        Ok(())
    }

    /// Sets the index that a `$ref` target refers to.
    fn set_target(&mut self, target: Target, value: i16) -> Result<(), String> {
        match target {
            Target::ListItems(node) => self.set_node_extra(node, value),
            Target::Additional(properties) => {
                self.props_mut(properties)?.additional = value;
                Ok(())
            }
            Target::Property(property) => {
                let property = self
                    .tables
                    .property_nodes
                    .get_mut(property)
                    .ok_or_else(bug)?;
                property.schema = value;
                Ok(())
            }
        }
    }

    /// `ParseDictionary`: the properties and pattern properties of the node
    /// `node`, which is a dictionary.
    fn parse_dictionary(
        &mut self,
        dict: &Dict,
        node: usize,
        references: &mut ReferencesAndIds,
    ) -> Result<(), String> {
        let extra = self.tables.properties_nodes.len();
        self.tables.properties_nodes.push(empty_properties_node());
        self.set_node_extra(node, index16(extra)?)?;

        if let Some(additional_properties) = find_dict(dict, schema::ADDITIONAL_PROPERTIES) {
            match self.parse(additional_properties, references)? {
                Parsed::Index(index) => self.props_mut(extra)?.additional = index,
                Parsed::Reference(name) => {
                    references
                        .reference_list
                        .push((name, Target::Additional(extra)));
                }
            }
        }

        let properties = find_dict(dict, schema::PROPERTIES);
        let pattern_properties = find_dict(dict, schema::PATTERN_PROPERTIES);

        // This and below reserves nodes for all of the properties, and makes sure
        // they are contiguous. Recursive calls to parse() append after them.
        let begin = self.tables.property_nodes.len();
        self.props_mut(extra)?.begin = index16(begin)?;
        if let Some(properties) = properties {
            self.reserve_properties(properties.len())?;
        }

        let end = self.tables.property_nodes.len();
        self.props_mut(extra)?.end = index16(end)?;
        if let Some(pattern_properties) = pattern_properties {
            self.reserve_properties(pattern_properties.len())?;
        }

        let pattern_end = self.tables.property_nodes.len();
        self.props_mut(extra)?.pattern_end = index16(pattern_end)?;

        if let Some(properties) = properties {
            let mut index = begin;
            for (name, property) in properties {
                self.set_property(index, name, None)?;
                let Some(property) = property.as_dict() else {
                    return Err(String::new());
                };
                match self.parse(property, references)? {
                    Parsed::Index(schema_index) => {
                        self.set_property(index, name, Some(schema_index))?;
                    }
                    Parsed::Reference(reference) => {
                        references
                            .reference_list
                            .push((reference, Target::Property(index)));
                    }
                }
                index += 1;
            }
            if index - begin != properties.len() {
                return Err(bug());
            }
        }

        if let Some(pattern_properties) = pattern_properties {
            let mut index = end;
            for (pattern, property) in pattern_properties {
                self.compile_regex(pattern)
                    .map_err(|error| format!("/{pattern}/ is a invalid regex: {error}"))?;
                self.set_property(index, pattern, None)?;
                let Some(property) = property.as_dict() else {
                    return Err(String::new());
                };
                match self.parse(property, references)? {
                    Parsed::Index(schema_index) => {
                        self.set_property(index, pattern, Some(schema_index))?;
                    }
                    Parsed::Reference(reference) => {
                        references
                            .reference_list
                            .push((reference, Target::Property(index)));
                    }
                }
                index += 1;
            }
            if index - end != pattern_properties.len() {
                return Err(bug());
            }
        }

        let required_begin = self.tables.required_properties.len();
        self.props_mut(extra)?.required_begin = index16(required_begin)?;
        if let Some(required) = find_list(dict, schema::REQUIRED) {
            for value in required {
                let Some(name) = value.as_str() else {
                    return Err("Items in the 'required' property must be strings.".to_string());
                };
                self.tables.required_properties.push(name.to_string());
            }
        }
        let required_end = self.tables.required_properties.len();
        self.props_mut(extra)?.required_end = index16(required_end)?;

        self.build_case_insensitive_lookup(extra)?;

        let props = self.props_mut(extra)?;
        if props.begin == props.pattern_end {
            props.begin = INVALID;
            props.end = INVALID;
            props.pattern_end = INVALID;
            props.required_begin = INVALID;
            props.required_end = INVALID;
            props.case_insensitive_lookup_begin = INVALID;
            props.case_insensitive_lookup_end = INVALID;
        }

        Ok(())
    }

    /// Reserves `count` property entries, to be filled in by the caller.
    fn reserve_properties(&mut self, count: usize) -> Result<(), String> {
        let new_len = self.tables.property_nodes.len() + count;
        index16(new_len)?;
        self.tables
            .property_nodes
            .resize_with(new_len, || PropertyEntry {
                key: String::new(),
                schema: INVALID,
            });
        Ok(())
    }

    /// `BuildCaseInsensitiveLookup`: the property indices of `extra`, sorted by
    /// their keys without regard to ASCII case.
    fn build_case_insensitive_lookup(&mut self, extra: usize) -> Result<(), String> {
        let lookup_begin = index16(self.tables.case_insensitive_lookup.len())?;
        let props = *self.props_mut(extra)?;
        let prop_begin = to_index(props.begin).ok_or_else(bug)?;
        let prop_end = to_index(props.end).ok_or_else(bug)?;

        let mut indices: Vec<usize> = (prop_begin..prop_end).collect();
        indices.sort_by(|&a, &b| {
            compare_case_insensitive_ascii(self.property_key_at(a), self.property_key_at(b))
        });
        for index in indices {
            self.tables.case_insensitive_lookup.push(index16(index)?);
        }

        let lookup_end = index16(self.tables.case_insensitive_lookup.len())?;
        let props = self.props_mut(extra)?;
        props.case_insensitive_lookup_begin = lookup_begin;
        props.case_insensitive_lookup_end = lookup_end;
        Ok(())
    }

    /// `ParseList`: the items schema of the list node `node`.
    fn parse_list(
        &mut self,
        dict: &Dict,
        node: usize,
        references: &mut ReferencesAndIds,
    ) -> Result<(), String> {
        let Some(items) = find_dict(dict, schema::ITEMS) else {
            return Err("Arrays must declare a single schema for their items.".to_string());
        };
        match self.parse(items, references)? {
            Parsed::Index(index) => self.set_node_extra(node, index),
            Parsed::Reference(name) => {
                references
                    .reference_list
                    .push((name, Target::ListItems(node)));
                Ok(())
            }
        }
    }

    /// `ParseEnum`: the enumeration of the node `node`, of integers or strings.
    fn parse_enum(
        &mut self,
        dict: &Dict,
        value_type: ValueType,
        node: usize,
    ) -> Result<(), String> {
        let Some(possible_values) = find_list(dict, schema::ENUM) else {
            return Err("Enum attribute must be a list value".to_string());
        };
        if possible_values.is_empty() {
            return Err("Enum attribute must be non-empty".to_string());
        }
        let (offset_begin, offset_end) = match value_type {
            ValueType::Int => {
                let offset_begin = index32(self.tables.int_enums.len())?;
                for possible_value in possible_values {
                    let Some(value) = possible_value.as_int() else {
                        return Err("Invalid enumeration member type".to_string());
                    };
                    self.tables.int_enums.push(value);
                }
                (offset_begin, index32(self.tables.int_enums.len())?)
            }
            ValueType::String => {
                let offset_begin = index32(self.tables.string_enums.len())?;
                for possible_value in possible_values {
                    let Some(value) = possible_value.as_str() else {
                        return Err("Invalid enumeration member type".to_string());
                    };
                    self.tables.string_enums.push(value.to_string());
                }
                (offset_begin, index32(self.tables.string_enums.len())?)
            }
            _ => {
                return Err("Enumeration is only supported for integer and string.".to_string());
            }
        };
        let restriction = index16(self.tables.restriction_nodes.len())?;
        self.set_node_extra(node, restriction)?;
        self.tables
            .restriction_nodes
            .push(RestrictionNode::Enumeration {
                offset_begin,
                offset_end,
            });
        Ok(())
    }

    /// `ParseRangedInt`: the minimum and maximum of the integer node `node`.
    fn parse_ranged_int(&mut self, dict: &Dict, node: usize) -> Result<(), String> {
        let min_value = find_int(dict, schema::MINIMUM).unwrap_or(i32::MIN);
        let max_value = find_int(dict, schema::MAXIMUM).unwrap_or(i32::MAX);
        if min_value > max_value {
            return Err("Invalid range restriction for int type.".to_string());
        }
        let restriction = index16(self.tables.restriction_nodes.len())?;
        self.set_node_extra(node, restriction)?;
        self.tables.restriction_nodes.push(RestrictionNode::Ranged {
            max_value,
            min_value,
        });
        Ok(())
    }

    /// `ParseStringPattern`: the pattern of the string node `node`.
    fn parse_string_pattern(&mut self, dict: &Dict, node: usize) -> Result<(), String> {
        let Some(pattern) = find_string(dict, schema::PATTERN) else {
            return Err("Schema pattern must be a string.".to_string());
        };
        self.compile_regex(pattern)
            .map_err(|error| format!("/{pattern}/ is invalid regex: {error}"))?;
        let index = index32(self.tables.string_enums.len())?;
        self.tables.string_enums.push(pattern.to_string());
        let restriction = index16(self.tables.restriction_nodes.len())?;
        self.set_node_extra(node, restriction)?;
        self.tables
            .restriction_nodes
            .push(RestrictionNode::StringPattern {
                pattern_index: index,
                pattern_index_backup: index,
            });
        Ok(())
    }

    /// `ResolveReferences`: assigns the IDs to the pending references.
    fn resolve_references(&mut self, references: &ReferencesAndIds) -> Result<(), String> {
        for (name, target) in &references.reference_list {
            let Some(index) = references.id_map.get(name) else {
                return Err(format!("Invalid $ref: {name}"));
            };
            self.set_target(*target, *index)?;
        }
        Ok(())
    }

    /// `FindSensitiveChildren`: sets `has_sensitive_children` on every node.
    fn find_sensitive_children(&mut self) {
        if self.tables.schema_nodes.is_empty() {
            return;
        }
        let mut handled = BTreeSet::new();
        self.find_sensitive_children_recursive(0, &mut handled);
    }

    /// `FindSensitiveChildrenRecursive`: whether the node at `index` has
    /// sensitive children, or is a sensitive value itself.
    fn find_sensitive_children_recursive(
        &mut self,
        index: usize,
        handled: &mut BTreeSet<usize>,
    ) -> bool {
        let Some(node) = self.schema_node(index) else {
            return false;
        };
        if handled.contains(&index) {
            return node.has_sensitive_children || node.is_sensitive_value;
        }

        handled.insert(index);
        let mut has_sensitive_children = false;
        if node.value_type == ValueType::Dict {
            if let Some(properties_node) = self.properties_node(node.extra) {
                // Iterate through properties and patternProperties.
                let begin = to_index(properties_node.begin).unwrap_or(0);
                let pattern_end = to_index(properties_node.pattern_end).unwrap_or(0);
                for i in begin..pattern_end {
                    if let Some(sub_index) = self.tables.property_nodes.get(i).map(|p| p.schema) {
                        has_sensitive_children |=
                            self.find_sensitive_children_at(sub_index, handled);
                    }
                }
                if properties_node.additional != INVALID {
                    has_sensitive_children |=
                        self.find_sensitive_children_at(properties_node.additional, handled);
                }
            }
        } else if node.value_type == ValueType::List {
            has_sensitive_children |= self.find_sensitive_children_at(node.extra, handled);
        }
        if let Some(slot) = self.tables.schema_nodes.get_mut(index) {
            slot.has_sensitive_children = has_sensitive_children;
        }

        has_sensitive_children || node.is_sensitive_value
    }

    fn find_sensitive_children_at(&mut self, index: i16, handled: &mut BTreeSet<usize>) -> bool {
        match to_index(index) {
            Some(index) => self.find_sensitive_children_recursive(index, handled),
            None => false,
        }
    }
}

/// `Schema::Iterator`: walks the known properties of a dictionary schema, in
/// key order. Create one with [`Schema::get_properties_iterator`].
#[derive(Clone)]
pub struct PropertiesIterator {
    storage: Option<Arc<InternalStorage>>,
    next: usize,
    end: usize,
}

impl PropertiesIterator {
    /// `Iterator(storage, node)`: an empty iterator when the node has no known
    /// properties.
    fn new(storage: &Arc<InternalStorage>, node: Option<PropertiesNode>) -> Self {
        let range = node
            .filter(|node| node.begin != INVALID && node.end != INVALID)
            .and_then(|node| Some((to_index(node.begin)?, to_index(node.end)?)))
            .filter(|(begin, end)| begin <= end);
        match range {
            Some((next, end)) => Self {
                storage: Some(Arc::clone(storage)),
                next,
                end,
            },
            None => Self {
                storage: None,
                next: 0,
                end: 0,
            },
        }
    }

    /// `IsAtEnd`.
    pub fn is_at_end(&self) -> bool {
        self.next == self.end
    }

    /// `Advance`. It does nothing at the end, where C++ is undefined.
    pub fn advance(&mut self) {
        if !self.is_at_end() {
            self.next += 1;
        }
    }

    /// `key`: the name of the current property. It is `""` at the end, where
    /// C++ is undefined.
    pub fn key(&self) -> &str {
        self.storage
            .as_ref()
            .map_or("", |storage| storage.property_key_at(self.next))
    }

    /// `schema`: the schema of the current property.
    pub fn schema(&self) -> Schema {
        let Some(storage) = &self.storage else {
            return Schema::default();
        };
        let index = storage
            .tables
            .property_nodes
            .get(self.next)
            .and_then(|property| to_index(property.schema));
        index.map_or_else(Schema::default, |index| Schema::from_node(storage, index))
    }
}

/// `Schema`: the type of a policy, with the checks that go with it.
///
/// A default schema is invalid. A valid schema shares its storage with the
/// schemas that come from it, so copying one is cheap.
#[derive(Clone, Default)]
pub struct Schema {
    storage: Option<Arc<InternalStorage>>,
    node: Option<usize>,
}

impl Schema {
    /// `Schema(storage, node)`: the schema of `node` in `storage`. It is
    /// invalid if the node is not there.
    fn from_node(storage: &Arc<InternalStorage>, node: usize) -> Self {
        if storage.schema_node(node).is_some() {
            Self {
                storage: Some(Arc::clone(storage)),
                node: Some(node),
            }
        } else {
            Self::default()
        }
    }

    /// The storage and node of a valid schema.
    fn parts(&self) -> Option<(&Arc<InternalStorage>, usize)> {
        match (&self.storage, self.node) {
            (Some(storage), Some(node)) => Some((storage, node)),
            _ => None,
        }
    }

    /// `CHECK(valid())`.
    ///
    /// # Panics
    ///
    /// Panics if the schema is not valid.
    fn checked(&self) -> (&Arc<InternalStorage>, usize) {
        match self.parts() {
            Some(parts) => parts,
            None => panic!("CHECK failed: the schema is valid"),
        }
    }

    /// `CHECK(valid())` and `CHECK_EQ(expected, type())`.
    ///
    /// # Panics
    ///
    /// Panics if the schema is not valid or does not have the type `expected`.
    fn checked_type(&self, expected: ValueType) -> (&Arc<InternalStorage>, usize) {
        let (storage, node) = self.checked();
        let actual = storage
            .schema_node(node)
            .map_or(ValueType::None, |node| node.value_type);
        assert_eq!(expected, actual, "CHECK_EQ failed: the schema type");
        (storage, node)
    }

    /// `Schema::Schema(storage, node)`... see `from_node`. The index of the
    /// schema at a `int16_t` offset, or an invalid schema.
    fn from_index(storage: &Arc<InternalStorage>, index: i16) -> Self {
        to_index(index).map_or_else(Self::default, |index| Self::from_node(storage, index))
    }

    /// `valid`: whether this schema is valid.
    pub fn valid(&self) -> bool {
        self.parts().is_some()
    }

    /// `type`: the type of the schema.
    ///
    /// # Panics
    ///
    /// Panics if the schema is not valid.
    pub fn value_type(&self) -> ValueType {
        let (storage, node) = self.checked();
        storage
            .schema_node(node)
            .map_or(ValueType::None, |node| node.value_type)
    }

    /// `Parse`: parses a JSON schema. The root must be an object. Patterns are
    /// compiled with `regex_engine`.
    pub fn parse(content: &str, regex_engine: Arc<dyn RegexEngine>) -> Result<Schema, String> {
        // Validate as a generic JSON schema, and ignore unknown attributes: they
        // may become used in a future version of the schema format.
        let dict =
            Schema::parse_to_dict_and_validate(content, SCHEMA_OPTIONS_IGNORE_UNKNOWN_ATTRIBUTES)?;

        // Validate the main type.
        if find_string(&dict, schema::TYPE) != Some(schema::OBJECT) {
            return Err(
                "The main schema must have a type attribute with \"object\" value.".to_string(),
            );
        }

        // Checks for invalid attributes at the top-level.
        if dict.contains_key(schema::ADDITIONAL_PROPERTIES)
            || dict.contains_key(schema::PATTERN_PROPERTIES)
        {
            return Err(
                "\"additionalProperties\" and \"patternProperties\" are not supported at the main schema."
                    .to_string(),
            );
        }

        let storage = Arc::new(InternalStorage::parse_schema(&dict, regex_engine)?);
        Ok(Schema::from_node(&storage, 0))
    }

    /// `ParseToDictAndValidate`: parses `schema` as JSON and checks that it is
    /// a valid schema. `validator_options` is a bitwise OR of the
    /// `SCHEMA_OPTIONS_*` constants. Patterns are not compiled.
    pub fn parse_to_dict_and_validate(
        schema: &str,
        validator_options: i32,
    ) -> Result<Dict, String> {
        let options = JsonOptions {
            trailing_commas: true,
            ..JsonOptions::CHROMIUM_EXTENSIONS
        };
        let json =
            Value::from_json_with(schema, options).ok_or_else(|| "Invalid JSON".to_string())?;
        let Value::Dict(dict) = json else {
            return Err("Schema must be a JSON object".to_string());
        };
        is_valid_schema(&dict, validator_options)?;
        Ok(dict)
    }

    /// `Wrap`: a schema over static tables. The tables are copied.
    pub fn wrap(data: &SchemaData, regex_engine: Arc<dyn RegexEngine>) -> Schema {
        let storage = Arc::new(InternalStorage::wrap(data, regex_engine));
        match storage.root_node() {
            Some(root) => Schema::from_node(&storage, root),
            None => Schema::default(),
        }
    }

    /// `Validate`: checks `value` against this schema. Errors that `strategy`
    /// allows are ignored. The error path and message are set where the error
    /// was found, if they are given.
    pub fn validate(
        &self,
        value: &Value,
        strategy: SchemaOnErrorStrategy,
        mut out_error_path: Option<&mut PolicyErrorPath>,
        mut out_error: Option<&mut String>,
    ) -> bool {
        let Some((storage, node_index)) = self.parts() else {
            schema_error_found(
                out_error_path.as_deref_mut(),
                out_error.as_deref_mut(),
                "The schema is invalid.",
            );
            return false;
        };
        let Some(node) = storage.schema_node(node_index) else {
            return false;
        };

        if ValueType::of(value) != node.value_type {
            // Allow the integer to double promotion. Range restriction on double
            // is not supported now.
            if matches!(value, Value::Int(_)) && node.value_type == ValueType::Double {
                return true;
            }

            schema_error_found(
                out_error_path.as_deref_mut(),
                out_error.as_deref_mut(),
                &format!(
                    "Policy type mismatch: expected: \"{}\", actual: \"{}\".",
                    type_name(node.value_type),
                    type_name(ValueType::of(value))
                ),
            );
            return false;
        }

        match value {
            Value::Dict(dict) => {
                for (key, sub_value) in dict {
                    let schema_list = self.get_matching_properties(key);
                    if schema_list.is_empty() {
                        // Unknown property was detected.
                        if !strategy_allow_unknown_without_warning(strategy) {
                            schema_error_found(
                                out_error_path.as_deref_mut(),
                                out_error.as_deref_mut(),
                                &format!("Unknown property: {key}"),
                            );
                        }
                        if !strategy_allow_unknown(strategy) {
                            return false;
                        }
                    } else {
                        for subschema in &schema_list {
                            let mut new_error = String::new();
                            let validation_result = subschema.validate(
                                sub_value,
                                strategy,
                                out_error_path.as_deref_mut(),
                                Some(&mut new_error),
                            );
                            if !new_error.is_empty() {
                                add_dict_key_prefix_to_path(key, out_error_path.as_deref_mut());
                                if let Some(error) = out_error.as_deref_mut() {
                                    *error = new_error;
                                }
                            }
                            if !validation_result {
                                // Invalid property was detected.
                                return false;
                            }
                        }
                    }
                }

                for required_property in self.get_required_properties() {
                    if dict.contains_key(&required_property) {
                        continue;
                    }
                    schema_error_found(
                        out_error_path.as_deref_mut(),
                        out_error.as_deref_mut(),
                        &format!("Missing or invalid required property: {required_property}"),
                    );
                    return false;
                }
            }
            Value::List(list) => {
                let items = self.get_items();
                for (index, list_item) in list.iter().enumerate() {
                    let mut new_error = String::new();
                    let validation_result = items.validate(
                        list_item,
                        strategy,
                        out_error_path.as_deref_mut(),
                        Some(&mut new_error),
                    );
                    if !new_error.is_empty() {
                        add_list_index_prefix_to_path(index, out_error_path.as_deref_mut());
                        if let Some(error) = out_error.as_deref_mut() {
                            *error = new_error;
                        }
                    }
                    if !validation_result && !strategy_allow_invalid_list_entry(strategy) {
                        // Invalid list item was detected.
                        return false;
                    }
                }
            }
            Value::Int(number) => {
                if node.extra != INVALID && !self.validate_integer_restriction(node.extra, *number)
                {
                    schema_error_found(
                        out_error_path.as_deref_mut(),
                        out_error.as_deref_mut(),
                        "Invalid value for integer",
                    );
                    return false;
                }
            }
            Value::String(text)
                if node.extra != INVALID
                    && !self.validate_string_restriction(node.extra, c_str(text)) =>
            {
                schema_error_found(out_error_path, out_error, "Invalid value for string");
                return false;
            }
            _ => {}
        }

        true
    }

    /// `Normalize`: like `validate`, but drops the values with errors instead of
    /// keeping them. `out_changed` is set if a value was dropped. The caller
    /// sets it to false before the call.
    pub fn normalize(
        &self,
        value: &mut Value,
        strategy: SchemaOnErrorStrategy,
        mut out_error_path: Option<&mut PolicyErrorPath>,
        mut out_error: Option<&mut String>,
        mut out_changed: Option<&mut bool>,
    ) -> bool {
        let Some((storage, node_index)) = self.parts() else {
            schema_error_found(
                out_error_path.as_deref_mut(),
                out_error.as_deref_mut(),
                "The schema is invalid.",
            );
            return false;
        };
        let Some(node) = storage.schema_node(node_index) else {
            return false;
        };

        if ValueType::of(value) != node.value_type {
            // Allow the integer to double promotion.
            if matches!(value, Value::Int(_)) && node.value_type == ValueType::Double {
                return true;
            }

            schema_error_found(
                out_error_path.as_deref_mut(),
                out_error.as_deref_mut(),
                &format!(
                    "Policy type mismatch: expected: \"{}\", actual: \"{}\".",
                    type_name(node.value_type),
                    type_name(ValueType::of(value))
                ),
            );
            return false;
        }

        match value {
            Value::Dict(dict) => {
                let mut drop_list = Vec::new(); // Contains the keys to drop.
                for (key, sub_value) in dict.iter_mut() {
                    let schema_list = self.get_matching_properties(key);
                    if schema_list.is_empty() {
                        // Unknown property was detected.
                        if !strategy_allow_unknown_without_warning(strategy) {
                            schema_error_found(
                                out_error_path.as_deref_mut(),
                                out_error.as_deref_mut(),
                                &format!("Unknown property: {key}"),
                            );
                        }
                        if !strategy_allow_unknown(strategy) {
                            return false;
                        }
                        if !strategy_allow_unknown_without_warning(strategy) {
                            drop_list.push(key.clone());
                        }
                    } else {
                        for subschema in &schema_list {
                            let mut new_error = String::new();
                            let normalization_result = subschema.normalize(
                                sub_value,
                                strategy,
                                out_error_path.as_deref_mut(),
                                Some(&mut new_error),
                                out_changed.as_deref_mut(),
                            );
                            if !new_error.is_empty() {
                                add_dict_key_prefix_to_path(key, out_error_path.as_deref_mut());
                                if let Some(error) = out_error.as_deref_mut() {
                                    *error = new_error;
                                }
                            }
                            if !normalization_result {
                                // Invalid property was detected.
                                return false;
                            }
                        }
                    }
                }

                for required_property in self.get_required_properties() {
                    if dict.contains_key(&required_property) {
                        continue;
                    }
                    schema_error_found(
                        out_error_path.as_deref_mut(),
                        out_error.as_deref_mut(),
                        &format!("Missing or invalid required property: {required_property}"),
                    );
                    return false;
                }

                if let Some(changed) = out_changed.as_deref_mut() {
                    if !drop_list.is_empty() {
                        *changed = true;
                    }
                }
                for drop_key in &drop_list {
                    dict.remove(drop_key);
                }
                true
            }
            Value::List(list) => {
                // Instead of removing invalid list items afterwards, valid items
                // are moved forward over them. The next free position is
                // |write_index|. At the end the list is cut to |write_index|.
                let items = self.get_items();
                let len = list.len();
                let mut write_index = 0;
                for index in 0..len {
                    let Some(list_item) = list.get_mut(index) else {
                        break;
                    };
                    let mut new_error = String::new();
                    let normalization_result = items.normalize(
                        list_item,
                        strategy,
                        out_error_path.as_deref_mut(),
                        Some(&mut new_error),
                        out_changed.as_deref_mut(),
                    );
                    if !new_error.is_empty() {
                        add_list_index_prefix_to_path(index, out_error_path.as_deref_mut());
                        if let Some(error) = out_error.as_deref_mut() {
                            *error = new_error;
                        }
                    }
                    if !normalization_result {
                        // Invalid list item was detected.
                        if !strategy_allow_invalid_list_entry(strategy) {
                            return false;
                        }
                    } else {
                        if write_index != index {
                            list.swap(write_index, index);
                        }
                        write_index += 1;
                    }
                }
                if let Some(changed) = out_changed {
                    if write_index < list.len() {
                        *changed = true;
                    }
                }
                list.truncate(write_index);
                true
            }
            _ => self.validate(value, strategy, out_error_path, out_error),
        }
    }

    /// `MaskSensitiveValues`: replaces the sensitive values in `value` with
    /// [`SENSITIVE_VALUE_MASK`]. The value may then not match the schema.
    pub fn mask_sensitive_values(&self, value: &mut Value) {
        if !self.valid() {
            return;
        }
        self.mask_sensitive_values_recursive(value);
    }

    /// `MaskSensitiveValuesRecursive`.
    fn mask_sensitive_values_recursive(&self, value: &mut Value) {
        if self.is_sensitive_value() {
            *value = Value::String(SENSITIVE_VALUE_MASK.to_string());
            return;
        }
        if !self.has_sensitive_children() {
            return;
        }
        if ValueType::of(value) != self.value_type() {
            return;
        }

        match value {
            Value::Dict(dict) => {
                for (key, sub_value) in dict.iter_mut() {
                    for schema_item in self.get_matching_properties(key) {
                        schema_item.mask_sensitive_values_recursive(sub_value);
                    }
                }
            }
            Value::List(list) => {
                let items = self.get_items();
                for list_elem in list.iter_mut() {
                    items.mask_sensitive_values_recursive(list_elem);
                }
            }
            _ => {}
        }
    }

    /// `GetPropertiesIterator`: an iterator over the known properties.
    ///
    /// # Panics
    ///
    /// Panics if the schema is not valid or is not a dictionary.
    pub fn get_properties_iterator(&self) -> PropertiesIterator {
        let (storage, node) = self.checked_type(ValueType::Dict);
        let properties = storage.properties_of_node(node);
        PropertiesIterator::new(storage, properties)
    }

    /// `GetKnownProperty`: the schema of the property named `key`, or an invalid
    /// schema.
    ///
    /// # Panics
    ///
    /// Panics if the schema is not valid or is not a dictionary.
    pub fn get_known_property(&self, key: &str) -> Schema {
        let (storage, node) = self.checked_type(ValueType::Dict);
        let Some(properties) = storage.properties_of_node(node) else {
            return Schema::default();
        };
        if properties.begin == INVALID || properties.end == INVALID {
            return Schema::default();
        }
        let Some(range) = storage.property_range(properties.begin, properties.end) else {
            return Schema::default();
        };
        let position = lower_bound(range, |property| property.key.as_str() < key);
        match range.get(position) {
            Some(property) if property.key.as_str() == key => {
                Schema::from_index(storage, property.schema)
            }
            _ => Schema::default(),
        }
    }

    /// `GetKnownPropertyKeyCaseInsensitive`: the name of the known property that
    /// matches `key` without regard to ASCII case.
    ///
    /// # Panics
    ///
    /// Panics if the schema is not valid or is not a dictionary.
    pub fn get_known_property_key_case_insensitive(&self, key: &str) -> Option<String> {
        let (storage, node) = self.checked_type(ValueType::Dict);
        if key.is_empty() {
            return None;
        }

        let properties = storage.properties_of_node(node)?;
        if properties.case_insensitive_lookup_begin == INVALID
            || properties.case_insensitive_lookup_end == INVALID
        {
            return None;
        }

        let count = i32::from(properties.case_insensitive_lookup_end)
            - i32::from(properties.case_insensitive_lookup_begin);
        let count = usize::try_from(count).ok().filter(|count| *count > 0)?;

        let lookup =
            storage.case_insensitive_lookup(properties.case_insensitive_lookup_begin, count)?;
        let position = lower_bound(lookup, |&index| {
            compare_case_insensitive_ascii(storage.property_key(index), key) == Ordering::Less
        });
        let index = *lookup.get(position)?;
        let property_key = storage.property_key(index);
        property_key
            .eq_ignore_ascii_case(key)
            .then(|| property_key.to_string())
    }

    /// `GetAdditionalProperties`: the schema of additional properties, or an
    /// invalid schema if they are not allowed.
    ///
    /// # Panics
    ///
    /// Panics if the schema is not valid or is not a dictionary.
    pub fn get_additional_properties(&self) -> Schema {
        let (storage, node) = self.checked_type(ValueType::Dict);
        let Some(properties) = storage.properties_of_node(node) else {
            return Schema::default();
        };
        if properties.additional == INVALID {
            return Schema::default();
        }
        Schema::from_index(storage, properties.additional)
    }

    /// `GetPatternProperties`: the schemas of the pattern properties that match
    /// `key`. May be empty.
    ///
    /// # Panics
    ///
    /// Panics if the schema is not valid or is not a dictionary.
    pub fn get_pattern_properties(&self, key: &str) -> SchemaList {
        let (storage, node) = self.checked_type(ValueType::Dict);
        let Some(properties) = storage.properties_of_node(node) else {
            return Vec::new();
        };
        if properties.end == INVALID || properties.pattern_end == INVALID {
            return Vec::new();
        }
        let Some(patterns) = storage.property_range(properties.end, properties.pattern_end) else {
            return Vec::new();
        };
        patterns
            .iter()
            .filter(|pattern| {
                // C++ converts the key from a C string, so it ends at a NUL.
                storage
                    .compile_regex(c_str(&pattern.key))
                    .is_ok_and(|regex| regex.partial_match(key))
            })
            .map(|pattern| Schema::from_index(storage, pattern.schema))
            .collect()
    }

    /// `GetRequiredProperties`: the names of the required properties. May be
    /// empty.
    ///
    /// # Panics
    ///
    /// Panics if the schema is not valid or is not a dictionary.
    pub fn get_required_properties(&self) -> Vec<String> {
        let (storage, node) = self.checked_type(ValueType::Dict);
        let Some(properties) = storage.properties_of_node(node) else {
            return Vec::new();
        };
        if properties.required_begin == INVALID || properties.required_end == INVALID {
            return Vec::new();
        }
        storage
            .required_properties_range(properties.required_begin, properties.required_end)
            .map(<[String]>::to_vec)
            .unwrap_or_default()
    }

    /// `GetProperty` (deprecated): the known property `key`, or the additional
    /// properties schema.
    ///
    /// # Panics
    ///
    /// Panics if the schema is not valid or is not a dictionary.
    pub fn get_property(&self, key: &str) -> Schema {
        let schema = self.get_known_property(key);
        if schema.valid() {
            return schema;
        }
        self.get_additional_properties()
    }

    /// `GetMatchingProperties`: all the schemas that `key` is validated against.
    /// May be empty.
    ///
    /// # Panics
    ///
    /// Panics if the schema is not valid or is not a dictionary.
    pub fn get_matching_properties(&self, key: &str) -> SchemaList {
        let mut schema_list = Vec::new();

        let known_property = self.get_known_property(key);
        if known_property.valid() {
            schema_list.push(known_property);
        }

        schema_list.extend(self.get_pattern_properties(key));

        if schema_list.is_empty() {
            let additional_property = self.get_additional_properties();
            if additional_property.valid() {
                schema_list.push(additional_property);
            }
        }

        schema_list
    }

    /// `GetItems`: the schema of the items of a list.
    ///
    /// # Panics
    ///
    /// Panics if the schema is not valid or is not a list.
    pub fn get_items(&self) -> Schema {
        let (storage, node) = self.checked_type(ValueType::List);
        let Some(extra) = storage.schema_node(node).map(|node| node.extra) else {
            return Schema::default();
        };
        if extra == INVALID {
            return Schema::default();
        }
        Schema::from_index(storage, extra)
    }

    /// `ValidateIntegerRestriction`: whether `value` passes the restriction at
    /// `index`, a range or an enumeration.
    fn validate_integer_restriction(&self, index: i16, value: i32) -> bool {
        let (storage, _) = self.checked();
        let Some(restriction) = storage.restriction(index) else {
            return false;
        };
        let (slot0, slot4) = restriction_slots(restriction);
        if slot4 <= slot0 {
            // The minimum is not above the maximum: a range.
            slot4 <= value && slot0 >= value
        } else {
            storage.int_enum_range(slot0, slot4).contains(&value)
        }
    }

    /// `ValidateStringRestriction`: whether `text` passes the restriction at
    /// `index`, an enumeration or a pattern.
    fn validate_string_restriction(&self, index: i16, text: &str) -> bool {
        let (storage, _) = self.checked();
        let Some(restriction) = storage.restriction(index) else {
            return false;
        };
        let (slot0, slot4) = restriction_slots(restriction);
        if slot0 < slot4 {
            storage
                .string_enum_range(slot0, slot4)
                .iter()
                .any(|possible| c_str(possible) == c_str(text))
        } else {
            debug_assert_eq!(slot0, slot4);
            let Some(pattern) = storage.string_enum(slot0) else {
                return false;
            };
            // C++ converts the pattern from a C string, so it ends at a NUL.
            storage
                .compile_regex(c_str(pattern))
                .is_ok_and(|regex| regex.partial_match(text))
        }
    }

    /// `GetValidationSchema`: the schema for validating embedded JSON, or an
    /// invalid schema if there is none.
    ///
    /// # Panics
    ///
    /// Panics if the schema is not valid.
    pub fn get_validation_schema(&self) -> Schema {
        let (storage, _) = self.checked();
        storage
            .validation_schema_root_node()
            .map_or_else(Schema::default, |index| Schema::from_node(storage, index))
    }

    /// `IsSensitiveValue`: whether the value of this schema is hidden in the UI.
    ///
    /// # Panics
    ///
    /// Panics if the schema is not valid.
    pub fn is_sensitive_value(&self) -> bool {
        let (storage, node) = self.checked();
        storage
            .schema_node(node)
            .is_some_and(|node| node.is_sensitive_value)
    }

    /// `HasSensitiveChildren`: whether a child element holds a sensitive value.
    ///
    /// # Panics
    ///
    /// Panics if the schema is not valid.
    pub fn has_sensitive_children(&self) -> bool {
        let (storage, node) = self.checked();
        storage
            .schema_node(node)
            .is_some_and(|node| node.has_sensitive_children)
    }
}

/// `SchemaList`: schemas, as `std::vector<Schema>`.
pub type SchemaList = Vec<Schema>;

/// The string that C++ passes to `strcmp` and to the regular expression: the
/// text up to the first NUL.
fn c_str(text: &str) -> &str {
    text.split_once('\0').map_or(text, |(head, _)| head)
}

/// `type_name` of `base::Value::GetTypeName`.
fn type_name(value_type: ValueType) -> &'static str {
    match value_type {
        ValueType::None => "null",
        ValueType::Bool => "boolean",
        ValueType::Int => "integer",
        ValueType::Double => "double",
        ValueType::String => "string",
        ValueType::Dict => "dictionary",
        ValueType::List => "list",
    }
}
