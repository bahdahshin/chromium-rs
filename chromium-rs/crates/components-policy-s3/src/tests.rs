// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/policy/core/common/schema_unittest.cc`.
//!
//! The tests need a regular expression engine. RE2 is not available here, so
//! [`TestRegexEngine`] supports the patterns that these tests use: literal
//! characters, `.`, the repetitions `?`, `*` and `+`, and the anchors `^` and
//! `$`. Other syntax is an error.

mod schema_nodes;
mod validate;

use std::sync::Arc;

use chromium_base::value::{Dict, Value};
use components_prefs_s1::ValueType;

use crate::schema::{
    CompiledRegex, ErrorPathItem, PolicyErrorPath, RegexEngine, Schema, SchemaOnErrorStrategy,
    SCHEMA_OPTIONS_IGNORE_UNKNOWN_ATTRIBUTES, SCHEMA_OPTIONS_NONE,
};

/// One atom of a pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Atom {
    /// `.`: any character.
    Any,
    /// A literal character.
    Char(char),
}

/// How many times an atom repeats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Repeat {
    One,
    Optional,
    Star,
    Plus,
}

/// A pattern of the supported syntax, compiled.
#[derive(Debug)]
struct TestRegex {
    start_anchor: bool,
    end_anchor: bool,
    items: Vec<(Atom, Repeat)>,
}

impl TestRegex {
    /// Compiles `pattern`, or returns an error for unsupported syntax.
    fn compile(pattern: &str) -> Result<Self, String> {
        let mut chars: Vec<char> = pattern.chars().collect();
        let mut regex = TestRegex {
            start_anchor: false,
            end_anchor: false,
            items: Vec::new(),
        };
        if chars.first() == Some(&'^') {
            regex.start_anchor = true;
            chars.remove(0);
        }
        if chars.last() == Some(&'$') {
            regex.end_anchor = true;
            chars.pop();
        }
        for c in chars {
            let repeat = match c {
                '?' => Some(Repeat::Optional),
                '*' => Some(Repeat::Star),
                '+' => Some(Repeat::Plus),
                _ => None,
            };
            if let Some(repeat) = repeat {
                match regex.items.last_mut() {
                    Some((_, last)) if *last == Repeat::One => *last = repeat,
                    _ => return Err(format!("unsupported repetition in {pattern:?}")),
                }
                continue;
            }
            let atom = match c {
                '.' => Atom::Any,
                c if c.is_ascii_alphanumeric() || c == '_' => Atom::Char(c),
                _ => return Err(format!("unsupported syntax in {pattern:?}")),
            };
            regex.items.push((atom, Repeat::One));
        }
        Ok(regex)
    }

    /// Whether the items from `item` on match `chars` from `pos` on.
    fn matches_from(&self, chars: &[char], item: usize, pos: usize) -> bool {
        let Some(&(atom, repeat)) = self.items.get(item) else {
            return !self.end_anchor || pos == chars.len();
        };
        let (min, max) = match repeat {
            Repeat::One => (1, 1),
            Repeat::Optional => (0, 1),
            Repeat::Star => (0, usize::MAX),
            Repeat::Plus => (1, usize::MAX),
        };
        let mut count = 0;
        while count < max && pos + count < chars.len() && atom_matches(atom, chars[pos + count]) {
            count += 1;
        }
        if count < min {
            return false;
        }
        // Try the longest repetition first, as a backtracking engine does.
        (min..=count)
            .rev()
            .any(|n| self.matches_from(chars, item + 1, pos + n))
    }
}

fn atom_matches(atom: Atom, c: char) -> bool {
    match atom {
        Atom::Any => true,
        Atom::Char(expected) => expected == c,
    }
}

impl CompiledRegex for TestRegex {
    fn partial_match(&self, text: &str) -> bool {
        let chars: Vec<char> = text.chars().collect();
        let last_start = if self.start_anchor { 0 } else { chars.len() };
        (0..=last_start).any(|start| self.matches_from(&chars, 0, start))
    }
}

/// The regular expression engine of the tests.
struct TestRegexEngine;

impl RegexEngine for TestRegexEngine {
    fn compile(&self, pattern: &str) -> Result<Arc<dyn CompiledRegex>, String> {
        TestRegex::compile(pattern).map(|regex| Arc::new(regex) as Arc<dyn CompiledRegex>)
    }
}

