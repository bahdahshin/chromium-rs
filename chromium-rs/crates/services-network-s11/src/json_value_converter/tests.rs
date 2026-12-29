// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `base/json/json_value_converter_unittest.cc`.

use chromium_base::value::{JsonOptions, Value};

use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SimpleEnum {
    #[default]
    Foo,
    Bar,
}

// Very simple messages.
#[derive(Default)]
#[allow(clippy::vec_box)]
struct SimpleMessage {
    foo: i32,
    bar: String,
    baz: bool,
    bstruct: bool,
    simple_enum: SimpleEnum,
    ints: Vec<Box<i32>>,
    string_values: Vec<Box<String>>,
}

impl SimpleMessage {
    fn parse_simple_enum(value: &str, field: &mut SimpleEnum) -> bool {
        match value {
            "foo" => {
                *field = SimpleEnum::Foo;
                true
            }
            "bar" => {
                *field = SimpleEnum::Bar;
                true
            }
            _ => false,
        }
    }

    fn has_field_present(_value: &Value, result: &mut bool) -> bool {
        // Any value, even an empty object, means that the field is present.
        *result = true;
        true
    }

    fn get_value_string(value: &Value, result: &mut String) -> bool {
        let Some(dict) = value.as_dict() else {
            return false;
        };
        let Some(text) = dict.get("val").and_then(Value::as_str) else {
            return false;
        };
        *result = text.to_owned();
        true
    }
}

impl RegisterJsonConverter for SimpleMessage {
    fn register_json_converter(converter: &mut JsonValueConverter<Self>) {
        converter.register_int_field("foo", |m| &mut m.foo);
        converter.register_string_field("bar", |m| &mut m.bar);
        converter.register_bool_field("baz", |m| &mut m.baz);
        converter.register_custom_field::<SimpleEnum>(
            "simple_enum",
            |m| &mut m.simple_enum,
            Self::parse_simple_enum,
        );
        converter.register_repeated_int("ints", |m| &mut m.ints);
        converter.register_custom_value_field::<bool>(
            "bstruct",
            |m| &mut m.bstruct,
            Self::has_field_present,
        );
        converter.register_repeated_custom_value::<String>(
            "string_values",
            |m| &mut m.string_values,
            Self::get_value_string,
        );
    }
}

// For nested messages.
#[derive(Default)]
#[allow(clippy::vec_box)]
struct NestedMessage {
    foo: f64,
    child: SimpleMessage,
    children: Vec<Box<SimpleMessage>>,
}

impl RegisterJsonConverter for NestedMessage {
    fn register_json_converter(converter: &mut JsonValueConverter<Self>) {
        converter.register_double_field("foo", |m| &mut m.foo);
        converter.register_nested_field("child", |m| &mut m.child);
        converter.register_repeated_message("children", |m| &mut m.children);
    }
}

fn read(text: &str) -> Value {
    Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS).expect("valid test JSON")
}

#[test]
fn parse_simple_message() {
    let value = read(
        "{\n\
         \"foo\": 1,\n\
         \"bar\": \"bar\",\n\
         \"baz\": true,\n\
         \"bstruct\": {},\n\
         \"string_values\": [{\"val\": \"value_1\"}, {\"val\": \"value_2\"}],\
         \"simple_enum\": \"foo\",\
         \"ints\": [1, 2]\
         }\n",
    );

    let mut message = SimpleMessage::default();
    let converter = JsonValueConverter::<SimpleMessage>::new();
    assert!(converter.convert(&value, &mut message));
    assert_eq!(1, message.foo);
    assert_eq!("bar", message.bar);
    assert!(message.baz);
    assert_eq!(SimpleEnum::Foo, message.simple_enum);
    assert_eq!(2, message.ints.len());
    assert_eq!(2, message.string_values.len());
    assert_eq!("value_1", *message.string_values[0]);
    assert_eq!("value_2", *message.string_values[1]);
    assert_eq!(1, *message.ints[0]);
    assert_eq!(2, *message.ints[1]);
}

