// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/public/cpp/tool_validation.h` and `.cc`.
//!
//! The C++ `base::expected<void, std::string>` is `Result<(), String>`, and
//! `RETURN_IF_ERROR` is `?`. Keys and string values are Rust strings, so the
//! byte limits count UTF-8 bytes, and the NUL checks look for `'\0'`.

use std::collections::BTreeSet;

use chromium_base::value::{Dict, List, Value};

/// `kMaxToolCount`.
pub const MAX_TOOL_COUNT: usize = 128;
/// `kMaxToolNameLength`.
pub const MAX_TOOL_NAME_LENGTH: usize = 64;
/// `kMaxToolDescriptionLength`.
pub const MAX_TOOL_DESCRIPTION_LENGTH: usize = 1024;
/// `kMaxToolPropertyNameLength`.
pub const MAX_TOOL_PROPERTY_NAME_LENGTH: usize = 64;
/// `kMaxToolSchemaDepth`: maximum raw JSON nesting depth measured from the root
/// `input_schema` (= 0).
pub const MAX_TOOL_SCHEMA_DEPTH: usize = 10;
/// `kMaxToolSchemaPropertiesPerObject`: maximum number of entries per
/// `properties` object (and per `required` array).
pub const MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT: usize = 100;
/// `kMaxToolSchemaTotalProperties`: per-session accumulated property budget
/// across all declared tools.
pub const MAX_TOOL_SCHEMA_TOTAL_PROPERTIES: usize = 512;
/// `kMaxToolSchemaEnumValues`: maximum number of entries per `enum` array.
pub const MAX_TOOL_SCHEMA_ENUM_VALUES: usize = 1000;
/// `kMaxToolSchemaEnumStringLength`: maximum UTF-8 byte length of a string entry
/// in an `enum` array.
pub const MAX_TOOL_SCHEMA_ENUM_STRING_LENGTH: usize = 256;
/// `kMaxToolSchemaStringLength`: maximum UTF-8 byte length of schema string
/// values and non-`properties` keys.
pub const MAX_TOOL_SCHEMA_STRING_LENGTH: usize = 1024;
/// `kMaxToolSchemaTotalStringBytes`: per-session accumulated UTF-8 byte budget
/// for all schema keys and string values across all declared tools.
pub const MAX_TOOL_SCHEMA_TOTAL_STRING_BYTES: usize = 64 * 1024;
/// `kMaxToolSchemaUnionBranches`: maximum number of branches for `oneOf`,
/// `one_of`, `anyOf`, and `any_of`.
pub const MAX_TOOL_SCHEMA_UNION_BRANCHES: usize = 16;
/// `kMaxToolSchemaTypeArrayLength`: maximum number of entries in a `type` array.
pub const MAX_TOOL_SCHEMA_TYPE_ARRAY_LENGTH: usize = 8;
/// `kMaxToolSchemaTotalNodes`: maximum number of JSON values visited per tool
/// schema, including the root.
pub const MAX_TOOL_SCHEMA_TOTAL_NODES: usize = 2048;

/// `base::expected<void, std::string>`.
pub type ValidationResult = Result<(), String>;

fn contains_nul(value: &str) -> bool {
    value.contains('\0')
}

/// Returns true if `value` has length in [1, `max_length`] and matches the
/// ASCII regex `^[a-zA-Z_][a-zA-Z0-9_.-]*$`.
fn is_valid_identifier(value: &str, max_length: usize) -> bool {
    let bytes = value.as_bytes();
    let Some((&first, rest)) = bytes.split_first() else {
        return false;
    };
    if bytes.len() > max_length {
        return false;
    }
    if !first.is_ascii_alphabetic() && first != b'_' {
        return false;
    }
    rest.iter().all(|&c| {
        c.is_ascii_alphabetic() || c.is_ascii_digit() || c == b'_' || c == b'.' || c == b'-'
    })
}

fn describe_invalid_identifier(label: &str, value: &str, max_length: usize) -> String {
    if value.is_empty() {
        return format!("{label} must not be empty.");
    }
    if value.len() > max_length {
        return format!("{label} exceeds maximum length of {max_length} bytes.");
    }
    format!("{label} must match ^[a-zA-Z_][a-zA-Z0-9_.-]*$.")
}