fn engine() -> Arc<dyn RegexEngine> {
    Arc::new(TestRegexEngine)
}

/// `Schema::Parse` with the test engine, for a schema that must be valid.
fn parse(content: &str) -> Schema {
    match Schema::parse(content, engine()) {
        Ok(schema) => schema,
        Err(error) => panic!("schema should parse, got: {error}"),
    }
}

/// The C++ `ParseFails` helper: true if `Schema::Parse` fails.
fn parse_fails(content: &str) -> bool {
    Schema::parse(content, engine()).is_err()
}

/// Reads a JSON value that is written in the test.
fn json(text: &str) -> Value {
    match Value::from_json(text) {
        Some(value) => value,
        None => panic!("invalid JSON in test: {text}"),
    }
}

/// `dict.Set(key, value)` on a dictionary value.
fn set(value: &mut Value, key: &str, new: impl Into<Value>) {
    dict_of(value).insert(key.to_string(), new.into());
}

/// `dict.Remove(key)` on a dictionary value.
fn remove(value: &mut Value, key: &str) {
    dict_of(value).remove(key);
}

/// The dictionary of a value that is a dictionary in the test.
fn dict_of(value: &mut Value) -> &mut Dict {
    match value.as_dict_mut() {
        Some(dict) => dict,
        None => panic!("the test value is not a dictionary"),
    }
}

/// `ErrorPathItem::Key` for a dictionary key.
fn key(name: &str) -> ErrorPathItem {
    ErrorPathItem::Key(name.to_string())
}

/// `ErrorPathItem::Index` for a list index.
fn index(position: i32) -> ErrorPathItem {
    ErrorPathItem::Index(position)
}

/// The C++ `TestSchemaValidationHelper`: checks `Validate` and `Normalize` on
/// `value` with `strategy`, and that the normalized value is valid.
fn test_schema_validation(
    schema: &Schema,
    value: &Value,
    strategy: SchemaOnErrorStrategy,
    expected_return_value: bool,
) {
    let mut error = String::from("No error returned.");
    let returned = schema.validate(value, strategy, None, Some(&mut error));
    assert_eq!(expected_return_value, returned, "{error}");

    // Normalize() must return the same result as Validate().
    error = String::from("No error returned.");
    let mut cloned_value = value.clone();
    let mut touched = false;
    let returned = schema.normalize(
        &mut cloned_value,
        strategy,
        None,
        Some(&mut error),
        Some(&mut touched),
    );
    assert_eq!(expected_return_value, returned, "{error}");

    if strategy == SchemaOnErrorStrategy::SchemaAllowUnknownWithoutWarning {
        return;
    }

    let strictly_valid = schema.validate(
        value,
        SchemaOnErrorStrategy::SchemaStrict,
        None,
        Some(&mut error),
    );
    assert_eq!(touched, !strictly_valid && returned);

    // Normalize() has dropped the invalid and unknown properties.
    if expected_return_value {
        assert!(schema.validate(
            &cloned_value,
            SchemaOnErrorStrategy::SchemaStrict,
            None,
            Some(&mut error)
        ));
        assert!(schema.normalize(
            &mut cloned_value,
            SchemaOnErrorStrategy::SchemaStrict,
            None,
            Some(&mut error),
            None
        ));
    }
}

/// The C++ `TestSchemaValidationWithPath`: `Validate` fails with the path.
fn test_schema_validation_with_path(
    schema: &Schema,
    value: &Value,
    expected_failure_path: PolicyErrorPath,
) {
    let mut error_path = PolicyErrorPath::new();
    let mut error = String::new();
    let returned = schema.validate(
        value,
        SchemaOnErrorStrategy::SchemaStrict,
        Some(&mut error_path),
        Some(&mut error),
    );
    assert!(!returned, "{}", error_path.len());
    assert_eq!(error_path, expected_failure_path);
}