#[test]
fn parse_nested_message() {
    let value = read(
        "{\n\
         \"foo\": 1.0,\n\
         \"child\": {\n\
         \"foo\": 1,\n\
         \"bar\": \"bar\",\n\
         \"bstruct\": {},\n\
         \"string_values\": [{\"val\": \"value_1\"}, {\"val\": \"value_2\"}],\
         \"baz\": true\n\
         },\n\
         \"children\": [{\n\
         \"foo\": 2,\n\
         \"bar\": \"foobar\",\n\
         \"bstruct\": \"\",\n\
         \"string_values\": [{\"val\": \"value_1\"}],\
         \"baz\": true\n\
         },\n\
         {\n\
         \"foo\": 3,\n\
         \"bar\": \"barbaz\",\n\
         \"baz\": false\n\
         }]\n\
         }\n",
    );

    let mut message = NestedMessage::default();
    let converter = JsonValueConverter::<NestedMessage>::new();
    assert!(converter.convert(&value, &mut message));
    assert_eq!(1.0, message.foo);
    assert_eq!(1, message.child.foo);
    assert_eq!("bar", message.child.bar);
    assert!(message.child.baz);
    assert!(message.child.bstruct);
    assert_eq!(2, message.child.string_values.len());
    assert_eq!("value_1", *message.child.string_values[0]);
    assert_eq!("value_2", *message.child.string_values[1]);

    assert_eq!(2, message.children.len());
    let first_child = &message.children[0];
    assert_eq!(2, first_child.foo);
    assert_eq!("foobar", first_child.bar);
    assert!(first_child.baz);
    assert!(first_child.bstruct);
    assert_eq!(1, first_child.string_values.len());
    assert_eq!("value_1", *first_child.string_values[0]);

    let second_child = &message.children[1];
    assert_eq!(3, second_child.foo);
    assert_eq!("barbaz", second_child.bar);
    assert!(!second_child.baz);
    assert!(!second_child.bstruct);
    assert_eq!(0, second_child.string_values.len());
}

#[test]
fn parse_failures() {
    let value = read(
        "{\n\
         \"foo\": 1,\n\
         \"bar\": 2,\n\
         \"baz\": true,\n\
         \"ints\": [1, 2]\
         }\n",
    );
    // "bar" is an integer here.
    let mut message = SimpleMessage::default();
    let converter = JsonValueConverter::<SimpleMessage>::new();
    assert!(!converter.convert(&value, &mut message));
}

#[test]
fn parse_with_missing_fields() {
    let value = read(
        "{\n\
         \"foo\": 1,\n\
         \"baz\": true,\n\
         \"ints\": [1, 2]\
         }\n",
    );
    let mut message = SimpleMessage::default();
    let converter = JsonValueConverter::<SimpleMessage>::new();
    // Convert() still succeeds even if the input doesn't have "bar" field.
    assert!(converter.convert(&value, &mut message));
    assert_eq!(1, message.foo);
    assert!(message.baz);
    assert_eq!(2, message.ints.len());
    assert_eq!(1, *message.ints[0]);
    assert_eq!(2, *message.ints[1]);
}

#[test]
fn enum_parser_fails() {
    let value = read(
        "{\n\
         \"foo\": 1,\n\
         \"bar\": \"bar\",\n\
         \"baz\": true,\n\
         \"simple_enum\": \"baz\",\
         \"ints\": [1, 2]\
         }\n",
    );
    let mut message = SimpleMessage::default();
    let converter = JsonValueConverter::<SimpleMessage>::new();
    assert!(!converter.convert(&value, &mut message));
}

#[test]
fn repeated_value_error_in_the_middle() {
    let value = read(
        "{\n\
         \"foo\": 1,\n\
         \"bar\": \"bar\",\n\
         \"baz\": true,\n\
         \"simple_enum\": \"baz\",\
         \"ints\": [1, false]\
         }\n",
    );
    let mut message = SimpleMessage::default();
    let converter = JsonValueConverter::<SimpleMessage>::new();
    assert!(!converter.convert(&value, &mut message));
}

#[test]
fn repeated_error_keeps_elements_before_it() {
    // The C++ code appends to the field as it goes, so the elements before the
    // failing one stay in the field, and the function still returns false.
    let value = read("{\"ints\": [1, 2, \"x\", 4]}");
    let mut message = SimpleMessage::default();
    let converter = JsonValueConverter::<SimpleMessage>::new();
    assert!(!converter.convert(&value, &mut message));
    assert_eq!(2, message.ints.len());
    assert_eq!(1, *message.ints[0]);
    assert_eq!(2, *message.ints[1]);
}

