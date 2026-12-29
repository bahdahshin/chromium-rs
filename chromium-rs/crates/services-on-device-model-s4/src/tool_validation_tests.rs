// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/public/cpp/tool_validation_unittest.cc`.

use chromium_base::value::{Dict, List, Value};

use super::*;

fn make_object_schema_with_properties(count: usize) -> Dict {
    let mut props = Dict::new();
    for i in 0..count {
        let mut prop_schema = Dict::new();
        prop_schema.insert("type".to_owned(), Value::from("string"));
        props.insert(format!("p{i}"), Value::Dict(prop_schema));
    }
    let mut schema = Dict::new();
    schema.insert("type".to_owned(), Value::from("object"));
    schema.insert("properties".to_owned(), Value::Dict(props));
    schema
}

/// Builds nested dicts whose innermost empty dict sits at raw JSON `depth`
/// (root = 0).
fn make_nested_dict_schema(depth: usize) -> Dict {
    let mut current = Dict::new();
    for _ in 0..depth {
        let mut parent = Dict::new();
        parent.insert("nested".to_owned(), Value::Dict(current));
        current = parent;
    }
    current
}

/// Builds a root schema `{"examples": [[...]]}` whose innermost empty list sits
/// at raw JSON `depth` (must be >= 1, since root = 0).
fn make_nested_list_schema(depth: usize) -> Dict {
    let mut current = List::new();
    for _ in 1..depth {
        current = vec![Value::List(current)];
    }
    let mut root = Dict::new();
    root.insert("examples".to_owned(), Value::List(current));
    root
}

fn str_of(value: &str) -> Value {
    Value::from(value)
}

fn one_string_schema(key: &str, value: Value) -> Dict {
    let mut schema = Dict::new();
    schema.insert(key.to_owned(), value);
    schema
}

fn dict_value(entries: &[(&str, Value)]) -> Dict {
    entries
        .iter()
        .map(|(key, value)| ((*key).to_owned(), value.clone()))
        .collect()
}

#[test]
fn is_valid_tool_name_valid() {
    assert!(is_valid_tool_name("lookup"));
    assert!(is_valid_tool_name("testTool"));
    assert!(is_valid_tool_name("get_weather"));
    assert!(is_valid_tool_name("test-tool"));
    assert!(is_valid_tool_name("ns.action"));
    assert!(is_valid_tool_name("_priv"));
    assert!(is_valid_tool_name(&"a".repeat(MAX_TOOL_NAME_LENGTH)));
}

#[test]
fn is_valid_tool_name_invalid() {
    assert!(!is_valid_tool_name(""));
    assert!(!is_valid_tool_name(&"a".repeat(MAX_TOOL_NAME_LENGTH + 1)));
    assert!(!is_valid_tool_name("1tool"));
    assert!(!is_valid_tool_name("-tool"));
    assert!(!is_valid_tool_name(".tool"));
    assert!(!is_valid_tool_name("has space"));
    assert!(!is_valid_tool_name("ns:action"));
    assert!(!is_valid_tool_name("bad\"quote"));
    assert!(!is_valid_tool_name("bad\\slash"));
    assert!(!is_valid_tool_name("bad\nnewline"));
    assert!(!is_valid_tool_name("bad\0nul"));
    assert!(!is_valid_tool_name("<|turn|>"));
    assert!(!is_valid_tool_name("caf\u{e9}"));
}