/// The C++ `SchemaObjectWrapper`: a schema with one property of `subschema`.
fn schema_object_wrapper(subschema: &str) -> String {
    format!(r#"{{  "type": "object",  "properties": {{    "SomePropertyName":{subschema}  }}}}"#)
}

#[test]
fn minimal_schema() {
    assert!(!parse_fails(r#"{ "type": "object" }"#));
}

#[test]
fn invalid_schemas() {
    assert!(parse_fails(""));
    assert!(parse_fails("omg"));
    assert!(parse_fails("\"omg\""));
    assert!(parse_fails("123"));
    assert!(parse_fails("[]"));
    assert!(parse_fails("null"));
    assert!(parse_fails("{}"));
    assert!(parse_fails(
        r#"{
    "type": "object",
    "additionalProperties": { "type":"object" }
  }"#
    ));
    assert!(parse_fails(
        r#"{
    "type": "object",
    "patternProperties": { "a+b*": { "type": "object" } }
  }"#
    ));
    assert!(parse_fails(
        r#"{
    "type": "object",
    "properties": { "Policy": { "type": "bogus" } }
  }"#
    ));
    assert!(parse_fails(
        r#"{
    "type": "object",
    "properties": { "Policy": { "type": ["string", "number"] } }
  }"#
    ));
    assert!(parse_fails(
        r#"{
    "type": "object",
    "properties": { "Policy": { "type": "any" } }
  }"#
    ));
    assert!(parse_fails(
        r#"{
    "type": "object",
    "properties": { "Policy": 123 }
  }"#
    ));
    assert!(!parse_fails(
        r#"{
    "type": "object",
    "unknown attribute": "is ignored"
  }"#
    ));
}

#[test]
fn ownership() {
    let schema = parse(
        r#"{
    "type": "object",
    "properties": {
      "sub": {
        "type": "object",
        "properties": {
          "subsub": { "type": "string" }
        }
      }
    }
  }"#,
    );
    assert_eq!(ValueType::Dict, schema.value_type());

    let mut sub = schema.get_known_property("sub");
    assert!(sub.valid());
    assert_eq!(ValueType::Dict, sub.value_type());
    {
        let mut it = sub.get_properties_iterator();
        assert!(!it.is_at_end());
        assert_eq!("subsub", it.key());
        sub = it.schema();
        it.advance();
        assert!(it.is_at_end());
    }
    assert!(sub.valid());
    assert_eq!(ValueType::String, sub.value_type());
}

#[test]
fn valid_schema() {
    let schema = parse(TEST_SCHEMA);
    assert_eq!(ValueType::Dict, schema.value_type());
    assert!(!schema.get_property("invalid").valid());

    let check = |name: &str, expected: ValueType| {
        let sub = schema.get_property(name);
        assert!(sub.valid(), "{name}");
        assert_eq!(expected, sub.value_type(), "{name}");
    };
    check("Boolean", ValueType::Bool);
    check("Integer", ValueType::Int);
    check("Number", ValueType::Double);
    check("String", ValueType::String);

    let array = schema.get_property("Array");
    assert!(array.valid());
    assert_eq!(ValueType::List, array.value_type());
    let items = array.get_items();
    assert!(items.valid());
    assert_eq!(ValueType::String, items.value_type());

    let array_of_objects = schema.get_property("ArrayOfObjects");
    assert!(array_of_objects.valid());
    assert_eq!(ValueType::List, array_of_objects.value_type());
    let object = array_of_objects.get_items();
    assert!(object.valid());
    assert_eq!(ValueType::Dict, object.value_type());
    let subsub = object.get_property("one");
    assert!(subsub.valid());
    assert_eq!(ValueType::String, subsub.value_type());
    let subsub = object.get_property("two");
    assert!(subsub.valid());
    assert_eq!(ValueType::Int, subsub.value_type());
    assert!(!object.get_property("invalid").valid());

    let array_of_array = schema.get_property("ArrayOfArray");
    assert!(array_of_array.valid());
    assert_eq!(ValueType::List, array_of_array.value_type());
    let inner = array_of_array.get_items();
    assert!(inner.valid());
    assert_eq!(ValueType::List, inner.value_type());
    let strings = inner.get_items();
    assert!(strings.valid());
    assert_eq!(ValueType::String, strings.value_type());

    let object = schema.get_property("Object");
    assert!(object.valid());
    assert_eq!(ValueType::Dict, object.value_type());
    let one = object.get_property("one");
    assert!(one.valid());
    assert_eq!(ValueType::Bool, one.value_type());
    let two = object.get_property("two");
    assert!(two.valid());
    assert_eq!(ValueType::Int, two.value_type());
    let undeclared = object.get_property("undeclared");
    assert!(undeclared.valid());
    assert_eq!(ValueType::String, undeclared.value_type());

    for name in [
        "IntegerWithEnums",
        "IntegerWithEnumsGaps",
        "IntegerWithRange",
    ] {
        let sub = schema.get_property(name);
        assert!(sub.valid(), "{name}");
        assert_eq!(ValueType::Int, sub.value_type(), "{name}");
    }
    for name in ["StringWithEnums", "StringWithPattern"] {
        let sub = schema.get_property(name);
        assert!(sub.valid(), "{name}");
        assert_eq!(ValueType::String, sub.value_type(), "{name}");
    }
    for name in [
        "ObjectWithPatternProperties",
        "ObjectWithRequiredProperties",
    ] {
        let sub = schema.get_property(name);
        assert!(sub.valid(), "{name}");
        assert_eq!(ValueType::Dict, sub.value_type(), "{name}");
    }

    let expected_properties = [
        ("Array", ValueType::List),
        ("ArrayOfArray", ValueType::List),
        ("ArrayOfObjectOfArray", ValueType::List),
        ("ArrayOfObjects", ValueType::List),
        ("Boolean", ValueType::Bool),
        ("Integer", ValueType::Int),
        ("IntegerWithEnums", ValueType::Int),
        ("IntegerWithEnumsGaps", ValueType::Int),
        ("IntegerWithRange", ValueType::Int),
        ("Number", ValueType::Double),
        ("Object", ValueType::Dict),
        ("ObjectOfArray", ValueType::Dict),
        ("ObjectOfObject", ValueType::Dict),
        ("ObjectWithPatternProperties", ValueType::Dict),
        ("ObjectWithRequiredProperties", ValueType::Dict),
        ("String", ValueType::String),
        ("StringWithEnums", ValueType::String),
        ("StringWithPattern", ValueType::String),
    ];
    let mut it = schema.get_properties_iterator();
    for (expected_key, expected_type) in expected_properties {
        assert!(!it.is_at_end());
        assert_eq!(expected_key, it.key());
        assert!(it.schema().valid());
        assert_eq!(expected_type, it.schema().value_type());
        it.advance();
    }
    assert!(it.is_at_end());
}

