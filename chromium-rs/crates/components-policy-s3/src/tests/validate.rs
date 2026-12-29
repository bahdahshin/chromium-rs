// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `Validate` test of `schema_unittest.cc`.

use super::*;
use crate::schema::SchemaOnErrorStrategy::*;

/// `clear()` of the dictionary of a test value.
fn clear(value: &mut Value) {
    dict_of(value).clear();
}

// The C++ test uses 3.14 as a double value, not as an approximation of pi.
#[allow(clippy::approx_constant)]
#[test]
fn validate() {
    let schema = parse(TEST_SCHEMA);
    let mut bundle = json("{}");

    test_schema_validation(&schema, &bundle, SchemaStrict, true);

    // Wrong type, expected integer.
    set(&mut bundle, "Integer", true);
    test_schema_validation(&schema, &bundle, SchemaStrict, false);

    // Wrong type, expected list of strings.
    {
        clear(&mut bundle);
        set(&mut bundle, "Array", json("[1]"));
        test_schema_validation(&schema, &bundle, SchemaStrict, false);
    }

    // Wrong type in a sub-object.
    {
        clear(&mut bundle);
        set(&mut bundle, "Object", json(r#"{"one": "one"}"#));
        test_schema_validation(&schema, &bundle, SchemaStrict, false);
    }

    // Unknown name.
    clear(&mut bundle);
    set(&mut bundle, "Unknown", true);
    test_schema_validation(&schema, &bundle, SchemaStrict, false);

    // All of these will be valid.
    clear(&mut bundle);
    set(&mut bundle, "Boolean", true);
    set(&mut bundle, "Integer", 123);
    set(&mut bundle, "Number", 3.14);
    set(&mut bundle, "String", "omg");
    set(
        &mut bundle,
        "Array",
        json(r#"["a string", "another string"]"#),
    );
    set(
        &mut bundle,
        "ArrayOfObjects",
        json(r#"[{"one": "string", "two": 2}, {"one": "string", "two": 2}]"#),
    );
    set(
        &mut bundle,
        "ArrayOfArray",
        json(r#"[["a string", "another string"], ["a string", "another string"]]"#),
    );
    set(
        &mut bundle,
        "Object",
        json(
            r#"{"one": true, "two": 2, "additionally": "a string", "and also": "another string"}"#,
        ),
    );
    set(
        &mut bundle,
        "ObjectWithRequiredProperties",
        json(r#"{"Integer": 1, "String": "a string", "Number": 3.14}"#),
    );
    set(&mut bundle, "IntegerWithEnums", 1);
    set(&mut bundle, "IntegerWithEnumsGaps", 20);
    set(&mut bundle, "StringWithEnums", "two");
    set(&mut bundle, "IntegerWithRange", 3);
    test_schema_validation(&schema, &bundle, SchemaStrict, true);

    set(&mut bundle, "IntegerWithEnums", 0);
    test_schema_validation(&schema, &bundle, SchemaStrict, false);
    set(&mut bundle, "IntegerWithEnums", 1);
    set(&mut bundle, "IntegerWithEnumsGaps", 0);
    test_schema_validation(&schema, &bundle, SchemaStrict, false);
    set(&mut bundle, "IntegerWithEnumsGaps", 9);
    test_schema_validation(&schema, &bundle, SchemaStrict, false);
    set(&mut bundle, "IntegerWithEnumsGaps", 10);
    test_schema_validation(&schema, &bundle, SchemaStrict, true);
    set(&mut bundle, "IntegerWithEnumsGaps", 11);
    test_schema_validation(&schema, &bundle, SchemaStrict, false);
    set(&mut bundle, "IntegerWithEnumsGaps", 19);
    test_schema_validation(&schema, &bundle, SchemaStrict, false);
    set(&mut bundle, "IntegerWithEnumsGaps", 21);
    test_schema_validation(&schema, &bundle, SchemaStrict, false);
    set(&mut bundle, "IntegerWithEnumsGaps", 29);
    test_schema_validation(&schema, &bundle, SchemaStrict, false);
    set(&mut bundle, "IntegerWithEnumsGaps", 30);
    test_schema_validation(&schema, &bundle, SchemaStrict, true);
    set(&mut bundle, "IntegerWithEnumsGaps", 31);
    test_schema_validation(&schema, &bundle, SchemaStrict, false);
    set(&mut bundle, "IntegerWithEnumsGaps", 100);
    test_schema_validation(&schema, &bundle, SchemaStrict, false);
    set(&mut bundle, "IntegerWithEnumsGaps", 20);
    set(&mut bundle, "StringWithEnums", "FOUR");
    test_schema_validation(&schema, &bundle, SchemaStrict, false);
    set(&mut bundle, "StringWithEnums", "two");
    set(&mut bundle, "IntegerWithRange", 4);
    test_schema_validation(&schema, &bundle, SchemaStrict, false);
    set(&mut bundle, "IntegerWithRange", 3);

    // Unknown top level property.
    set(&mut bundle, "boom", "bang");
    test_schema_validation(&schema, &bundle, SchemaStrict, false);
    test_schema_validation(&schema, &bundle, SchemaAllowUnknown, true);
    test_schema_validation(
        &schema,
        &bundle,
        SchemaAllowUnknownAndInvalidListEntry,
        true,
    );
    test_schema_validation(&schema, &bundle, SchemaAllowUnknownWithoutWarning, true);
    test_schema_validation_with_path(&schema, &bundle, vec![]);
    remove(&mut bundle, "boom");

    // Invalid top level property.
    set(&mut bundle, "Boolean", 12345);
    test_schema_validation(&schema, &bundle, SchemaStrict, false);
    test_schema_validation(&schema, &bundle, SchemaAllowUnknown, false);
    test_schema_validation(
        &schema,
        &bundle,
        SchemaAllowUnknownAndInvalidListEntry,
        false,
    );
    test_schema_validation(&schema, &bundle, SchemaAllowUnknownWithoutWarning, false);
    test_schema_validation_with_path(&schema, &bundle, vec![key("Boolean")]);
    set(&mut bundle, "Boolean", true);

    // Tests on ObjectOfObject.
    {
        let subschema = schema.get_property("ObjectOfObject");
        assert!(subschema.valid());

        // Unknown property.
        let root = json(r#"{"Object": {"three": false}}"#);
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        test_schema_validation(&subschema, &root, SchemaAllowUnknown, true);
        test_schema_validation(
            &subschema,
            &root,
            SchemaAllowUnknownAndInvalidListEntry,
            true,
        );
        test_schema_validation(&subschema, &root, SchemaAllowUnknownWithoutWarning, true);
        test_schema_validation_with_path(&subschema, &root, vec![key("Object")]);

        // Invalid property.
        let root = json(r#"{"Object": {"one": 12345}}"#);
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        test_schema_validation(&subschema, &root, SchemaAllowUnknown, false);
        test_schema_validation(
            &subschema,
            &root,
            SchemaAllowUnknownAndInvalidListEntry,
            false,
        );
        test_schema_validation(&subschema, &root, SchemaAllowUnknownWithoutWarning, false);
        test_schema_validation_with_path(&subschema, &root, vec![key("Object"), key("one")]);
    }

    // Tests on ArrayOfObjects.
    {
        let subschema = schema.get_property("ArrayOfObjects");
        assert!(subschema.valid());

        // Unknown property.
        let root = json(r#"[{"three": true}]"#);
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        test_schema_validation(&subschema, &root, SchemaAllowUnknown, true);
        test_schema_validation(
            &subschema,
            &root,
            SchemaAllowUnknownAndInvalidListEntry,
            true,
        );
        test_schema_validation(&subschema, &root, SchemaAllowUnknownWithoutWarning, true);
        test_schema_validation_with_path(&subschema, &root, vec![index(0)]);

        // Invalid property.
        let root = json(r#"[{"two": true}]"#);
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        test_schema_validation(&subschema, &root, SchemaAllowUnknown, false);
        test_schema_validation(
            &subschema,
            &root,
            SchemaAllowUnknownAndInvalidListEntry,
            true,
        );
        test_schema_validation(&subschema, &root, SchemaAllowUnknownWithoutWarning, false);
        test_schema_validation_with_path(&subschema, &root, vec![index(0), key("two")]);
    }

    // Tests on ObjectOfArray.
    {
        let subschema = schema.get_property("ObjectOfArray");
        assert!(subschema.valid());

        // Test that there are no errors here.
        let root = json(r#"{"List": [12345]}"#);
        test_schema_validation(&subschema, &root, SchemaStrict, true);
        test_schema_validation(&subschema, &root, SchemaAllowUnknown, true);
        test_schema_validation(
            &subschema,
            &root,
            SchemaAllowUnknownAndInvalidListEntry,
            true,
        );
        test_schema_validation(&subschema, &root, SchemaAllowUnknownWithoutWarning, true);

        // Invalid list item.
        let root = json(r#"{"List": [12345, "blabla"]}"#);
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        test_schema_validation(&subschema, &root, SchemaAllowUnknown, false);
        test_schema_validation(
            &subschema,
            &root,
            SchemaAllowUnknownAndInvalidListEntry,
            true,
        );
        test_schema_validation(&subschema, &root, SchemaAllowUnknownWithoutWarning, false);
        test_schema_validation_with_path(&subschema, &root, vec![key("List"), index(1)]);
    }

    // Tests on ArrayOfObjectOfArray.
    {
        let subschema = schema.get_property("ArrayOfObjectOfArray");
        assert!(subschema.valid());

        // Test that there are no errors here.
        let root = json(r#"[{"List": ["blabla"]}]"#);
        test_schema_validation(&subschema, &root, SchemaStrict, true);
        test_schema_validation(&subschema, &root, SchemaAllowUnknown, true);
        test_schema_validation(
            &subschema,
            &root,
            SchemaAllowUnknownAndInvalidListEntry,
            true,
        );
        test_schema_validation(&subschema, &root, SchemaAllowUnknownWithoutWarning, true);

        // Invalid list item.
        let root = json(r#"[{"List": ["blabla", 12345]}]"#);
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        test_schema_validation(&subschema, &root, SchemaAllowUnknown, false);
        test_schema_validation(
            &subschema,
            &root,
            SchemaAllowUnknownAndInvalidListEntry,
            true,
        );
        test_schema_validation(&subschema, &root, SchemaAllowUnknownWithoutWarning, false);
        test_schema_validation_with_path(&subschema, &root, vec![index(0), key("List"), index(1)]);
    }

    // Tests on StringWithPattern.
    {
        let subschema = schema.get_property("StringWithPattern");
        assert!(subschema.valid());
        test_schema_validation(&subschema, &Value::from("foobar"), SchemaStrict, false);
        test_schema_validation(&subschema, &Value::from("foo"), SchemaStrict, true);
        test_schema_validation(&subschema, &Value::from("fo"), SchemaStrict, false);
        test_schema_validation(&subschema, &Value::from("fooo"), SchemaStrict, true);
        test_schema_validation(&subschema, &Value::from("^foo+$"), SchemaStrict, false);
    }

    // Tests on ObjectWithPatternProperties.
    {
        let subschema = schema.get_property("ObjectWithPatternProperties");
        assert!(subschema.valid());
        let mut root = json("{}");

        assert_eq!(1, subschema.get_pattern_properties("fooo").len());
        assert_eq!(1, subschema.get_pattern_properties("foo").len());
        assert_eq!(1, subschema.get_pattern_properties("barr").len());
        assert_eq!(1, subschema.get_pattern_properties("bar").len());
        assert_eq!(1, subschema.get_matching_properties("fooo").len());
        assert_eq!(1, subschema.get_matching_properties("foo").len());
        assert_eq!(1, subschema.get_matching_properties("barr").len());
        assert_eq!(2, subschema.get_matching_properties("bar").len());
        assert!(subschema.get_pattern_properties("foobar").is_empty());

        set(&mut root, "fooo", 123);
        test_schema_validation(&subschema, &root, SchemaStrict, true);
        set(&mut root, "fooo", false);
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        remove(&mut root, "fooo");

        set(&mut root, "foo", 123);
        test_schema_validation(&subschema, &root, SchemaStrict, true);
        set(&mut root, "foo", false);
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        remove(&mut root, "foo");

        set(&mut root, "barr", "one");
        test_schema_validation(&subschema, &root, SchemaStrict, true);
        set(&mut root, "barr", "three");
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        set(&mut root, "barr", false);
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        remove(&mut root, "barr");

        set(&mut root, "bar", "one");
        test_schema_validation(&subschema, &root, SchemaStrict, true);
        set(&mut root, "bar", "two");
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        set(&mut root, "bar", "three");
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        remove(&mut root, "bar");

        set(&mut root, "foobar", 123);
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        test_schema_validation(&subschema, &root, SchemaAllowUnknown, true);
        test_schema_validation(
            &subschema,
            &root,
            SchemaAllowUnknownAndInvalidListEntry,
            true,
        );
        test_schema_validation(&subschema, &root, SchemaAllowUnknownWithoutWarning, true);
        remove(&mut root, "foobar");
    }

    // Tests on ObjectWithRequiredProperties.
    {
        let subschema = schema.get_property("ObjectWithRequiredProperties");
        assert!(subschema.valid());
        let mut root = json("{}");

        // Required property missing.
        set(&mut root, "Integer", 1);
        set(&mut root, "Number", 3.14);
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        test_schema_validation(&subschema, &root, SchemaAllowUnknown, false);
        test_schema_validation(
            &subschema,
            &root,
            SchemaAllowUnknownAndInvalidListEntry,
            false,
        );
        test_schema_validation(&subschema, &root, SchemaAllowUnknownWithoutWarning, false);

        // Invalid required property.
        set(&mut root, "String", 123);
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        test_schema_validation(&subschema, &root, SchemaAllowUnknown, false);
        test_schema_validation(
            &subschema,
            &root,
            SchemaAllowUnknownAndInvalidListEntry,
            false,
        );
        test_schema_validation(&subschema, &root, SchemaAllowUnknownWithoutWarning, false);
        set(&mut root, "String", "a string");

        // Invalid subschema of required property with multiple subschemas.
        //
        // The "Integer" property has two subschemas, one in "properties" and one
        // in "patternProperties". The first test generates a valid schema for the
        // first subschema and the second test generates a valid schema for the
        // second subschema. In both cases validation should fail because one of
        // the required properties is invalid.
        set(&mut root, "Integer", 2);
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        test_schema_validation(&subschema, &root, SchemaAllowUnknown, false);
        test_schema_validation(
            &subschema,
            &root,
            SchemaAllowUnknownAndInvalidListEntry,
            false,
        );
        test_schema_validation(&subschema, &root, SchemaAllowUnknownWithoutWarning, false);
        set(&mut root, "Integer", 3);
        test_schema_validation(&subschema, &root, SchemaStrict, false);
        test_schema_validation(&subschema, &root, SchemaAllowUnknown, false);
        test_schema_validation(
            &subschema,
            &root,
            SchemaAllowUnknownAndInvalidListEntry,
            false,
        );
        test_schema_validation(&subschema, &root, SchemaAllowUnknownWithoutWarning, false);
    }

    // Test that integer to double promotion is allowed.
    set(&mut bundle, "Number", 31415);
    test_schema_validation(&schema, &bundle, SchemaStrict, true);
}
