// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/hls/types_unittest.cc`.

use sql_s2::hls_source_string::{ResolvedSourceString, SourceString};
use sql_s2::variable_dictionary::{SubstitutionBuffer, VariableDictionary};

use crate::parse_status::ParseStatus;
use crate::parse_status::ParseStatusCode;
use crate::types::*;

fn source(text: &str) -> SourceString<'_> {
    SourceString::create_for_testing(text.as_bytes())
}

fn resolved(text: &str) -> ResolvedSourceString<'_> {
    ResolvedSourceString::create_without_substitutions(1, 1, text.as_bytes())
}

fn code_of(status: &ParseStatus) -> Option<ParseStatusCode> {
    status.code()
}

fn var(name: &str) -> VariableName {
    VariableName::parse(source(name)).expect("a valid variable name")
}

/// `EXPECT_DOUBLE_EQ`: within four units in the last place.
fn assert_double_eq(value: f64, expected: f64, input: &str) {
    assert!(
        value.to_bits().abs_diff(expected.to_bits()) <= 4,
        "{input}: {value} != {expected}"
    );
}

#[test]
fn parse_decimal_integer() {
    let error_test = |input: &str| {
        let error = crate::types::parse_decimal_integer(resolved(input)).expect_err(input);
        assert_eq!(
            code_of(&error),
            Some(ParseStatusCode::FailedToParseDecimalInteger),
            "{input}"
        );
    };
    let ok_test = |input: &str, expected: DecimalInteger| {
        let value = crate::types::parse_decimal_integer(resolved(input)).expect(input);
        assert_eq!(value, expected, "{input}");
    };

    // Empty string is not allowed.
    error_test("");
    // Decimal-integers may not be quoted.
    error_test("'90132409'");
    error_test("\"12309234\"");
    // Decimal-integers may not be negative.
    error_test("-81234");
    // Decimal-integers may not contain junk or leading/trailing spaces.
    error_test("12.352334");
    error_test("  12352334");
    error_test("2352334   ");
    error_test("235.2334");
    error_test("+2352334");
    error_test("235x2334");
    // Decimal-integers may not exceed 20 characters.
    error_test("000000000000000000001");
    // Test some valid inputs.
    ok_test("00000000000000000001", 1);
    ok_test("0", 0);
    ok_test("1", 1);
    ok_test("2334509345", 2334509345);
    // Test max supported value.
    ok_test("18446744073709551615", 18446744073709551615);
    error_test("18446744073709551616");
}

#[test]
fn parse_decimal_floating_point() {
    let error_test = |input: &str| {
        let error = crate::types::parse_decimal_floating_point(resolved(input)).expect_err(input);
        assert_eq!(
            code_of(&error),
            Some(ParseStatusCode::FailedToParseDecimalFloatingPoint),
            "{input}"
        );
    };
    let ok_test = |input: &str, expected: DecimalFloatingPoint| {
        let value = crate::types::parse_decimal_floating_point(resolved(input)).expect(input);
        assert_double_eq(value, expected, input);
    };

    // Empty string is not allowed.
    error_test("");
    // Decimal-floating-point may not be quoted.
    error_test("'901.32409'");
    error_test("\"123092.34\"");
    // Decimal-floating-point may not be negative.
    error_test("-812.34");
    // Decimal-floating-point may not contain junk or leading/trailing spaces.
    error_test("+12352334");
    error_test("  123.45");
    error_test("123.45   ");
    error_test("235x2334");
    error_test("+2352334");
    // Test some valid inputs.
    ok_test("0", 0.0);
    ok_test("00.00", 0.0);
    ok_test("42", 42.0);
    ok_test("42.0", 42.0);
    ok_test("42.", 42.0);
    ok_test("0.75", 0.75);
    ok_test(".75", 0.75);
    ok_test("12312309123.908908234", 12_312_309_123.908_909);
    ok_test("0000000.000001", 0.000001);
}