#[test]
fn lookups() {
    {
        let schema = parse(r#"{ "type": "object" }"#);
        assert_eq!(ValueType::Dict, schema.value_type());
        // This empty schema should never find named properties.
        assert!(!schema.get_known_property("").valid());
        assert!(!schema.get_known_property("xyz").valid());
        assert!(schema.get_required_properties().is_empty());
        assert!(schema.get_pattern_properties("").is_empty());
        assert!(!schema.get_additional_properties().valid());
        assert!(schema.get_properties_iterator().is_at_end());
    }
    {
        let schema = parse(
            r#"{
      "type": "object",
      "properties": {
        "Boolean": { "type": "boolean" }
      }
    }"#,
        );
        assert_eq!(ValueType::Dict, schema.value_type());
        assert!(!schema.get_known_property("").valid());
        assert!(!schema.get_known_property("xyz").valid());
        assert!(schema.get_known_property("Boolean").valid());
    }
    {
        let schema = parse(
            r#"{
      "type": "object",
      "properties": {
        "aa" : { "type": "boolean" },
        "abab" : { "type": "string" },
        "ab" : { "type": "number" },
        "aba" : { "type": "integer" }
      }
    }"#,
        );
        assert_eq!(ValueType::Dict, schema.value_type());
        assert!(!schema.get_known_property("").valid());
        assert!(!schema.get_known_property("xyz").valid());
        let expected_keys = [
            ("aa", ValueType::Bool),
            ("ab", ValueType::Double),
            ("aba", ValueType::Int),
            ("abab", ValueType::String),
        ];
        for (expected_key, expected_type) in expected_keys {
            let sub = schema.get_known_property(expected_key);
            assert!(sub.valid(), "{expected_key}");
            assert_eq!(expected_type, sub.value_type(), "{expected_key}");
        }
    }
    {
        let schema = parse(
            r#"
    {
      "type": "object",
      "properties": {
        "String": { "type": "string" },
        "Object": {
          "type": "object",
          "properties": {"Integer": {"type": "integer"}},
          "required": [ "Integer" ]
        },
        "Number": { "type": "number" }
      },
      "required": [ "String", "Object"]
    }"#,
        );
        assert_eq!(ValueType::Dict, schema.value_type());
        assert_eq!(vec!["String", "Object"], schema.get_required_properties());
        let object = schema.get_known_property("Object");
        assert!(object.valid());
        assert_eq!(ValueType::Dict, object.value_type());
        assert_eq!(vec!["Integer"], object.get_required_properties());
    }
}