fn is_union_keyword(key: &str) -> bool {
    matches!(key, "oneOf" | "one_of" | "anyOf" | "any_of")
}

/// Validates a single tool's `input_schema` recursively, as the C++
/// `SchemaValidator`. The budgets of the other tools of the session are passed
/// in, and the amounts that this schema uses are read after it passes.
struct SchemaValidator {
    existing_total_properties: usize,
    existing_total_string_bytes: usize,
    tool_properties: usize,
    tool_string_bytes: usize,
    total_nodes: usize,
}

impl SchemaValidator {
    fn new(existing_total_properties: usize, existing_total_string_bytes: usize) -> Self {
        Self {
            existing_total_properties,
            existing_total_string_bytes,
            tool_properties: 0,
            tool_string_bytes: 0,
            total_nodes: 0,
        }
    }

    fn validate_schema_object(&mut self, dict: &Dict, depth: usize) -> ValidationResult {
        self.visit_node(depth)?;

        for (key, value) in dict {
            self.validate_generic_key(key)?;

            if key == "properties" {
                self.validate_properties_map(value, depth + 1)?;
            } else if key == "required" {
                self.validate_required_list(value, depth + 1)?;
            } else if key == "enum" {
                if let Some(enum_list) = value.as_list() {
                    self.validate_enum_list(enum_list, depth + 1)?;
                } else {
                    self.validate_generic_value(value, depth + 1)?;
                }
            } else if is_union_keyword(key) {
                if let Some(union_list) = value.as_list() {
                    self.validate_union_list(key, union_list, depth + 1)?;
                } else {
                    self.validate_generic_value(value, depth + 1)?;
                }
            } else if key == "type" {
                if let Some(type_list) = value.as_list() {
                    if type_list.len() > MAX_TOOL_SCHEMA_TYPE_ARRAY_LENGTH {
                        return Err(format!(
                            "Tool input schema 'type' array exceeds maximum length of {}.",
                            MAX_TOOL_SCHEMA_TYPE_ARRAY_LENGTH
                        ));
                    }
                    self.validate_generic_list(type_list, depth + 1)?;
                } else {
                    self.validate_generic_value(value, depth + 1)?;
                }
            } else if key == "items" || key == "additionalProperties" {
                if let Some(sub_schema) = value.as_dict() {
                    self.validate_schema_object(sub_schema, depth + 1)?;
                } else {
                    self.validate_generic_value(value, depth + 1)?;
                }
            } else {
                self.validate_generic_value(value, depth + 1)?;
            }
        }

        Ok(())
    }

    fn consume_string_bytes(&mut self, bytes: usize) -> ValidationResult {
        let remaining = MAX_TOOL_SCHEMA_TOTAL_STRING_BYTES
            .saturating_sub(self.existing_total_string_bytes)
            .saturating_sub(self.tool_string_bytes);
        if bytes > remaining {
            return Err(format!(
                "Total tool input schema string bytes across session exceed maximum of {MAX_TOOL_SCHEMA_TOTAL_STRING_BYTES} bytes."
            ));
        }
        self.tool_string_bytes += bytes;
        Ok(())
    }

    fn validate_generic_key(&mut self, key: &str) -> ValidationResult {
        if key.len() > MAX_TOOL_SCHEMA_STRING_LENGTH {
            return Err(format!(
                "Tool input schema key exceeds maximum length of {MAX_TOOL_SCHEMA_STRING_LENGTH} bytes."
            ));
        }
        if contains_nul(key) {
            return Err("Tool input schema key must not contain NUL bytes.".to_owned());
        }
        self.consume_string_bytes(key.len())
    }

    fn visit_node(&mut self, depth: usize) -> ValidationResult {
        if depth > MAX_TOOL_SCHEMA_DEPTH {
            return Err(format!(
                "Tool input schema exceeds maximum nesting depth of {MAX_TOOL_SCHEMA_DEPTH}."
            ));
        }
        if self.total_nodes >= MAX_TOOL_SCHEMA_TOTAL_NODES {
            return Err(format!(
                "Tool input schema exceeds maximum node count of {MAX_TOOL_SCHEMA_TOTAL_NODES}."
            ));
        }
        self.total_nodes += 1;
        Ok(())
    }