#[test]
fn empty_schema_succeeds() {
    let mut validator = ToolDeclarationValidator::new();
    let result = validator.add("get_weather", "Gets weather", &Dict::new());
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn max_tool_count_boundary() {
    let mut validator = ToolDeclarationValidator::new();
    for i in 0..MAX_TOOL_COUNT {
        let result = validator.add(&format!("tool_{i}"), "desc", &Dict::new());
        assert!(result.is_ok(), "tool {i}: {result:?}");
    }
    let extra = validator.add("tool_overflow", "desc", &Dict::new());
    assert!(extra.is_err());
}

#[test]
fn duplicate_tool_names_and_owned_storage() {
    let mut validator = ToolDeclarationValidator::new();
    {
        let mut temp_name = String::from("get_weather");
        let result = validator.add(&temp_name, "desc", &Dict::new());
        assert!(result.is_ok(), "{result:?}");
        // Mutate the caller's buffer before checking duplicates, so the
        // validator must own its copy of the seen names.
        temp_name.clear();
        temp_name.push_str("mutated_name");
        assert_eq!(temp_name, "mutated_name");
    }

    let dup = validator.add("get_weather", "desc", &Dict::new());
    assert!(dup.is_err());

    // Name uniqueness is case-sensitive exact match.
    let diff_case = validator.add("Get_Weather", "desc", &Dict::new());
    assert!(diff_case.is_ok(), "{diff_case:?}");

    // The mutated buffer string was never registered.
    let mutated = validator.add("mutated_name", "desc", &Dict::new());
    assert!(mutated.is_ok(), "{mutated:?}");
}

#[test]
fn description_limits() {
    let mut validator = ToolDeclarationValidator::new();

    let empty_desc = validator.add("empty_desc", "", &Dict::new());
    assert!(empty_desc.is_ok(), "{empty_desc:?}");

    let max_desc = validator.add(
        "max_desc",
        &"x".repeat(MAX_TOOL_DESCRIPTION_LENGTH),
        &Dict::new(),
    );
    assert!(max_desc.is_ok(), "{max_desc:?}");

    let too_long = validator.add(
        "too_long",
        &"x".repeat(MAX_TOOL_DESCRIPTION_LENGTH + 1),
        &Dict::new(),
    );
    assert!(too_long.is_err());

    let embedded_nul = validator.add("nul_desc", "hello\0world", &Dict::new());
    assert!(embedded_nul.is_err());
}

#[test]
fn schema_depth_boundary() {
    let mut validator = ToolDeclarationValidator::new();

    let ok_dict = validator.add(
        "dict_ok",
        "desc",
        &make_nested_dict_schema(MAX_TOOL_SCHEMA_DEPTH),
    );
    assert!(ok_dict.is_ok(), "{ok_dict:?}");

    let bad_dict = validator.add(
        "dict_too_deep",
        "desc",
        &make_nested_dict_schema(MAX_TOOL_SCHEMA_DEPTH + 1),
    );
    assert!(bad_dict.is_err());

    let ok_list = validator.add(
        "list_ok",
        "desc",
        &make_nested_list_schema(MAX_TOOL_SCHEMA_DEPTH),
    );
    assert!(ok_list.is_ok(), "{ok_list:?}");

    let bad_list = validator.add(
        "list_too_deep",
        "desc",
        &make_nested_list_schema(MAX_TOOL_SCHEMA_DEPTH + 1),
    );
    assert!(bad_list.is_err());

    // A scalar child inside a depth-`MAX_TOOL_SCHEMA_DEPTH` object is at
    // depth + 1.
    let mut leaf_too_deep = one_string_schema("leaf", Value::Int(1));
    for _ in 0..MAX_TOOL_SCHEMA_DEPTH {
        let mut parent = Dict::new();
        parent.insert("examples".to_owned(), Value::Dict(leaf_too_deep));
        leaf_too_deep = parent;
    }
    let bad_leaf = validator.add("leaf_too_deep", "desc", &leaf_too_deep);
    assert!(bad_leaf.is_err());
}

#[test]
fn properties_per_object_limit() {
    let mut validator = ToolDeclarationValidator::new();

    let ok = validator.add(
        "props_ok",
        "desc",
        &make_object_schema_with_properties(MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT),
    );
    assert!(ok.is_ok(), "{ok:?}");

    let too_many = validator.add(
        "props_too_many",
        "desc",
        &make_object_schema_with_properties(MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT + 1),
    );
    assert!(too_many.is_err());
}

#[test]
fn total_properties_budget_across_session() {
    let mut validator = ToolDeclarationValidator::new();
    let full_tools = MAX_TOOL_SCHEMA_TOTAL_PROPERTIES / MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT;
    let remainder = MAX_TOOL_SCHEMA_TOTAL_PROPERTIES % MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT;

    for i in 0..full_tools {
        let result = validator.add(
            &format!("tool_{i}"),
            "desc",
            &make_object_schema_with_properties(MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT),
        );
        assert!(result.is_ok(), "{result:?}");
    }
    if remainder > 0 {
        let result = validator.add(
            "tool_remainder",
            "desc",
            &make_object_schema_with_properties(remainder),
        );
        assert!(result.is_ok(), "{result:?}");
    }

    // One property past `MAX_TOOL_SCHEMA_TOTAL_PROPERTIES` across the session
    // fails.
    let overflow = validator.add(
        "tool_overflow",
        "desc",
        &make_object_schema_with_properties(1),
    );
    assert!(overflow.is_err());

    // A tool with zero properties still succeeds within the tool count budget.
    let zero_props = validator.add("tool_zero", "desc", &Dict::new());
    assert!(zero_props.is_ok(), "{zero_props:?}");
}

#[test]
fn keyword_named_properties_allowed() {
    // Modeled on `describe_schema` in `ai_language_model_unittest.cc`, plus a
    // property literally named "enum".
    let text = r#"{
    "type": "object",
    "properties": {
      "type": {
        "type": "string",
        "description": "Record kind",
        "nullable": true
      },
      "description": {
        "type": "string",
        "description": "Summary text"
      },
      "properties": {
        "type": "object",
        "properties": {
          "required": {
            "type": "boolean"
          },
          "nullable": {
            "type": "boolean"
          }
        },
        "required": ["required"]
      },
      "required": {
        "type": "array",
        "items": {
          "type": "object",
          "properties": {
            "type": {
              "type": "string"
            },
            "description": {
              "type": "string"
            },
            "properties": {
              "type": "string",
              "nullable": true
            },
            "required": {
              "type": "boolean"
            },
            "nullable": {
              "type": "boolean"
            }
          },
          "required": ["type", "description"]
        }
      },
      "enum": {
        "type": "string",
        "enum": ["integer", "string"]
      },
      "nullable": {
        "type": "boolean"
      }
    },
    "required": [
      "type", "description", "properties", "required", "enum", "nullable"
    ]
  }"#;
    let schema = Value::from_json(text)
        .and_then(|value| value.as_dict().cloned())
        .expect("schema parses as an object");

    let mut validator = ToolDeclarationValidator::new();
    let result = validator.add("describe_schema", "Inspect JSON schema fields", &schema);
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn property_name_allowlist_and_length() {
    let make_schema_with_prop_name = |prop_name: &str| {
        let field = one_string_schema("type", str_of("string"));
        let props = one_string_schema(prop_name, Value::Dict(field));
        let mut schema = Dict::new();
        schema.insert("type".to_owned(), str_of("object"));
        schema.insert("properties".to_owned(), Value::Dict(props));
        schema
    };

    let mut validator = ToolDeclarationValidator::new();
    let max_ok = validator.add(
        "prop_max",
        "desc",
        &make_schema_with_prop_name(&"p".repeat(MAX_TOOL_PROPERTY_NAME_LENGTH)),
    );
    assert!(max_ok.is_ok(), "{max_ok:?}");

    let punctuated_ok = validator.add("prop_punct", "desc", &make_schema_with_prop_name("_a.b-1"));
    assert!(punctuated_ok.is_ok(), "{punctuated_ok:?}");

    let too_long = "p".repeat(MAX_TOOL_PROPERTY_NAME_LENGTH + 1);
    let bad_names = [
        String::new(),
        too_long,
        "1leading_digit".to_owned(),
        "has\"quote".to_owned(),
        "has\nnewline".to_owned(),
        "has\\backslash".to_owned(),
        "has space".to_owned(),
        "bad\0name".to_owned(),
    ];
    for bad_name in &bad_names {
        let result = validator.add("bad_prop", "desc", &make_schema_with_prop_name(bad_name));
        assert!(
            result.is_err(),
            "Expected failure for prop name {bad_name:?}"
        );
    }
}

#[test]
fn enum_limits() {
    let make_enum_schema = |values: List| {
        let mut schema = Dict::new();
        schema.insert("type".to_owned(), str_of("string"));
        schema.insert("enum".to_owned(), Value::List(values));
        schema
    };

    let mut validator = ToolDeclarationValidator::new();

    let max_values: List = (0..MAX_TOOL_SCHEMA_ENUM_VALUES)
        .map(|i| str_of(&format!("v{i}")))
        .collect();
    let ok_count = validator.add("enum_ok", "desc", &make_enum_schema(max_values));
    assert!(ok_count.is_ok(), "{ok_count:?}");

    let too_many_values: List = (0..MAX_TOOL_SCHEMA_ENUM_VALUES + 1)
        .map(|i| str_of(&format!("v{i}")))
        .collect();
    let bad_count = validator.add("enum_too_many", "desc", &make_enum_schema(too_many_values));
    assert!(bad_count.is_err());

    let max_len_values = vec![str_of(&"e".repeat(MAX_TOOL_SCHEMA_ENUM_STRING_LENGTH))];
    let ok_len = validator.add("enum_len_ok", "desc", &make_enum_schema(max_len_values));
    assert!(ok_len.is_ok(), "{ok_len:?}");

    let too_long_values = vec![str_of(&"e".repeat(MAX_TOOL_SCHEMA_ENUM_STRING_LENGTH + 1))];
    let bad_len = validator.add("enum_len_bad", "desc", &make_enum_schema(too_long_values));
    assert!(bad_len.is_err());

    // Spaces, ordinary punctuation, and valid UTF-8 succeed.
    let punctuation_values = vec![
        str_of("foo-bar baz"),
        str_of("a/b:c,d'e"),
        str_of("caf\u{e9}"),
    ];
    let ok_punct = validator.add("enum_punct", "desc", &make_enum_schema(punctuation_values));
    assert!(ok_punct.is_ok(), "{ok_punct:?}");

    // Non-string enum values (numbers, booleans, null) succeed.
    let non_string_values = vec![
        Value::Int(1),
        Value::Double(2.5),
        Value::Bool(true),
        Value::Null,
    ];
    let ok_non_string = validator.add(
        "enum_non_string",
        "desc",
        &make_enum_schema(non_string_values),
    );
    assert!(ok_non_string.is_ok(), "{ok_non_string:?}");

    // Quotes, backslashes, and non-NUL ASCII control chars are allowed, while
    // embedded NUL is still rejected.
    let special_values = vec![
        str_of("a\"b"),
        str_of("a\\b"),
        str_of("a\nb"),
        str_of("a\rb"),
        str_of("a\u{7f}b"),
    ];
    let ok_special = validator.add("enum_special", "desc", &make_enum_schema(special_values));
    assert!(ok_special.is_ok(), "{ok_special:?}");

    let nul_values = vec![str_of("a\0b")];
    assert!(validator
        .add("enum_nul", "desc", &make_enum_schema(nul_values))
        .is_err());
}

#[test]
fn union_branch_limits() {
    let make_union_schema = |keyword: &str, count: usize| {
        let branches: List = (0..count)
            .map(|_| Value::Dict(one_string_schema("type", str_of("string"))))
            .collect();
        one_string_schema(keyword, Value::List(branches))
    };

    let mut validator = ToolDeclarationValidator::new();
    for keyword in ["oneOf", "one_of", "anyOf", "any_of"] {
        let ok = validator.add(
            &format!("ok_{keyword}"),
            "desc",
            &make_union_schema(keyword, MAX_TOOL_SCHEMA_UNION_BRANCHES),
        );
        assert!(ok.is_ok(), "{keyword}: {ok:?}");

        let bad = validator.add(
            &format!("bad_{keyword}"),
            "desc",
            &make_union_schema(keyword, MAX_TOOL_SCHEMA_UNION_BRANCHES + 1),
        );
        assert!(bad.is_err(), "{keyword}");
    }

    // Nested schema rules (e.g., enum string length) still apply inside union
    // branches.
    let bad_enum = vec![str_of(&"e".repeat(MAX_TOOL_SCHEMA_ENUM_STRING_LENGTH + 1))];
    let bad_branch = one_string_schema("enum", Value::List(bad_enum));
    let schema = one_string_schema("anyOf", Value::List(vec![Value::Dict(bad_branch)]));
    assert!(validator.add("nested_union_bad", "desc", &schema).is_err());
}

#[test]
fn type_array_limit() {
    let make_type_array_schema = |count: usize| {
        let types: List = (0..count).map(|_| str_of("string")).collect();
        one_string_schema("type", Value::List(types))
    };

    let mut validator = ToolDeclarationValidator::new();
    let ok = validator.add(
        "type_ok",
        "desc",
        &make_type_array_schema(MAX_TOOL_SCHEMA_TYPE_ARRAY_LENGTH),
    );
    assert!(ok.is_ok(), "{ok:?}");

    let bad = validator.add(
        "type_bad",
        "desc",
        &make_type_array_schema(MAX_TOOL_SCHEMA_TYPE_ARRAY_LENGTH + 1),
    );
    assert!(bad.is_err());
}

#[test]
fn total_nodes_per_tool_limit() {
    // Root dict (1) + `examples` list (1) + N scalar elements = N + 2 nodes.
    let make_schema_with_nodes = |total_nodes: usize| {
        let items: List = (0..total_nodes - 2)
            .map(|i| Value::Int(i32::try_from(i).unwrap_or(i32::MAX)))
            .collect();
        one_string_schema("examples", Value::List(items))
    };

    let mut validator = ToolDeclarationValidator::new();
    let ok = validator.add(
        "nodes_ok",
        "desc",
        &make_schema_with_nodes(MAX_TOOL_SCHEMA_TOTAL_NODES),
    );
    assert!(ok.is_ok(), "{ok:?}");

    let bad = validator.add(
        "nodes_bad",
        "desc",
        &make_schema_with_nodes(MAX_TOOL_SCHEMA_TOTAL_NODES + 1),
    );
    assert!(bad.is_err());

    // The node budget is per tool, so another tool with
    // `MAX_TOOL_SCHEMA_TOTAL_NODES` succeeds.
    let second_ok = validator.add(
        "nodes_ok_2",
        "desc",
        &make_schema_with_nodes(MAX_TOOL_SCHEMA_TOTAL_NODES),
    );
    assert!(second_ok.is_ok(), "{second_ok:?}");
}

#[test]
fn invalid_properties_and_required_types() {
    let mut validator = ToolDeclarationValidator::new();

    let props_list = one_string_schema("properties", Value::List(List::new()));
    assert!(validator.add("props_list", "desc", &props_list).is_err());

    let props_string = one_string_schema("properties", str_of("not an object"));
    assert!(validator
        .add("props_string", "desc", &props_string)
        .is_err());

    let required_string = one_string_schema("required", str_of("not an array"));
    assert!(validator
        .add("required_string", "desc", &required_string)
        .is_err());

    let req_list = vec![str_of("ok"), Value::Int(42)];
    let required_non_string_entry = one_string_schema("required", Value::List(req_list));
    assert!(validator
        .add("required_bad_entry", "desc", &required_non_string_entry)
        .is_err());
}

#[test]
fn embedded_nul_in_schema_keys_and_values_rejected() {
    let mut validator = ToolDeclarationValidator::new();

    let nul_key = one_string_schema("a\0b", str_of("value"));
    assert!(validator.add("nul_key", "desc", &nul_key).is_err());

    let nul_value = one_string_schema("description", str_of("a\0b"));
    assert!(validator.add("nul_value", "desc", &nul_value).is_err());

    let nul_required = one_string_schema("required", Value::List(vec![str_of("a\0b")]));
    assert!(validator
        .add("nul_required", "desc", &nul_required)
        .is_err());
}

#[test]
fn failed_add_is_atomic() {
    let mut validator = ToolDeclarationValidator::new();

    let remainder = MAX_TOOL_SCHEMA_TOTAL_PROPERTIES % MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT;
    let last_tool_props = if remainder != 0 {
        remainder
    } else {
        MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT
    };
    let full_tools = (MAX_TOOL_SCHEMA_TOTAL_PROPERTIES - last_tool_props)
        / MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT;

    // Fill `MAX_TOOL_COUNT - 1` tool slots, leaving exactly `last_tool_props`
    // property slots remaining in the session budget.
    for i in 0..full_tools {
        let res = validator.add(
            &format!("heavy_{i}"),
            "desc",
            &make_object_schema_with_properties(MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT),
        );
        assert!(res.is_ok(), "{res:?}");
    }
    for i in full_tools..MAX_TOOL_COUNT - 1 {
        let res = validator.add(&format!("light_{i}"), "desc", &Dict::new());
        assert!(res.is_ok(), "{res:?}");
    }

    // Attempt a tool that consumes all remaining property slots and then fails
    // on an invalid `required` entry.
    let mut failing_schema = make_object_schema_with_properties(last_tool_props);
    failing_schema.insert("required".to_owned(), str_of("not an array"));
    let failed = validator.add("reusable_name", "desc", &failing_schema);
    assert!(failed.is_err());

    // Because `add` is atomic, the name, final tool slot and all remaining
    // property slots must still be available.
    let succeeded = validator.add(
        "reusable_name",
        "desc",
        &make_object_schema_with_properties(last_tool_props),
    );
    assert!(succeeded.is_ok(), "{succeeded:?}");
}

#[test]
fn required_array_limits_and_allowlist() {
    let make_required_schema = |required: List| {
        let mut schema = Dict::new();
        schema.insert("type".to_owned(), str_of("object"));
        schema.insert("required".to_owned(), Value::List(required));
        schema
    };

    let mut validator = ToolDeclarationValidator::new();

    let max_req: List = (0..MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT)
        .map(|i| str_of(&format!("p{i}")))
        .collect();
    let ok_count = validator.add("req_ok", "desc", &make_required_schema(max_req));
    assert!(ok_count.is_ok(), "{ok_count:?}");

    let too_many_req: List = (0..MAX_TOOL_SCHEMA_PROPERTIES_PER_OBJECT + 1)
        .map(|i| str_of(&format!("p{i}")))
        .collect();
    assert!(validator
        .add("req_too_many", "desc", &make_required_schema(too_many_req))
        .is_err());

    let max_len_req = vec![
        str_of(&"r".repeat(MAX_TOOL_PROPERTY_NAME_LENGTH)),
        str_of("_a.b-1"),
    ];
    let ok_entry = validator.add("req_entry_ok", "desc", &make_required_schema(max_len_req));
    assert!(ok_entry.is_ok(), "{ok_entry:?}");

    let too_long = "r".repeat(MAX_TOOL_PROPERTY_NAME_LENGTH + 1);
    let bad_entries = [
        String::new(),
        too_long,
        "1leading_digit".to_owned(),
        "has space".to_owned(),
        "has\"quote".to_owned(),
        "<|turn|>".to_owned(),
        "caf\u{e9}".to_owned(),
        "bad\0nul".to_owned(),
    ];
    for bad_entry in &bad_entries {
        let req = vec![str_of(bad_entry)];
        assert!(
            validator
                .add("req_bad", "desc", &make_required_schema(req))
                .is_err(),
            "Expected failure for required entry {bad_entry:?}"
        );
    }
}

#[test]
fn generic_schema_string_and_key_limits() {
    let mut validator = ToolDeclarationValidator::new();
    let max_str = "s".repeat(MAX_TOOL_SCHEMA_STRING_LENGTH);
    let too_long_str = "s".repeat(MAX_TOOL_SCHEMA_STRING_LENGTH + 1);

    // Nested property `description`.
    let make_nested_desc = |desc: &str| {
        let field = dict_value(&[("type", str_of("string")), ("description", str_of(desc))]);
        let props = one_string_schema("field", Value::Dict(field));
        let mut schema = Dict::new();
        schema.insert("type".to_owned(), str_of("object"));
        schema.insert("properties".to_owned(), Value::Dict(props));
        schema
    };
    let ok_nested_desc = validator.add("nested_desc_ok", "desc", &make_nested_desc(&max_str));
    assert!(ok_nested_desc.is_ok(), "{ok_nested_desc:?}");
    assert!(validator
        .add("nested_desc_bad", "desc", &make_nested_desc(&too_long_str))
        .is_err());

    // Generic metadata string values (`examples`).
    let ok_examples = one_string_schema("examples", Value::List(vec![str_of(&max_str)]));
    assert!(validator.add("examples_ok", "desc", &ok_examples).is_ok());

    let bad_examples = one_string_schema("examples", Value::List(vec![str_of(&too_long_str)]));
    assert!(validator
        .add("examples_bad", "desc", &bad_examples)
        .is_err());

    // Non-`properties` dict keys, at the root and inside generic dicts.
    let ok_root_key = one_string_schema(&max_str, Value::Int(1));
    assert!(validator.add("root_key_ok", "desc", &ok_root_key).is_ok());

    let bad_root_key = one_string_schema(&too_long_str, Value::Int(1));
    assert!(validator
        .add("root_key_bad", "desc", &bad_root_key)
        .is_err());

    let ok_default = one_string_schema(
        "default",
        Value::Dict(one_string_schema(&max_str, Value::Int(1))),
    );
    assert!(validator.add("default_key_ok", "desc", &ok_default).is_ok());

    let bad_default = one_string_schema(
        "default",
        Value::Dict(one_string_schema(&too_long_str, Value::Int(1))),
    );
    assert!(validator
        .add("default_key_bad", "desc", &bad_default)
        .is_err());

    // `type` array string entries.
    let ok_type_arr = one_string_schema("type", Value::List(vec![str_of(&max_str)]));
    assert!(validator.add("type_str_ok", "desc", &ok_type_arr).is_ok());

    let bad_type_arr = one_string_schema("type", Value::List(vec![str_of(&too_long_str)]));
    assert!(validator
        .add("type_str_bad", "desc", &bad_type_arr)
        .is_err());
}

#[test]
fn total_schema_string_bytes_budget_across_session() {
    let make_schema_with_exact_string_bytes = |total_bytes: usize| {
        if total_bytes == 1 {
            // Single 1-byte key "e" with integer value (0 string bytes).
            return one_string_schema("e", Value::Int(1));
        }
        let mut chunks = List::new();
        // Reserve 1 byte for the key "e".
        let mut remaining = total_bytes - 1;
        while remaining > 0 {
            let chunk = remaining.min(MAX_TOOL_SCHEMA_STRING_LENGTH);
            chunks.push(str_of(&"x".repeat(chunk)));
            remaining -= chunk;
        }
        one_string_schema("e", Value::List(chunks))
    };

    let mut validator = ToolDeclarationValidator::new();
    let half_budget = MAX_TOOL_SCHEMA_TOTAL_STRING_BYTES / 2;
    let remaining_budget = MAX_TOOL_SCHEMA_TOTAL_STRING_BYTES - half_budget;

    let first = validator.add(
        "first",
        "desc",
        &make_schema_with_exact_string_bytes(half_budget),
    );
    assert!(first.is_ok(), "{first:?}");

    // A tool that fills the remaining string byte budget ("e" + 8-byte key
    // "required") before failing on an invalid `required` type.
    let required_key_len = "required".len();
    let mut failing = make_schema_with_exact_string_bytes(remaining_budget - required_key_len);
    failing.insert("required".to_owned(), str_of("not an array"));
    assert!(validator.add("atomic_bytes", "desc", &failing).is_err());

    // Because `add` is atomic, the entire remaining byte budget is still
    // available.
    let second = validator.add(
        "atomic_bytes",
        "desc",
        &make_schema_with_exact_string_bytes(remaining_budget),
    );
    assert!(second.is_ok(), "{second:?}");

    // One additional byte in any subsequent tool schema fails.
    assert!(validator
        .add(
            "overflow_1",
            "desc",
            &make_schema_with_exact_string_bytes(1)
        )
        .is_err());

    // An empty schema (0 bytes) still succeeds within the tool count budget.
    let empty_ok = validator.add("empty_ok", "desc", &Dict::new());
    assert!(empty_ok.is_ok(), "{empty_ok:?}");
}