#[test]
fn get_known_property_key_case_insensitive() {
    {
        let schema = parse(r#"{ "type": "object" }"#);
        assert_eq!(
            None,
            schema.get_known_property_key_case_insensitive("Boolean")
        );
    }
    {
        let schema = parse(
            r#"{
      "type": "object",
      "properties": {
        "Boolean": { "type": "boolean" },
        "Integer": { "type": "integer" },
        "URL": { "type": "string" }
      }
    }"#,
        );
        // Exact match.
        let found = |key: &str| schema.get_known_property_key_case_insensitive(key);
        assert_eq!(Some("Boolean".to_string()), found("Boolean"));
        assert_eq!(Some("Integer".to_string()), found("Integer"));
        assert_eq!(Some("URL".to_string()), found("URL"));
        // Case-insensitive match (remapping).
        assert_eq!(Some("Boolean".to_string()), found("boolean"));
        assert_eq!(Some("Boolean".to_string()), found("BOOLEAN"));
        assert_eq!(Some("Boolean".to_string()), found("bOoLeAn"));
        assert_eq!(Some("URL".to_string()), found("url"));
        assert_eq!(Some("URL".to_string()), found("Url"));
        // Non-existent properties.
        assert_eq!(None, found("xyz"));
        assert_eq!(None, found(""));
        assert_eq!(None, found("1Boolean"));
        assert_eq!(None, found("_Boolean"));
    }
}

#[test]
fn error_path_to_string() {
    use crate::schema::error_path_to_string;
    assert_eq!(error_path_to_string("Policy", &[]), "");
    assert_eq!(error_path_to_string("Policy", &[key("key")]), "Policy.key");
    assert_eq!(error_path_to_string("Policy", &[index(0)]), "Policy[0]");
    assert_eq!(error_path_to_string("", &[key("key")]), ".key");
    assert_eq!(error_path_to_string("", &[index(0)]), "[0]");
    assert_eq!(
        error_path_to_string("Policy", &[key("key"), key("key"), key("key")]),
        "Policy.key.key.key"
    );
    assert_eq!(
        error_path_to_string("Policy", &[key("a"), key("b"), key("c")]),
        "Policy.a.b.c"
    );
    assert_eq!(
        error_path_to_string("Policy", &[index(0), index(0), index(0)]),
        "Policy[0][0][0]"
    );
    assert_eq!(
        error_path_to_string("Policy", &[index(1), index(2), index(3)]),
        "Policy[1][2][3]"
    );
    assert_eq!(
        error_path_to_string(
            "Policy",
            &[index(0), key("key"), index(5), index(7), key("example")]
        ),
        "Policy[0].key[5][7].example"
    );
}