    fn validate_properties_map(&mut self, value: &Value, depth: usize) -> ValidationResult {
        self.visit_node(depth)?;

        let Some(props) = value.as_dict() else {
            return Err("Tool input schema 'properties' must be an object.".to_owned());
        };
        if props.len() > MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT {
            return Err(format!(
                "Tool input schema object exceeds maximum of {MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT} properties."
            ));
        }
        let remaining_budget = MAX_TOOL_SCHEMA_TOTAL_PROPERTIES
            .saturating_sub(self.existing_total_properties)
            .saturating_sub(self.tool_properties);
        if props.len() > remaining_budget {
            return Err(format!(
                "Total tool input schema properties across session exceed maximum of {MAX_TOOL_SCHEMA_TOTAL_PROPERTIES}."
            ));
        }
        self.tool_properties += props.len();

        for (prop_name, prop_schema) in props {
            if !is_valid_identifier(prop_name, MAX_TOOL_PROPERTY_NAME_LENGTH) {
                return Err(describe_invalid_identifier(
                    "Tool property name",
                    prop_name,
                    MAX_TOOL_PROPERTY_NAME_LENGTH,
                ));
            }
            self.consume_string_bytes(prop_name.len())?;
            if let Some(prop_dict) = prop_schema.as_dict() {
                self.validate_schema_object(prop_dict, depth + 1)?;
            } else {
                self.validate_generic_value(prop_schema, depth + 1)?;
            }
        }
        Ok(())
    }

    fn validate_required_list(&mut self, value: &Value, depth: usize) -> ValidationResult {
        self.visit_node(depth)?;

        let Some(required) = value.as_list() else {
            return Err("Tool input schema 'required' must be an array.".to_owned());
        };
        if required.len() > MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT {
            return Err(format!(
                "Tool input schema 'required' array exceeds maximum length of {MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT}."
            ));
        }
        for entry in required {
            self.visit_node(depth + 1)?;
            let Some(name) = entry.as_str() else {
                return Err("Tool input schema 'required' entries must be strings.".to_owned());
            };
            if !is_valid_identifier(name, MAX_TOOL_PROPERTY_NAME_LENGTH) {
                return Err(describe_invalid_identifier(
                    "Tool 'required' entry",
                    name,
                    MAX_TOOL_PROPERTY_NAME_LENGTH,
                ));
            }
            self.consume_string_bytes(name.len())?;
        }
        Ok(())
    }

    fn validate_enum_list(&mut self, enum_list: &List, depth: usize) -> ValidationResult {
        self.visit_node(depth)?;

        if enum_list.len() > MAX_TOOL_SCHEMA_ENUM_VALUES {
            return Err(format!(
                "Tool input schema 'enum' array exceeds maximum length of {MAX_TOOL_SCHEMA_ENUM_VALUES}."
            ));
        }
        for entry in enum_list {
            if let Some(text) = entry.as_str() {
                self.visit_node(depth + 1)?;
                if text.len() > MAX_TOOL_SCHEMA_ENUM_STRING_LENGTH {
                    return Err(format!(
                        "Tool input schema 'enum' string exceeds maximum length of {MAX_TOOL_SCHEMA_ENUM_STRING_LENGTH} bytes."
                    ));
                }
                if contains_nul(text) {
                    return Err(
                        "Tool input schema 'enum' string must not contain NUL bytes.".to_owned(),
                    );
                }
                self.consume_string_bytes(text.len())?;
            } else {
                self.validate_generic_value(entry, depth + 1)?;
            }
        }
        Ok(())
    }

    fn validate_union_list(
        &mut self,
        keyword: &str,
        union_list: &List,
        depth: usize,
    ) -> ValidationResult {
        self.visit_node(depth)?;

        if union_list.len() > MAX_TOOL_SCHEMA_UNION_BRANCHES {
            return Err(format!(
                "Tool input schema '{keyword}' exceeds maximum of {MAX_TOOL_SCHEMA_UNION_BRANCHES} branches."
            ));
        }
        for branch in union_list {
            if let Some(branch_dict) = branch.as_dict() {
                self.validate_schema_object(branch_dict, depth + 1)?;
            } else {
                self.validate_generic_value(branch, depth + 1)?;
            }
        }
        Ok(())
    }