#[test]
fn non_dictionary_is_rejected() {
    let mut message = SimpleMessage::default();
    let converter = JsonValueConverter::<SimpleMessage>::new();
    assert!(!converter.convert(&read("[1, 2]"), &mut message));
    assert!(!converter.convert(&read("3"), &mut message));
}

#[test]
fn dotted_path_reads_nested_dictionaries() {
    struct Dotted {
        value: i32,
    }
    impl RegisterJsonConverter for Dotted {
        fn register_json_converter(converter: &mut JsonValueConverter<Self>) {
            converter.register_int_field("a.b.c", |d| &mut d.value);
        }
    }

    let mut out = Dotted { value: 0 };
    let converter = JsonValueConverter::<Dotted>::new();
    assert!(converter.convert(&read("{\"a\": {\"b\": {\"c\": 7}}}"), &mut out));
    assert_eq!(7, out.value);

    // A missing key is not an error, and the field keeps its value.
    let mut kept = Dotted { value: 5 };
    assert!(converter.convert(&read("{\"a\": {\"b\": 1}}"), &mut kept));
    assert_eq!(5, kept.value);

    // A key that is not a dictionary on the way is not found either.
    let mut blocked = Dotted { value: 5 };
    assert!(converter.convert(&read("{\"a\": 1}"), &mut blocked));
    assert_eq!(5, blocked.value);
}

#[test]
fn utf16_fields_and_doubles_accept_integers() {
    #[allow(clippy::vec_box)]
    struct Mixed {
        text: U16String,
        number: f64,
        texts: Vec<Box<U16String>>,
    }
    impl RegisterJsonConverter for Mixed {
        fn register_json_converter(converter: &mut JsonValueConverter<Self>) {
            converter.register_u16string_field("text", |m| &mut m.text);
            converter.register_double_field("number", |m| &mut m.number);
            converter.register_repeated_u16string("texts", |m| &mut m.texts);
        }
    }

    let mut out = Mixed {
        text: Vec::new(),
        number: 0.0,
        texts: Vec::new(),
    };
    let converter = JsonValueConverter::<Mixed>::new();
    let value = read("{\"text\": \"a\u{00e9}\", \"number\": 4, \"texts\": [\"x\"]}");
    assert!(converter.convert(&value, &mut out));
    assert_eq!(vec![0x61u16, 0xe9], out.text);
    assert_eq!(4.0, out.number);
    assert_eq!(1, out.texts.len());
    assert_eq!(vec![0x78u16], *out.texts[0]);
}

#[test]
fn custom_field_rejects_non_string() {
    struct Holder {
        flag: bool,
    }
    impl RegisterJsonConverter for Holder {
        fn register_json_converter(converter: &mut JsonValueConverter<Self>) {
            converter.register_custom_field::<bool>(
                "flag",
                |h| &mut h.flag,
                |text, field| {
                    *field = text == "yes";
                    true
                },
            );
        }
    }

    let converter = JsonValueConverter::<Holder>::new();
    let mut out = Holder { flag: false };
    assert!(converter.convert(&read("{\"flag\": \"yes\"}"), &mut out));
    assert!(out.flag);

    // A value that is not a string fails, and the function is not called.
    let mut out = Holder { flag: false };
    assert!(!converter.convert(&read("{\"flag\": true}"), &mut out));
    assert!(!out.flag);
}

#[test]
fn dotted_path_with_a_trailing_dot_names_the_last_key() {
    // The C++ `PathSplitter` ends the path after its last `.`, so "name." names
    // "name" and does not look up an empty key inside it.
    struct Trailing {
        name: String,
    }
    impl RegisterJsonConverter for Trailing {
        fn register_json_converter(converter: &mut JsonValueConverter<Self>) {
            converter.register_string_field("name.", |t| &mut t.name);
        }
    }

    let converter = JsonValueConverter::<Trailing>::new();
    let mut out = Trailing {
        name: String::new(),
    };
    assert!(converter.convert(&read("{\"name\": \"x\"}"), &mut out));
    assert_eq!("x", out.name);
}
