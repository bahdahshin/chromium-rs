// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `schema_unittest.cc` for wrapped tables and for sensitive
//! values.

use super::*;
use components_policy_s2::schema_internal::{
    PropertiesNode, PropertyNode, RestrictionNode, SchemaData, SchemaNode,
};

/// A node without sensitive values.
const fn node(value_type: ValueType, extra: i16) -> SchemaNode {
    SchemaNode {
        value_type,
        extra,
        is_sensitive_value: false,
        has_sensitive_children: false,
    }
}

/// A property with its key and schema.
const fn property(key: &'static str, schema: i16) -> PropertyNode {
    PropertyNode { key, schema }
}

static SCHEMAS: [SchemaNode; 12] = [
    node(ValueType::Dict, 0),    //  0: root node
    node(ValueType::Bool, -1),   //  1
    node(ValueType::Int, -1),    //  2
    node(ValueType::Double, -1), //  3
    node(ValueType::String, -1), //  4
    node(ValueType::List, 4),    //  5: list of strings.
    node(ValueType::List, 5),    //  6: list of lists of strings.
    node(ValueType::Int, 0),     //  7: integer enumerations.
    node(ValueType::Int, 1),     //  8: ranged integers.
    node(ValueType::String, 2),  //  9: string enumerations.
    node(ValueType::String, 3),  // 10: string with pattern.
    node(ValueType::Dict, 1),    // 11: dictionary with required properties
];

static PROPERTY_NODES: [PropertyNode; 13] = [
    property("Boolean", 1),       //  0
    property("DictRequired", 11), //  1
    property("Integer", 2),       //  2
    property("List", 5),          //  3
    property("Number", 3),        //  4
    property("String", 4),        //  5
    property("IntEnum", 7),       //  6
    property("RangedInt", 8),     //  7
    property("StrEnum", 9),       //  8
    property("StrPat", 10),       //  9
    property("bar+$", 4),         // 10
    property("String", 4),        // 11
    property("Number", 3),        // 12
];

static PROPERTIES_NODES: [PropertiesNode; 2] = [
    // 0 to 10 (exclusive) are the known properties in PROPERTY_NODES, 10 is
    // patternProperties and 6 is the additionalProperties node.
    PropertiesNode {
        begin: 0,
        end: 10,
        pattern_end: 11,
        required_begin: 0,
        required_end: 0,
        additional: 6,
        case_insensitive_lookup_begin: 0,
        case_insensitive_lookup_end: 10,
    },
    // 11 to 13 (exclusive) are the known properties in PROPERTY_NODES. 0 to 1
    // (exclusive) are the required properties in REQUIRED. -1 indicates no
    // additionalProperties.
    PropertiesNode {
        begin: 11,
        end: 13,
        pattern_end: 13,
        required_begin: 0,
        required_end: 1,
        additional: -1,
        case_insensitive_lookup_begin: 10,
        case_insensitive_lookup_end: 12,
    },
];

static CASE_INSENSITIVE_LOOKUP: [i16; 12] = [0, 1, 6, 2, 3, 4, 7, 8, 5, 9, 12, 11];

static RESTRICTIONS: [RestrictionNode; 4] = [
    RestrictionNode::Enumeration {
        offset_begin: 0,
        offset_end: 3,
    }, // 0: [1, 2, 3]
    RestrictionNode::Ranged {
        max_value: 5,
        min_value: 1,
    }, // 1: minimum = 1, maximum = 5
    RestrictionNode::Enumeration {
        offset_begin: 0,
        offset_end: 3,
    }, // 2: ["one", "two", "three"]
    RestrictionNode::StringPattern {
        pattern_index: 3,
        pattern_index_backup: 3,
    }, // 3: pattern "foo+"
];

static REQUIRED: [&str; 1] = ["String"];

static INT_ENUMS: [i32; 3] = [1, 2, 3];

static STRING_ENUMS: [&str; 4] = [
    "one",   // 0
    "two",   // 1
    "three", // 2
    "foo+",  // 3
];

static DATA: SchemaData = SchemaData {
    schema_nodes: &SCHEMAS,
    property_nodes: &PROPERTY_NODES,
    properties_nodes: &PROPERTIES_NODES,
    restriction_nodes: &RESTRICTIONS,
    required_properties: &REQUIRED,
    int_enums: &INT_ENUMS,
    string_enums: &STRING_ENUMS,
    case_insensitive_lookup: &CASE_INSENSITIVE_LOOKUP,
    validation_schema_root_index: -1,
};