    fn validate_generic_value(&mut self, value: &Value, depth: usize) -> ValidationResult {
        if let Some(dict) = value.as_dict() {
            return self.validate_generic_dict(dict, depth);
        }
        if let Some(list) = value.as_list() {
            return self.validate_generic_list(list, depth);
        }
        self.visit_node(depth)?;
        if let Some(text) = value.as_str() {
            if text.len() > MAX_TOOL_SCHEMA_STRING_LENGTH {
                return Err(format!(
                    "Tool input schema string exceeds maximum length of {MAX_TOOL_SCHEMA_STRING_LENGTH} bytes."
                ));
            }
            if contains_nul(text) {
                return Err("Tool input schema string must not contain NUL bytes.".to_owned());
            }
            self.consume_string_bytes(text.len())?;
        }
        Ok(())
    }

    fn validate_generic_dict(&mut self, dict: &Dict, depth: usize) -> ValidationResult {
        self.visit_node(depth)?;
        for (key, value) in dict {
            self.validate_generic_key(key)?;
            self.validate_generic_value(value, depth + 1)?;
        }
        Ok(())
    }

    fn validate_generic_list(&mut self, list: &List, depth: usize) -> ValidationResult {
        self.visit_node(depth)?;
        for entry in list {
            self.validate_generic_value(entry, depth + 1)?;
        }
        Ok(())
    }
}

/// `IsValidToolName`: non-empty, at most `kMaxToolNameLength` bytes, and only
/// ASCII characters that match `^[a-zA-Z_][a-zA-Z0-9_.-]*$`.
pub fn is_valid_tool_name(name: &str) -> bool {
    is_valid_identifier(name, MAX_TOOL_NAME_LENGTH)
}

/// `ToolDeclarationValidator`: validates a session's tool declarations against
/// structural, identifier, uniqueness and resource-budget limits.
#[derive(Clone, Debug, Default)]
pub struct ToolDeclarationValidator {
    tool_count: usize,
    total_properties: usize,
    total_schema_string_bytes: usize,
    // The validator owns its names, so a caller may drop its buffer.
    seen_names: BTreeSet<String>,
}

impl ToolDeclarationValidator {
    /// `ToolDeclarationValidator()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Add`: validates a tool declaration and, on success, records its name,
    /// property count and schema string byte budget. Atomic on failure: the
    /// state is unchanged when an error is returned. The error describes the
    /// first violated limit.
    pub fn add(&mut self, name: &str, description: &str, input_schema: &Dict) -> ValidationResult {
        if self.tool_count >= MAX_TOOL_COUNT {
            return Err(format!("Tool count exceeds maximum of {MAX_TOOL_COUNT}."));
        }
        if !is_valid_tool_name(name) {
            return Err(describe_invalid_identifier(
                "Tool name",
                name,
                MAX_TOOL_NAME_LENGTH,
            ));
        }
        if self.seen_names.contains(name) {
            return Err(format!("Duplicate tool name: '{name}'."));
        }
        if description.len() > MAX_TOOL_DESCRIPTION_LENGTH {
            return Err(format!(
                "Tool description exceeds maximum length of {MAX_TOOL_DESCRIPTION_LENGTH} bytes."
            ));
        }
        if contains_nul(description) {
            return Err("Tool description must not contain NUL bytes.".to_owned());
        }

        let mut schema_validator =
            SchemaValidator::new(self.total_properties, self.total_schema_string_bytes);
        schema_validator.validate_schema_object(input_schema, 0)?;

        self.tool_count += 1;
        self.total_properties += schema_validator.tool_properties;
        self.total_schema_string_bytes += schema_validator.tool_string_bytes;
        self.seen_names.insert(name.to_owned());
        Ok(())
    }
}

#[cfg(test)]
#[path = "tool_validation_tests.rs"]
mod tests;