#[test]
fn parse_to_dict_and_validate() {
    let check = |text: &str, options: i32| Schema::parse_to_dict_and_validate(text, options);
    let none = SCHEMA_OPTIONS_NONE;
    assert!(check("", none).is_err());
    assert!(check("\0", none).is_err());
    assert!(check("string", none).is_err());
    assert!(check(r#""string""#, none).is_err());
    assert!(check("[]", none).is_err());
    assert!(check("{}", none).is_err());
    assert!(check(r#"{ "type": 123 }"#, none).is_err());
    assert!(check(r#"{ "type": "invalid" }"#, none).is_err());
    // Invalid properties type.
    assert!(check(
        r#"{
        "type": "object",
        "properties": []
      }"#,
        none
    )
    .is_err());
    // "enum" dict values must contain "name".
    assert!(check(
        r#"{
        "type": "string",
        "enum": [ {} ]
      }"#,
        none
    )
    .is_err());
    // "enum" name must be a simple value.
    assert!(check(
        r#"{
        "type": "string",
        "enum": [ { "name": {} } ]
      }"#,
        none
    )
    .is_err());
    // "items" must contain a schema or schemas.
    assert!(check(
        r#"{
        "type": "array",
        "items": [ 123 ],
      }"#,
        none
    )
    .is_err());
    assert!(check(r#"{ "type": "object" }"#, none).is_ok());
    assert!(check(r#"{ "type": ["object", "array"] }"#, none).is_err());
    assert!(check(
        r#"{
        "type": "array",
        "items": [
          { "type": "string" },
          { "type": "integer" }
        ]
      }"#,
        none
    )
    .is_err());
    assert!(check(
        r#"{
        "type": "object",
          "properties": {
            "string-property": {
              "type": "string",
              "title": "The String Policy",
              "description": "This policy controls the String widget."
            },
            "integer-property": {
              "type": "number"
            },
            "enum-property": {
              "type": "integer",
              "enum": [0, 1, 10, 100]
            },
            "items-property": {
              "type": "array",
              "items": {
                "type": "string"
              }
            }
        },
        "additionalProperties": {
          "type": "boolean"
        }
      }"#,
        none
    )
    .is_ok());
    assert!(check(
        r#"{
        "type": "object",
        "patternProperties": {
          ".": { "type": "boolean" },
          "foo": { "type": "boolean" },
          "^foo$": { "type": "boolean" },
          "foo+": { "type": "boolean" },
          "foo?": { "type": "boolean" },
          "fo{2,4}": { "type": "boolean" },
          "(left)|(right)": { "type": "boolean" }
        }
      }"#,
        none
    )
    .is_ok());
    assert!(check(
        r#"{
        "type": "object",
        "unknown attribute": "that should just be ignored"
      }"#,
        SCHEMA_OPTIONS_IGNORE_UNKNOWN_ATTRIBUTES
    )
    .is_ok());
    assert!(check(
        r#"{
        "type": "object",
        "unknown attribute": "that will cause a failure"
      }"#,
        none
    )
    .is_err());
    assert!(check(
        r#"{
        "type": "object",
        "properties": {"foo": {"type": "number"}},
        "required": 123
      }"#,
        none
    )
    .is_err());
    assert!(check(
        r#"{
        "type": "object",
        "properties": {"foo": {"type": "number"}},
        "required": [ 123 ]
      }"#,
        none
    )
    .is_err());
    assert!(check(
        r#"{
        "type": "object",
        "properties": {"foo": {"type": "number"}},
        "required": ["bar"]
      }"#,
        none
    )
    .is_err());
    assert!(check(
        r#"{
        "type": "object",
        "required": ["bar"]
      }"#,
        none
    )
    .is_err());
    assert!(check(
        r#"{
        "type": "object",
        "properties": {"foo": {"type": "number"}},
        "required": ["foo"]
      }"#,
        none
    )
    .is_ok());
}

#[test]
fn enumeration_restriction() {
    // Enum attribute is a list.
    assert!(parse_fails(&schema_object_wrapper(
        r#"{
    "type": "string",
    "enum": 12
  }"#
    )));
    // Empty enum attributes is not allowed.
    assert!(parse_fails(&schema_object_wrapper(
        r#"{
    "type": "integer",
    "enum": []
  }"#
    )));
    // Enum elements type should be same as stated.
    assert!(parse_fails(&schema_object_wrapper(
        r#"{
    "type": "string",
    "enum": [1, 2, 3]
  }"#
    )));
    assert!(!parse_fails(&schema_object_wrapper(
        r#"{
    "type": "integer",
    "enum": [1, 2, 3]
  }"#
    )));
    assert!(!parse_fails(&schema_object_wrapper(
        r#"{
    "type": "string",
    "enum": ["1", "2", "3"]
  }"#
    )));
}

#[test]
fn ranged_restriction() {
    assert!(parse_fails(&schema_object_wrapper(
        r#"{
    "type": "integer",
    "minimum": 10,
    "maximum": 5
  }"#
    )));
    assert!(!parse_fails(&schema_object_wrapper(
        r#"{
    "type": "integer",
    "minimum": 10,
    "maximum": 20
  }"#
    )));
}