#[test]
fn wrap() {
    let schema = Schema::wrap(&DATA, engine());
    assert!(schema.valid());
    assert_eq!(ValueType::Dict, schema.value_type());
    // Wrapped schemas have no sensitive values.
    assert!(!schema.is_sensitive_value());

    let expected_properties = [
        ("Boolean", ValueType::Bool),
        ("DictRequired", ValueType::Dict),
        ("Integer", ValueType::Int),
        ("List", ValueType::List),
        ("Number", ValueType::Double),
        ("String", ValueType::String),
        ("IntEnum", ValueType::Int),
        ("RangedInt", ValueType::Int),
        ("StrEnum", ValueType::String),
        ("StrPat", ValueType::String),
    ];
    let mut it = schema.get_properties_iterator();
    for (expected_key, expected_type) in expected_properties {
        assert!(!it.is_at_end());
        assert_eq!(expected_key, it.key());
        let sub = it.schema();
        assert!(sub.valid());
        assert_eq!(expected_type, sub.value_type());
        if sub.value_type() == ValueType::List {
            let items = sub.get_items();
            assert!(items.valid());
            assert_eq!(ValueType::String, items.value_type());
        }
        it.advance();
    }
    assert!(it.is_at_end());

    let sub = schema.get_additional_properties();
    assert!(sub.valid());
    assert_eq!(ValueType::List, sub.value_type());
    let subsub = sub.get_items();
    assert!(subsub.valid());
    assert_eq!(ValueType::List, subsub.value_type());
    let subsubsub = subsub.get_items();
    assert!(subsubsub.valid());
    assert_eq!(ValueType::String, subsubsub.value_type());

    let schema_list = schema.get_pattern_properties("barr");
    assert_eq!(1, schema_list.len());
    let sub = &schema_list[0];
    assert!(sub.valid());
    assert_eq!(ValueType::String, sub.value_type());
    assert!(schema.get_pattern_properties("ba").is_empty());
    assert!(schema.get_pattern_properties("bar+$").is_empty());

    let dict = schema.get_known_property("DictRequired");
    assert!(dict.valid());
    assert_eq!(ValueType::Dict, dict.value_type());
    assert_eq!(vec!["String"], dict.get_required_properties());
}

#[test]
fn schema_node_sensitive_values() {
    let schema = parse(
        r#"{
    "type": "object",
    "properties": {
      "normal_boolean": {
        "type": "boolean"
      },
      "sensitive_boolean": {
        "type": "boolean",
        "sensitiveValue": true
      },
      "sensitive_string": {
        "type": "string",
        "sensitiveValue": true
      },
      "sensitive_object": {
        "type": "object",
        "additionalProperties": {
          "type": "boolean"
        },
        "sensitiveValue": true
      },
      "sensitive_array": {
        "type": "array",
        "items": {
          "type": "boolean"
        },
        "sensitiveValue": true
      },
      "sensitive_integer": {
        "type": "integer",
        "sensitiveValue": true
      },
      "sensitive_number": {
        "type": "number",
        "sensitiveValue": true
      }
    }
  }"#,
    );
    assert_eq!(ValueType::Dict, schema.value_type());
    assert!(!schema.is_sensitive_value());
    assert!(schema.has_sensitive_children());

    let normal_boolean = schema.get_known_property("normal_boolean");
    assert!(normal_boolean.valid());
    assert_eq!(ValueType::Bool, normal_boolean.value_type());
    assert!(!normal_boolean.is_sensitive_value());
    assert!(!normal_boolean.has_sensitive_children());

    let sensitive = [
        ("sensitive_boolean", ValueType::Bool),
        ("sensitive_string", ValueType::String),
        ("sensitive_object", ValueType::Dict),
        ("sensitive_array", ValueType::List),
        ("sensitive_integer", ValueType::Int),
        ("sensitive_number", ValueType::Double),
    ];
    for (name, value_type) in sensitive {
        let sub = schema.get_known_property(name);
        assert!(sub.valid(), "{name}");
        assert_eq!(value_type, sub.value_type(), "{name}");
        assert!(sub.is_sensitive_value(), "{name}");
        assert!(!sub.has_sensitive_children(), "{name}");
    }

    // Run |MaskSensitiveValues| on the top-level schema.
    let mut value = json(
        r#"{
    "normal_boolean": true,
    "sensitive_boolean": true,
    "sensitive_string": "testvalue",
    "sensitive_object": {"objectProperty": true},
    "sensitive_array": [true],
    "sensitive_integer": 42,
    "sensitive_number": 3.141
  }"#,
    );
    schema.mask_sensitive_values(&mut value);
    let expected = json(
        r#"{
    "normal_boolean": true,
    "sensitive_boolean": "********",
    "sensitive_string": "********",
    "sensitive_object": "********",
    "sensitive_array": "********",
    "sensitive_integer": "********",
    "sensitive_number": "********"
  }"#,
    );
    assert_eq!(expected, value);

    // Run |MaskSensitiveValues| on a sub-schema.
    let sensitive_string = schema.get_known_property("sensitive_string");
    let mut string_value = Value::from("testvalue");
    sensitive_string.mask_sensitive_values(&mut string_value);
    assert_eq!(Value::from("********"), string_value);
}

#[test]
fn schema_node_no_sensitive_values() {
    let schema = parse(
        r#"{
    "type": "object",
    "properties": {
      "foo": {
        "type": "boolean"
      }
    }
  }"#,
    );
    assert_eq!(ValueType::Dict, schema.value_type());
    assert!(!schema.is_sensitive_value());

    let foo = schema.get_known_property("foo");
    assert!(foo.valid());
    assert_eq!(ValueType::Bool, foo.value_type());
    assert!(!foo.is_sensitive_value());

    let mut value = json(r#"{"foo": true}"#);
    let expected_value = value.clone();
    schema.mask_sensitive_values(&mut value);
    assert_eq!(expected_value, value);
}