#[test]
fn parse_signed_decimal_floating_point() {
    let error_test = |input: &str| {
        let error =
            crate::types::parse_signed_decimal_floating_point(resolved(input)).expect_err(input);
        assert_eq!(
            code_of(&error),
            Some(ParseStatusCode::FailedToParseSignedDecimalFloatingPoint),
            "{input}"
        );
    };
    let ok_test = |input: &str, expected: SignedDecimalFloatingPoint| {
        let value =
            crate::types::parse_signed_decimal_floating_point(resolved(input)).expect(input);
        assert_double_eq(value, expected, input);
    };

    // Empty string is not allowed.
    error_test("");
    // Signed-decimal-floating-point may not be quoted.
    error_test("'901.32409'");
    error_test("\"123092.34\"");
    // Signed-decimal-floating-point may not contain junk or leading/trailing
    // spaces.
    error_test("+12352334");
    error_test("  123.45");
    error_test("123.45   ");
    error_test("235x2334");
    error_test("+2352334");
    // Test some valid inputs.
    ok_test("0", 0.0);
    ok_test("00.00", 0.0);
    ok_test("42", 42.0);
    ok_test("-42", -42.0);
    ok_test("42.0", 42.0);
    ok_test("75.", 75.0);
    ok_test("0.75", 0.75);
    ok_test("-0.75", -0.75);
    ok_test("-.75", -0.75);
    ok_test(".75", 0.75);
    ok_test("-75.", -75.0);
    ok_test("12312309123.908908234", 12_312_309_123.908_909);
    ok_test("0000000.000001", 0.000001);
}

/// Runs `AttributeListIterator` over `input`: it must give `items`, and then
/// fail twice with `error`.
fn run_attribute_list(input: &str, items: &[(&str, &str)], error: ParseStatusCode) {
    let mut iter = AttributeListIterator::new(source(input));
    for (name, value) in items {
        let item = iter.next_item().expect(input);
        assert_eq!(item.name.str(), name.as_bytes(), "{input}");
        assert_eq!(item.value.str(), value.as_bytes(), "{input}");
    }
    // Afterwards, the iterator should fail.
    let result = iter.next_item().expect_err(input);
    assert_eq!(code_of(&result), Some(error), "{input}");
    let result = iter.next_item().expect_err(input);
    assert_eq!(code_of(&result), Some(error), "{input}");
}

fn attribute_error(input: &str, items: &[(&str, &str)]) {
    run_attribute_list(input, items, ParseStatusCode::MalformedAttributeList);
}

fn attribute_ok(input: &str, items: &[(&str, &str)]) {
    run_attribute_list(input, items, ParseStatusCode::ReachedEOF);
}