#[test]
fn invalid_references() {
    // References to undeclared schemas fail.
    assert!(parse_fails(
        r#"{
    "type": "object",
    "properties": {
      "name": { "$ref": "undeclared" }
    }
  }"#
    ));
    // Can't refer to self.
    assert!(parse_fails(
        r#"{
    "type": "object",
    "properties": {
      "name": {
        "id": "self",
        "$ref": "self"
      }
    }
  }"#
    ));
    // Duplicated IDs are invalid.
    assert!(parse_fails(
        r#"{
    "type": "object",
    "properties": {
      "name": {
        "id": "x",
        "type": "string"
      },
      "another": {
        "id": "x",
        "type": "string"
      }
    }
  }"#
    ));
    // Main object can't be a reference.
    assert!(parse_fails(
        r#"{
    "type": "object",
    "id": "main",
    "$ref": "main"
  }"#
    ));
    assert!(parse_fails(
        r#"{
    "type": "object",
    "$ref": "main"
  }"#
    ));
}

#[test]
fn recursive_references() {
    // References can go to a parent schema, to define a recursive type.
    let schema = parse(
        r#"{
    "type": "object",
    "properties": {
      "bookmarks": {
        "type": "array",
        "id": "ListOfBookmarks",
        "items": {
          "type": "object",
          "properties": {
            "name": { "type": "string" },
            "url": { "type": "string" },
            "children": { "$ref": "ListOfBookmarks" }
          }
        }
      }
    }
  }"#,
    );
    assert_eq!(ValueType::Dict, schema.value_type());
    let mut parent = schema.get_known_property("bookmarks");
    assert!(parent.valid());
    assert_eq!(ValueType::List, parent.value_type());
    // Check the recursive type a number of times.
    for _ in 0..10 {
        let items = parent.get_items();
        assert!(items.valid());
        assert_eq!(ValueType::Dict, items.value_type());
        let prop = items.get_known_property("name");
        assert!(prop.valid());
        assert_eq!(ValueType::String, prop.value_type());
        let prop = items.get_known_property("url");
        assert!(prop.valid());
        assert_eq!(ValueType::String, prop.value_type());
        let prop = items.get_known_property("children");
        assert!(prop.valid());
        assert_eq!(ValueType::List, prop.value_type());
        parent = prop;
    }
}

#[test]
fn unordered_references() {
    // References and IDs can come in any order.
    let schema = parse(
        r#"{
    "type": "object",
    "properties": {
      "a": { "$ref": "shared" },
      "b": { "$ref": "shared" },
      "c": { "$ref": "shared" },
      "d": { "$ref": "shared" },
      "e": {
        "type": "boolean",
        "id": "shared"
      },
      "f": { "$ref": "shared" },
      "g": { "$ref": "shared" },
      "h": { "$ref": "shared" },
      "i": { "$ref": "shared" }
    }
  }"#,
    );
    assert_eq!(ValueType::Dict, schema.value_type());
    for c in 'a'..='i' {
        let sub = schema.get_known_property(&c.to_string());
        assert!(sub.valid(), "{c}");
        assert_eq!(ValueType::Bool, sub.value_type(), "{c}");
    }
}

#[test]
fn additional_properties_reference() {
    // "additionalProperties" can be a reference.
    let schema = parse(
        r#"{
    "type": "object",
    "properties": {
      "policy": {
        "type": "object",
        "properties": {
          "foo": {
            "type": "boolean",
            "id": "FooId"
          }
        },
        "additionalProperties": { "$ref": "FooId" }
      }
    }
  }"#,
    );
    assert_eq!(ValueType::Dict, schema.value_type());
    let policy = schema.get_known_property("policy");
    assert!(policy.valid());
    assert_eq!(ValueType::Dict, policy.value_type());
    let foo = policy.get_known_property("foo");
    assert!(foo.valid());
    assert_eq!(ValueType::Bool, foo.value_type());
    let additional = policy.get_additional_properties();
    assert!(additional.valid());
    assert_eq!(ValueType::Bool, additional.value_type());
    let x = policy.get_property("x");
    assert!(x.valid());
    assert_eq!(ValueType::Bool, x.value_type());
}

#[test]
fn items_reference() {
    // "items" can be a reference.
    let schema = parse(
        r#"{
    "type": "object",
    "properties": {
      "foo": {
        "type": "boolean",
        "id": "FooId"
      },
      "list": {
        "type": "array",
        "items": { "$ref": "FooId" }
      }
    }
  }"#,
    );
    assert_eq!(ValueType::Dict, schema.value_type());
    let foo = schema.get_known_property("foo");
    assert!(foo.valid());
    assert_eq!(ValueType::Bool, foo.value_type());
    let list = schema.get_known_property("list");
    assert!(list.valid());
    assert_eq!(ValueType::List, list.value_type());
    let items = list.get_items();
    assert!(items.valid());
    assert_eq!(ValueType::Bool, items.value_type());
}

