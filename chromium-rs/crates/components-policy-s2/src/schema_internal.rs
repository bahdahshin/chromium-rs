// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/schema_internal.h`: the compact
//! tables that describe a policy schema.
//!
//! The C++ `SchemaData` holds raw pointers and offsets into arrays that the
//! generated code defines. Here each array is a slice, so an offset is checked
//! against the slice length before it is used. `RestrictionNode` is a C++
//! union read by the schema type; here it is an enum, and the reader must
//! match the variant that the schema type implies.

use components_prefs_s1::ValueType;

/// `internal::SchemaNode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SchemaNode {
    /// The policy type (`base::Value::Type`).
    pub value_type: ValueType,
    /// For a dictionary, an offset into `SchemaData::properties_nodes`. For a
    /// list, an offset into `SchemaData::schema_nodes`. For an integer or
    /// string with a restriction, an offset into `SchemaData::restriction_nodes`.
    /// Otherwise -1, which is invalid.
    pub extra: i16,
    /// True if this value is sensitive and should be masked before displaying
    /// it to the user.
    pub is_sensitive_value: bool,
    /// True if any of its children has `is_sensitive_value`.
    pub has_sensitive_children: bool,
}

/// `internal::PropertyNode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PropertyNode {
    /// The entry key.
    pub key: &'static str,
    /// An offset into `SchemaData::schema_nodes`.
    pub schema: i16,
}

/// `internal::PropertiesNode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PropertiesNode {
    /// The first known property, an offset into `SchemaData::property_nodes`.
    pub begin: i16,
    /// The property right beyond the last known property.
    pub end: i16,
    /// The property right beyond the last known pattern property. `[end,
    /// pattern_end)` covers all pattern properties.
    pub pattern_end: i16,
    /// The first required property, an offset into
    /// `SchemaData::required_properties`.
    pub required_begin: i16,
    /// The property right beyond the last required property.
    pub required_end: i16,
    /// For a map that accepts other keys, an offset into
    /// `SchemaData::schema_nodes`. Otherwise -1.
    pub additional: i16,
    /// The first case-insensitively sorted property index, an offset into
    /// `SchemaData::case_insensitive_lookup`.
    pub case_insensitive_lookup_begin: i16,
    /// The property right beyond the last case-insensitively sorted index.
    pub case_insensitive_lookup_end: i16,
}

/// `internal::RestrictionNode`, the C++ union with one member per restriction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestrictionNode {
    /// `EnumerationRestriction`: offsets into `SchemaData::int_enums` or
    /// `SchemaData::string_enums`, with `offset_begin < offset_end`.
    Enumeration { offset_begin: i32, offset_end: i32 },
    /// `RangedRestriction`, for integers. `max_value >= min_value`.
    Ranged { max_value: i32, min_value: i32 },
    /// `StringPatternRestriction`, for strings. The two indexes are equal.
    /// `pattern_index` is an offset into `SchemaData::string_enums`.
    StringPattern {
        pattern_index: i32,
        pattern_index_backup: i32,
    },
}

/// `internal::SchemaData`: a whole schema as static tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SchemaData {
    pub schema_nodes: &'static [SchemaNode],
    pub property_nodes: &'static [PropertyNode],
    pub properties_nodes: &'static [PropertiesNode],
    pub restriction_nodes: &'static [RestrictionNode],
    pub required_properties: &'static [&'static str],
    pub int_enums: &'static [i32],
    pub string_enums: &'static [&'static str],
    pub case_insensitive_lookup: &'static [i16],
    pub validation_schema_root_index: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    static NODES: [SchemaNode; 1] = [SchemaNode {
        value_type: ValueType::Bool,
        extra: -1,
        is_sensitive_value: false,
        has_sensitive_children: false,
    }];

    #[test]
    fn schema_data_holds_static_tables() {
        let data = SchemaData {
            schema_nodes: &NODES,
            property_nodes: &[],
            properties_nodes: &[],
            restriction_nodes: &[],
            required_properties: &[],
            int_enums: &[],
            string_enums: &[],
            case_insensitive_lookup: &[],
            validation_schema_root_index: 0,
        };
        assert_eq!(
            data.schema_nodes.first().map(|n| n.value_type),
            Some(ValueType::Bool)
        );
        assert_eq!(data.schema_nodes.get(1), None);
    }
}