#[test]
fn attribute_list_iterator() {
    // Checks for valid items, followed by EOF.
    attribute_ok("", &[]);
    attribute_ok("HELLO=WORLD", &[("HELLO", "WORLD")]);
    attribute_ok("HELLO=WORLD,", &[("HELLO", "WORLD")]);
    attribute_ok(r#"HELLO="WORLD""#, &[("HELLO", "\"WORLD\"")]);
    attribute_ok(
        "HE-LLO=foo,WORLD=2134",
        &[("HE-LLO", "foo"), ("WORLD", "2134")],
    );
    attribute_ok(
        r#"-HELLO-="",WORLD=.21-34,"#,
        &[("-HELLO-", "\"\""), ("WORLD", ".21-34")],
    );
    attribute_ok(
        r#"1HELLO=".zxc09,1,23%${}",2WORLD=3"#,
        &[("1HELLO", "\".zxc09,1,23%${}\""), ("2WORLD", "3")],
    );
    attribute_ok(r#"HELLO=" W O R L D ""#, &[("HELLO", "\" W O R L D \"")]);
    attribute_ok(
        r#"HELLO="x",WORLD="y""#,
        &[("HELLO", "\"x\""), ("WORLD", "\"y\"")],
    );

    // Attribute names may not be empty.
    attribute_error("=BAR,HELLO=WORLD", &[]);
    attribute_error("  =BAR,HELLO=WORLD", &[]);
    // Attribute values may not be empty.
    attribute_error("FOO=,HELLO=WORLD", &[]);
    attribute_error("FOO=BAR,HELLO=", &[("FOO", "BAR")]);
    // Attribute names may not have lowercase letters.
    attribute_error("FOO=BAR,HeLLO=WORLD", &[("FOO", "BAR")]);
    attribute_error("FOO=BAR,hello=WORLD", &[("FOO", "BAR")]);
    // Attribute names may not have other characters.
    attribute_error("FOO=BAR,HEL.LO=WORLD", &[("FOO", "BAR")]);
    attribute_error("FOO=BAR,HEL$LO=WORLD", &[("FOO", "BAR")]);
    attribute_error("FOO=BAR,HEL(LO=WORLD", &[("FOO", "BAR")]);
    // Attribute names may have leading or trailing whitespace, but not interior
    // whitespace.
    attribute_ok(
        " FOO\t =BAR,\tHELLO    =WORLD",
        &[("FOO", "BAR"), ("HELLO", "WORLD")],
    );
    attribute_error("FOO=BAR,HE LLO=WORLD", &[("FOO", "BAR")]);
    // Attribute names must be followed by an equals sign.
    attribute_error("FOO=BAR,HELLOWORLD,", &[("FOO", "BAR")]);
    // Attribute values may contain leading or trailing whitespace, but it is not
    // significant. Interior whitespace is not allowed in unquoted attribute
    // values.
    attribute_ok(
        "FOO= BAR\t,HELLO= WORLD,",
        &[("FOO", "BAR"), ("HELLO", "WORLD")],
    );
    attribute_ok(
        "FOO=BAR,HELLO=WORLD \t,",
        &[("FOO", "BAR"), ("HELLO", "WORLD")],
    );
    attribute_error("FOO=BAR,HELLO=WO RLD,", &[("FOO", "BAR")]);
    // Leading commas are not allowed.
    attribute_error(",FOO=BAR,HELLO=WORLD,", &[]);
    // A single trailing comma is allowed, multiple are not.
    attribute_ok(
        "FOO=BAR,HELLO=WORLD, \t",
        &[("FOO", "BAR"), ("HELLO", "WORLD")],
    );
    attribute_error(
        "FOO=BAR,HELLO=WORLD, \t,",
        &[("FOO", "BAR"), ("HELLO", "WORLD")],
    );
    // Single-quotes are allowed, though not treated as strings.
    attribute_ok("FOO='hahaha'", &[("FOO", "'hahaha'")]);
    attribute_error("FOO='hah aha'", &[]);
    attribute_ok(r#"FOO="'hah aha'""#, &[("FOO", "\"'hah aha'\"")]);
    // Unmatched leading quote is not allowed, interior or trailing quotes are.
    attribute_error(r#"FOO=""#, &[]);
    attribute_error(r#"FOO="BAR"#, &[]);
    attribute_ok(r#"FOO= BAR"BAZ "#, &[("FOO", "BAR\"BAZ")]);
    attribute_ok(r#"FOO=BAR""#, &[("FOO", "BAR\"")]);
    // Double-quote (even escaped) inside double-quotes is not allowed.
    attribute_error("FOO=\"\"\"", &[]);
    attribute_error("FOO=\"\\\"\"", &[]);
    // Empty quoted-string is allowed.
    attribute_ok(r#"FOO="""#, &[("FOO", "\"\"")]);
    // Tabs inside quotes are allowed.
    attribute_ok("FOO=\"\t\"", &[("FOO", "\"\t\"")]);
}

/// `AttributeMap::Fill` with a map over `storage`.
fn run_fill<'a>(
    storage: &mut [AttributeEntry<'a>],
    iter: &mut AttributeListIterator<'a>,
) -> Result<AttributeItem<'a>, ParseStatus> {
    AttributeMap::new(storage).fill(iter)
}

fn stored<'a>(storage: &[AttributeEntry<'a>], index: usize) -> Option<&'a [u8]> {
    storage[index].1.map(|value| value.str())
}

#[test]
fn attribute_map() {
    let make_iter = |text: &'static str| AttributeListIterator::new(source(text));

    // Test that AttributeMap fills all entries.
    {
        let mut storage = AttributeMap::make_storage(&["BAR", "BAZ", "FOO"]);
        let mut iter = make_iter("FOO=foo,BAR=bar,BAZ=baz");
        let result = run_fill(&mut storage, &mut iter);
        assert_eq!(
            code_of(&result.expect_err("end")),
            Some(ParseStatusCode::ReachedEOF)
        );
        assert_eq!(stored(&storage, 0), Some(&b"bar"[..]));
        assert_eq!(stored(&storage, 1), Some(&b"baz"[..]));
        assert_eq!(stored(&storage, 2), Some(&b"foo"[..]));
    }
    // Test that AttributeMap doesn't touch missing entries.
    {
        let mut storage = AttributeMap::make_storage(&["CAR", "CAZ", "COO", "GOO"]);
        let mut iter = make_iter("COO=coo,CAR=car,CAZ=caz");
        let result = run_fill(&mut storage, &mut iter);
        assert_eq!(
            code_of(&result.expect_err("end")),
            Some(ParseStatusCode::ReachedEOF)
        );
        assert_eq!(stored(&storage, 0), Some(&b"car"[..]));
        assert_eq!(stored(&storage, 1), Some(&b"caz"[..]));
        assert_eq!(stored(&storage, 2), Some(&b"coo"[..]));
        assert_eq!(stored(&storage, 3), None);
    }
    // Test that attribute map returns unexpected entries.
    {
        let mut storage = AttributeMap::make_storage(&["DAR", "DAZ", "DOO"]);
        let mut iter = make_iter("DOO=doo,GOO=goo,DAR=dar,DAZ=daz,");
        let item = run_fill(&mut storage, &mut iter).expect("GOO is not in the map");
        assert_eq!(item.name.str(), b"GOO");
        assert_eq!(item.value.str(), b"goo");
        assert_eq!(stored(&storage, 0), None);
        assert_eq!(stored(&storage, 1), None);
        assert_eq!(stored(&storage, 2), Some(&b"doo"[..]));

        let result = run_fill(&mut storage, &mut iter);
        assert_eq!(
            code_of(&result.expect_err("end")),
            Some(ParseStatusCode::ReachedEOF)
        );
        assert_eq!(stored(&storage, 0), Some(&b"dar"[..]));
        assert_eq!(stored(&storage, 1), Some(&b"daz"[..]));
        assert_eq!(stored(&storage, 2), Some(&b"doo"[..]));
    }
    // Test that the attribute map handles duplicate entries.
    {
        let mut storage = AttributeMap::make_storage(&["EAR", "EAZ", "EOO"]);
        let mut iter = make_iter("EOO=eoo,EAR=ear,EOO=eoo2,EAZ=eaz,");
        let result = run_fill(&mut storage, &mut iter);
        assert_eq!(
            code_of(&result.expect_err("duplicate")),
            Some(ParseStatusCode::AttributeListHasDuplicateNames)
        );
        assert_eq!(stored(&storage, 0), Some(&b"ear"[..]));
        assert_eq!(stored(&storage, 1), None);
        assert_eq!(stored(&storage, 2), Some(&b"eoo"[..]));

        // Calling again should result in the same error.
        let result = run_fill(&mut storage, &mut iter);
        assert_eq!(
            code_of(&result.expect_err("duplicate")),
            Some(ParseStatusCode::AttributeListHasDuplicateNames)
        );
        assert_eq!(stored(&storage, 0), Some(&b"ear"[..]));
        assert_eq!(stored(&storage, 1), None);
        assert_eq!(stored(&storage, 2), Some(&b"eoo"[..]));
    }
    // Test that the attribute map forwards errors to the caller.
    {
        let mut storage = AttributeMap::make_storage(&["FAR", "FAZ", "FOO"]);
        let mut iter = make_iter("FOO=foo,FAR=\"far,FAZ=faz,");
        let result = run_fill(&mut storage, &mut iter);
        assert_eq!(
            code_of(&result.expect_err("malformed")),
            Some(ParseStatusCode::MalformedAttributeList)
        );
        assert_eq!(stored(&storage, 0), None);
        assert_eq!(stored(&storage, 1), None);
        assert_eq!(stored(&storage, 2), Some(&b"foo"[..]));

        // Calling again should return same error.
        let result = run_fill(&mut storage, &mut iter);
        assert_eq!(
            code_of(&result.expect_err("malformed")),
            Some(ParseStatusCode::MalformedAttributeList)
        );
        assert_eq!(stored(&storage, 0), None);
        assert_eq!(stored(&storage, 1), None);
        assert_eq!(stored(&storage, 2), Some(&b"foo"[..]));
    }
}

#[test]
fn parse_variable_name() {
    let ok_test = |input: &str| {
        let name = VariableName::parse(source(input)).expect(input);
        assert_eq!(name.get_name(), input.as_bytes(), "{input}");
    };
    let error_test = |input: &str| {
        let error = VariableName::parse(source(input)).expect_err(input);
        assert_eq!(
            code_of(&error),
            Some(ParseStatusCode::MalformedVariableName),
            "{input}"
        );
    };

    // Variable names may not be empty.
    error_test("");
    // Variable names may not have whitespace.
    error_test(" Hello");
    error_test("He llo");
    error_test("Hello ");
    // Variable names may not have characters outside the allowed set.
    error_test("He*llo");
    error_test("!Hello");
    error_test("He$o");
    error_test("He=o");
    // Test some valid variable names.
    ok_test("Hello");
    ok_test("HE-LLO");
    ok_test("__H3LL0__");
    ok_test("12345");
    ok_test("-1_2-3_4-5_");
    ok_test("______-___-__---");
}

#[test]
fn parse_quoted_string_without_substitution() {
    let ok_test = |input: &str, allow_empty: bool, expected: &str| {
        let out =
            crate::types::parse_quoted_string_without_substitution(source(input), allow_empty)
                .expect(input);
        assert_eq!(out.str(), expected.as_bytes(), "{input}");
    };
    let error_test = |input: &str, allow_empty: bool| {
        let error =
            crate::types::parse_quoted_string_without_substitution(source(input), allow_empty)
                .expect_err(input);
        assert_eq!(
            code_of(&error),
            Some(ParseStatusCode::FailedToParseQuotedString),
            "{input}"
        );
    };

    // Test some basic examples.
    ok_test("\"a\"", false, "a");
    ok_test("\" \"", false, " ");
    ok_test("\"Hello, world!\"", false, "Hello, world!");
    // Empty output string is not allowed by default.
    error_test("\"\"", false);
    ok_test("\"\"", true, "");
    // Interior quotes are not checked by this function.
    ok_test("\"Hello, \"World!\"\"", false, "Hello, \"World!\"");
    // Variables are not substituted by this function, and do not trigger an error.
    ok_test("\"Hello, {$WORLD}\"", false, "Hello, {$WORLD}");
    // Single-quoted string is not allowed.
    error_test("''", false);
    error_test("' '", false);
    error_test("'Hello, world!'", false);
    // Missing leading/trailing quote is not allowed.
    error_test("\"", false);
    error_test("\" ", false);
    error_test(" \"", false);
    error_test("\"Hello, world!", false);
    error_test("Hello, world!\"", false);
    // Empty input string is not allowed.
    error_test("", false);
}

#[test]
fn parse_quoted_string() {
    let mut dict = VariableDictionary::new();
    assert!(dict.insert(var("FOO"), b"bar".to_vec()));
    assert!(dict.insert(var("BAZ"), b"foo".to_vec()));
    assert!(dict.insert(var("EMPTY"), Vec::new()));

    let ok_test = |input: &str, allow_empty: bool, expected: &str| {
        let mut sub_buffer = SubstitutionBuffer::new();
        let out =
            crate::types::parse_quoted_string(source(input), &dict, &mut sub_buffer, allow_empty)
                .expect(input);
        assert_eq!(out.str(), expected.as_bytes(), "{input}");
    };
    let error_test = |input: &str, allow_empty: bool, expected: ParseStatusCode| {
        let mut sub_buffer = SubstitutionBuffer::new();
        let out =
            crate::types::parse_quoted_string(source(input), &dict, &mut sub_buffer, allow_empty)
                .expect_err(input);
        assert_eq!(code_of(&out), Some(expected), "{input}");
    };
    let quoted = ParseStatusCode::FailedToParseQuotedString;

    // Test some basic examples.
    ok_test("\"a\"", false, "a");
    ok_test("\" \"", false, " ");
    ok_test("\"Hello, world!\"", false, "Hello, world!");
    // Empty output string is not allowed by default (before or after variable
    // substitution).
    error_test("\"\"", false, quoted);
    ok_test("\"\"", true, "");
    error_test("\"{$EMPTY}\"", false, quoted);
    ok_test("\"{$EMPTY}\"", true, "");
    // Interior quotes are not checked by this function.
    ok_test("\"Hello, \"World!\"\"", false, "Hello, \"World!\"");
    // Variables are substituted by this function.
    ok_test("\"Hello, {$FOO}\"", false, "Hello, bar");
    ok_test("\"Hello, {$BAZ}\"", false, "Hello, foo");
    error_test(
        "\"Hello, {$foo}\"",
        false,
        ParseStatusCode::VariableUndefined,
    );
    // Single-quoted string is not allowed.
    error_test("''", false, quoted);
    error_test("' '", false, quoted);
    error_test("'Hello, world!'", false, quoted);
    // Missing leading/trailing quote is not allowed.
    error_test("\"", false, quoted);
    error_test("\" ", false, quoted);
    error_test(" \"", false, quoted);
    error_test("\"Hello, world!", false, quoted);
    error_test("Hello, world!\"", false, quoted);
    // Empty input string is not allowed.
    error_test("", false, quoted);
}

#[test]
fn parse_decimal_resolution() {
    let error_test = |input: &str| {
        let error = DecimalResolution::parse(resolved(input)).expect_err(input);
        assert_eq!(
            code_of(&error),
            Some(ParseStatusCode::FailedToParseDecimalResolution),
            "{input}"
        );
    };
    let ok_test = |input: &str, width: DecimalInteger, height: DecimalInteger| {
        let value = DecimalResolution::parse(resolved(input)).expect(input);
        assert_eq!(value.width, width, "{input}");
        assert_eq!(value.height, height, "{input}");
    };

    // Empty string is not allowed.
    error_test("");
    // Decimal-resolution must have a single lower-case 'x' between two
    // DecimalIntegers.
    error_test("123");
    error_test("123X456");
    error_test("123*456");
    error_test("123x");
    error_test("x456");
    error_test("123x456x");
    error_test("x123x456");
    error_test("x123x456x");
    error_test("0X123");
    // Decimal-resolutions may not be quoted.
    error_test("'123x456'");
    error_test("\"123x456\"");
    // Decimal-resolutions may not be negative.
    error_test("-123x456");
    error_test("123x-456");
    error_test("-123x-456");
    error_test("-0x456");
    // Decimal-integers may not contain junk or leading/trailing spaces.
    error_test("12.3x456");
    error_test("  123x456");
    error_test("123 x456");
    error_test("123x456 ");
    error_test("123x 456");
    // Decimal-integers may not exceed 20 characters.
    error_test("000000000000000000001x456");
    error_test("123x000000000000000000001");
    // Test some valid inputs.
    ok_test("00000000000000000001x456", 1, 456);
    ok_test("0x0", 0, 0);
    ok_test("1x1", 1, 1);
    ok_test("123x456", 123, 456);
    ok_test("123x0", 123, 0);
    ok_test("0x123", 0, 123);
    // Test max supported value.
    ok_test(
        "18446744073709551615x18446744073709551615",
        18446744073709551615,
        18446744073709551615,
    );
    error_test("18446744073709551616x18446744073709551616");
}

#[test]
fn decimal_resolution_szudzik() {
    let mut values = std::collections::BTreeSet::new();
    for x in 0..10 {
        for y in 0..10 {
            let res = DecimalResolution {
                width: x,
                height: y,
            };
            values.insert(res.szudzik());
        }
    }
    assert_eq!(values.len(), 100);
}

#[test]
fn parse_byte_range_expression() {
    let error_test = |input: &str| {
        let error = ByteRangeExpression::parse(resolved(input)).expect_err(input);
        assert_eq!(
            code_of(&error),
            Some(ParseStatusCode::FailedToParseByteRange),
            "{input}"
        );
    };
    let ok_test = |input: &str, length: DecimalInteger, offset: Option<DecimalInteger>| {
        let value = ByteRangeExpression::parse(resolved(input)).expect(input);
        assert_eq!(value.length, length, "{input}");
        assert_eq!(value.offset, offset, "{input}");
    };

    // Empty string is not allowed.
    error_test("");
    // Length must be a valid DecimalInteger.
    error_test("-1");
    error_test(" 1");
    error_test("1 ");
    error_test(" 1 ");
    error_test("1.2");
    error_test("one");
    error_test("{$length}");
    error_test("@34");
    // Offset must be a valid DecimalInteger.
    error_test("12@");
    error_test("12@-3");
    error_test("12@ 3");
    error_test("12@3 ");
    error_test("12@ 3 ");
    error_test("12@3.4");
    error_test("12@three");
    error_test("12@{$offset}");
    error_test("12@34@");
    // ByteRange may not be quoted.
    error_test("'12@34'");
    error_test("\"12@34\"");
    // Test some valid inputs.
    ok_test("0", 0, None);
    ok_test("12", 12, None);
    ok_test("12@0", 12, Some(0));
    ok_test("12@34", 12, Some(34));
    ok_test("0@34", 0, Some(34));
    ok_test("0@0", 0, Some(0));
    // Test max supported values. These are valid ByteRangeExpressions, but not
    // necessarily valid ByteRanges.
    ok_test("18446744073709551615@0", 18446744073709551615, Some(0));
    error_test("18446744073709551616@0");
    ok_test("0@18446744073709551615", 0, Some(18446744073709551615));
    error_test("0@18446744073709551616");
    ok_test(
        "18446744073709551615@18446744073709551615",
        18446744073709551615,
        Some(18446744073709551615),
    );
    error_test("18446744073709551616@18446744073709551615");
    error_test("18446744073709551615@18446744073709551616");
    error_test("18446744073709551616@18446744073709551616");
}

#[test]
fn validate_byte_range() {
    let ok_test = |length: DecimalInteger, offset: DecimalInteger| {
        assert!(
            ByteRange::validate(length, offset).is_some(),
            "{length}@{offset}"
        );
    };
    let error_test = |length: DecimalInteger, offset: DecimalInteger| {
        assert!(
            ByteRange::validate(length, offset).is_none(),
            "{length}@{offset}"
        );
    };

    // Any non-empty range where `ByteRange::GetEnd()` doesn't overflow
    // `DecimalInteger` is valid.
    ok_test(1, 1);
    ok_test(1, 0);
    // Empty range is not allowed.
    error_test(0, 0);
    error_test(0, 1);
    error_test(0, 18446744073709551615);
    // Overflowing range is not allowed.
    ok_test(18446744073709551615, 0);
    error_test(18446744073709551615, 1);
    error_test(1, 18446744073709551615);
    error_test(18446744073709551615, 18446744073709551615);
    error_test(9223372036854775808, 9223372036854775808);
    ok_test(9223372036854775808, 9223372036854775807);
    ok_test(9223372036854775807, 9223372036854775808);
}

#[test]
fn parse_stable_id() {
    let ok_test = |x: &str| {
        let value = StableId::parse(resolved(x)).expect(x);
        assert_eq!(value.as_str(), x);
    };
    let error_test = |x: &str| {
        let error = StableId::parse(resolved(x)).expect_err(x);
        assert_eq!(
            code_of(&error),
            Some(ParseStatusCode::FailedToParseStableId),
            "{x}"
        );
    };

    // StableId may not be empty.
    error_test("");
    // StableId may not contain whitespace.
    error_test("hello world");
    error_test(" world");
    error_test("world ");
    error_test("hello\tworld");
    // StableId may not contain certain characters.
    error_test("hello&world");
    error_test("hello*world");
    error_test("hello,world");
    ok_test("hello_world");
    ok_test("HELLO_WORLD");
    ok_test("HELLO_WORLD123");
    ok_test("123HELLO/WORLD");
    ok_test("HELLO=WORLD");
    ok_test("H3Llo.World");
    ok_test("-/HELLO+World");
}

#[test]
fn parse_instream_id() {
    let ok_test = |x: &str, expected_type: InstreamIdType, number: u8| {
        let value = InstreamId::parse(resolved(x)).expect(x);
        assert_eq!(value.get_type(), expected_type, "{x}");
        assert_eq!(value.get_number(), number, "{x}");
    };
    let error_test = |x: &str| {
        let error = InstreamId::parse(resolved(x)).expect_err(x);
        assert_eq!(
            code_of(&error),
            Some(ParseStatusCode::FailedToParseInstreamId),
            "{x}"
        );
    };

    // InstreamId may not be empty.
    error_test("");
    // InstreamId is case-sensitive.
    error_test("cc1");
    error_test("Cc1");
    error_test("cC1");
    error_test("service1");
    error_test("Service1");
    // InstreamId may not contain spaces.
    error_test(" CC1");
    error_test("CC1 ");
    error_test("CC 1");
    error_test(" SERVICE1");
    error_test("SERVICE1 ");
    error_test("SERVICE 1");
    // Min/Max allowed value depends on type.
    error_test("CC0");
    error_test("CC-1");
    error_test("CC1.5");
    error_test("CC5");
    error_test("SERVICE0");
    error_test("SERVICE-1");
    error_test("SERVICE1.5");
    error_test("SERVICE64");
    // Test some valid inputs.
    ok_test("CC1", InstreamIdType::Cc, 1);
    ok_test("CC4", InstreamIdType::Cc, 4);
    ok_test("SERVICE1", InstreamIdType::Service, 1);
    ok_test("SERVICE63", InstreamIdType::Service, 63);
}

#[test]
fn parse_audio_channels() {
    let ok_test = |input: &str, max_channels: DecimalInteger, identifiers: &[&str]| {
        let value = AudioChannels::parse(resolved(input)).expect(input);
        assert_eq!(value.get_max_channels(), max_channels, "{input}");
        let expected: Vec<String> = identifiers.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(
            value.get_audio_coding_identifiers(),
            expected.as_slice(),
            "{input}"
        );
    };
    let error_test = |input: &str| {
        let error = AudioChannels::parse(resolved(input)).expect_err(input);
        assert_eq!(
            code_of(&error),
            Some(ParseStatusCode::FailedToParseAudioChannels),
            "{input}"
        );
    };

    // First parameter must be a valid DecimalInteger.
    error_test("");
    error_test("/");
    error_test("-1");
    error_test("-1/");
    error_test("/1");
    error_test("/FOO");
    error_test("1.5");
    ok_test("1", 1, &[]);
    ok_test("0", 0, &[]);
    ok_test("2/", 2, &[]);
    ok_test("99/", 99, &[]);
    // Second parameter must be a valid list of audio coding identifiers.
    error_test("2/foo");
    error_test("2/+");
    error_test("2/,");
    error_test("2/FOO,,");
    ok_test("2/FOO", 2, &["FOO"]);
    ok_test("2/FOO,", 2, &["FOO"]);
    ok_test("2/FOO,BAR", 2, &["FOO", "BAR"]);
    ok_test("2/FOO-BAR,8AZ", 2, &["FOO-BAR", "8AZ"]);
    ok_test("2/-", 2, &["-"]);
    // Additional parameters are ignored.
    ok_test("2//19090zz**-0/", 2, &[]);
    ok_test("2/FOO/19090zz**-0", 2, &["FOO"]);
}

/// `HexErrorTest<bits>`.
fn hex_error<const BITS: u32>(input: &str, extrapolate: bool, has_prefix: bool) {
    let error = HexRepr::<BITS>::parse(resolved(input), extrapolate, has_prefix).expect_err(input);
    assert_eq!(
        code_of(&error),
        Some(ParseStatusCode::FailedToParseHexadecimalString),
        "{input}"
    );
}

/// `HexParseOk<bits>`.
fn hex_ok<const BITS: u32>(input: &str, extrapolate: bool, has_prefix: bool) -> Vec<u64> {
    HexRepr::<BITS>::parse(resolved(input), extrapolate, has_prefix).expect(input)
}

#[test]
fn hex_invalid_chars() {
    hex_error::<8>("q", false, true);
    hex_error::<8>("", false, true);
    hex_error::<8>("x", false, true);
    hex_error::<8>("~", false, true);
    hex_error::<8>("\u{c1}", false, true);
}

#[test]
fn hex_prefix_flag() {
    hex_error::<8>("ff", false, true);
    assert_eq!(hex_ok::<8>("12", false, false), vec![0x12]);
}

#[test]
fn hex_caps_lower_case() {
    assert_eq!(hex_ok::<8>("0x1f", false, true), vec![0x1f]);
    assert_eq!(hex_ok::<8>("0x1F", false, true), vec![0x1f]);
}

#[test]
fn hex_extrapolate_zero() {
    hex_error::<8>("0xf", false, true);
    assert_eq!(hex_ok::<8>("0xF", true, true), vec![0x0f]);
    // Extrapolate leading zeros and no prefix.
    assert_eq!(hex_ok::<8>("F", true, false), vec![0x0f]);
}

#[test]
fn hex_too_long() {
    hex_error::<8>("0x123", false, true);
}

#[test]
fn hex16() {
    assert_eq!(hex_ok::<16>("0x1234", false, true), vec![0x1234]);
}

#[test]
fn hex32() {
    assert_eq!(hex_ok::<32>("0x12345678", false, true), vec![0x1234_5678]);
}

#[test]
fn hex64() {
    assert_eq!(
        hex_ok::<64>("0x1234567812345678", false, true),
        vec![0x1234_5678_1234_5678]
    );
}

#[test]
fn hex_unpack() {
    // The units of 24 bits are bytes, and those of 48 bits are 16-bit words.
    assert_eq!(
        hex_ok::<24>("0x123456", false, true),
        vec![0x12, 0x34, 0x56]
    );
    assert_eq!(
        hex_ok::<48>("0x123456", true, true),
        vec![0x0000, 0x0012, 0x3456]
    );
}