#[test]
fn large_dictionary() {
    let schema = parse(
        r#"{
    "type": "object",
    "properties": {
      "required_key": { "type": "string" }
    },
    "required": ["required_key"]
  }"#,
    );
    let mut bundle = json("{}");
    for i in 0..10000 {
        set(&mut bundle, &format!("key_{i}"), "value");
    }
    let mut error_path = PolicyErrorPath::new();
    let mut error = String::new();
    // Missing required property should fail validation.
    assert!(!schema.validate(
        &bundle,
        SchemaOnErrorStrategy::SchemaAllowUnknown,
        Some(&mut error_path),
        Some(&mut error)
    ));
    assert!(error.contains("Missing or invalid required property: required_key"));

    // Adding the required property satisfies validation and normalization.
    set(&mut bundle, "required_key", "valid_value");
    assert!(schema.validate(
        &bundle,
        SchemaOnErrorStrategy::SchemaAllowUnknown,
        Some(&mut error_path),
        Some(&mut error)
    ));
    let mut changed = false;
    assert!(schema.normalize(
        &mut bundle,
        SchemaOnErrorStrategy::SchemaAllowUnknown,
        Some(&mut error_path),
        Some(&mut error),
        Some(&mut changed)
    ));
    assert!(changed);
    assert_eq!(dict_of(&mut bundle).len(), 1);
    assert!(dict_of(&mut bundle).contains_key("required_key"));
}

/// `kTestSchema` of the C++ tests.
const TEST_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "Boolean": { "type": "boolean" },
    "Integer": { "type": "integer" },
    "Number": { "type": "number" },
    "String": { "type": "string" },
    "Array": {
      "type": "array",
      "items": { "type": "string" }
    },
    "ArrayOfObjects": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "one": { "type": "string" },
          "two": { "type": "integer" }
        }
      }
    },
    "ArrayOfArray": {
      "type": "array",
      "items": {
        "type": "array",
        "items": { "type": "string" }
      }
    },
    "Object": {
      "type": "object",
      "properties": {
        "one": { "type": "boolean" },
        "two": { "type": "integer" }
      },
      "additionalProperties": { "type": "string" }
    },
    "ObjectOfObject": {
      "type": "object",
      "properties": {
        "Object": {
          "type": "object",
          "properties": {
            "one": { "type": "string" },
            "two": { "type": "integer" }
          }
        }
      }
    },
    "IntegerWithEnums": {
      "type": "integer",
      "enum": [1, 2, 3]
    },
    "IntegerWithEnumsGaps": {
      "type": "integer",
      "enum": [10, 20, 30]
    },
    "StringWithEnums": {
      "type": "string",
      "enum": ["one", "two", "three"]
    },
    "IntegerWithRange": {
      "type": "integer",
      "minimum": 1,
      "maximum": 3
    },
    "ObjectOfArray": {
      "type": "object",
      "properties": {
        "List": {
          "type": "array",
          "items": { "type": "integer" }
        }
      }
    },
    "ArrayOfObjectOfArray": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "List": {
            "type": "array",
            "items": { "type": "string" }
          }
        }
      }
    },
    "StringWithPattern": {
      "type": "string",
      "pattern": "^foo+$"
    },
    "ObjectWithPatternProperties": {
      "type": "object",
      "patternProperties": {
        "^foo+$": { "type": "integer" },
        "^bar+$": {
          "type": "string",
          "enum": ["one", "two"]
        }
      },
      "properties": {
        "bar": {
          "type": "string",
          "enum": ["one", "three"]
        }
      }
    },
    "ObjectWithRequiredProperties": {
      "type": "object",
      "properties": {
        "Integer": {
          "type": "integer",
          "enum": [1, 2]
        },
        "String": { "type": "string" },
        "Number": { "type": "number" }
      },
      "patternProperties": {
        "^Integer": {
          "type": "integer",
          "enum": [1, 3]
        }
      },
      "required": [ "Integer", "String" ]
    }
  }
}"#;
