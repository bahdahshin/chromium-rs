// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base/json/json_writer.h` and `json_writer.cc`: the JSON writer for
//! `base::Value`, with its options and its depth limit.

use chromium_base::value::Value;
use std::fmt::Write;

/// `json_internal::kAbsoluteMaxDepth`.
pub const ABSOLUTE_MAX_DEPTH: usize = 200;

/// `JsonOptions::OPTIONS_OMIT_BINARY_VALUES`. `chromium_base::value::Value`
/// has no binary type, so this flag has no effect.
pub const OPTIONS_OMIT_BINARY_VALUES: u32 = 1 << 0;
/// `JsonOptions::OPTIONS_OMIT_DOUBLE_TYPE_PRESERVATION`: whole doubles that fit
/// in an `i64` are written as integers.
pub const OPTIONS_OMIT_DOUBLE_TYPE_PRESERVATION: u32 = 1 << 1;
/// `JsonOptions::OPTIONS_PRETTY_PRINT`.
pub const OPTIONS_PRETTY_PRINT: u32 = 1 << 2;

/// `kPrettyPrintLineEnding` on Linux and ChromeOS.
const PRETTY_PRINT_LINE_ENDING: &str = "\n";

/// `JSONWriter::Write`: writes `node` into `json` without options. `json` is
/// overwritten. Returns false if the nesting is deeper than `max_depth`.
///
/// # Panics
///
/// Panics if `max_depth` is 0 or more than [`ABSOLUTE_MAX_DEPTH`], as the C++
/// `CHECK`s do.
pub fn write(node: &Value, json: &mut String, max_depth: usize) -> bool {
    write_with_options(node, 0, json, max_depth)
}

/// `JSONWriter::WriteWithOptions`: as [`write`], with `options`, a bitmask of
/// the `OPTIONS_` constants. On failure `json` keeps what was written before
/// the failure, as in C++.
///
/// # Panics
///
/// Panics if `max_depth` is 0 or more than [`ABSOLUTE_MAX_DEPTH`].
pub fn write_with_options(node: &Value, options: u32, json: &mut String, max_depth: usize) -> bool {
    assert!(max_depth > 0, "CHECK_GT(max_depth, 0u)");
    assert!(
        max_depth <= ABSOLUTE_MAX_DEPTH,
        "CHECK_LE(max_depth, kAbsoluteMaxDepth)"
    );
    json.clear();
    json.reserve(1024);

    // `max_depth` includes the top level of the JSON input, which is where
    // serialization starts. Subtract 1 to count the top level now.
    let mut writer = JsonWriter {
        omit_double_type_preservation: options & OPTIONS_OMIT_DOUBLE_TYPE_PRESERVATION != 0,
        pretty_print: options & OPTIONS_PRETTY_PRINT != 0,
        json,
    };
    let result = writer.build(node, 0, max_depth - 1);

    if options & OPTIONS_PRETTY_PRINT != 0 {
        writer.json.push_str(PRETTY_PRINT_LINE_ENDING);
    }
    result
}

/// `WriteJson`: returns the compact JSON of `node`, or `None` if the nesting is
/// deeper than `max_depth`.
///
/// # Panics
///
/// Panics if `max_depth` is 0 or more than [`ABSOLUTE_MAX_DEPTH`].
pub fn write_json(node: &Value, max_depth: usize) -> Option<String> {
    write_json_with_options(node, 0, max_depth)
}

/// `WriteJsonWithOptions`: returns the JSON of `node` formatted with `options`,
/// or `None` if the nesting is deeper than `max_depth`.
///
/// # Panics
///
/// Panics if `max_depth` is 0 or more than [`ABSOLUTE_MAX_DEPTH`].
pub fn write_json_with_options(node: &Value, options: u32, max_depth: usize) -> Option<String> {
    let mut result = String::new();
    write_with_options(node, options, &mut result, max_depth).then_some(result)
}

/// The state of one write, `JSONWriter`.
struct JsonWriter<'a> {
    omit_double_type_preservation: bool,
    pretty_print: bool,
    json: &'a mut String,
}

impl JsonWriter<'_> {
    /// `BuildJSONString`. Returns false if a list or dictionary is nested too
    /// deeply. The output is still written for the other members, as in C++.
    fn build(&mut self, node: &Value, indent_depth: usize, max_depth: usize) -> bool {
        match node {
            Value::Null => {
                self.json.push_str("null");
                true
            }
            Value::Bool(value) => {
                self.json.push_str(if *value { "true" } else { "false" });
                true
            }
            Value::Int(value) => {
                let _ = write!(self.json, "{value}");
                true
            }
            Value::Double(value) => {
                self.build_double(*value);
                true
            }
            Value::String(text) => {
                self.build_string(text);
                true
            }
            Value::Dict(dict) => self.build_dict(dict, indent_depth, max_depth),
            Value::List(list) => self.build_list(list, indent_depth, max_depth),
        }
    }

    fn build_double(&mut self, value: f64) {
        // `IsValueInRangeForNumericType<int64_t>`: the range is [-2^63, 2^63).
        const I64_LOW: f64 = -9_223_372_036_854_775_808.0;
        const I64_HIGH: f64 = 9_223_372_036_854_775_808.0;
        if self.omit_double_type_preservation
            && (I64_LOW..I64_HIGH).contains(&value)
            && value.floor() == value
        {
            let _ = write!(self.json, "{}", value as i64);
            return;
        }
        // The shortest form, which always has a '0' before a decimal point, so
        // the fix-ups of C++ for ".5" and "-.5" are not needed.
        let mut real = double_to_string(value);
        // Ensure that the number has a .0 if there's no decimal or 'e'. This
        // makes sure that when we read the JSON back, it's interpreted as a
        // real rather than an int.
        if !real.contains(['.', 'e', 'E']) {
            real.push_str(".0");
        }
        self.json.push_str(&real);
    }

    fn build_string(&mut self, text: &str) {
        // `EscapeJSONString` with quotes. `Value::to_json` of a string uses the
        // same escaping in `chromium_base`.
        self.json
            .push_str(&Value::String(text.to_owned()).to_json());
    }

    fn build_dict(
        &mut self,
        dict: &chromium_base::value::Dict,
        indent_depth: usize,
        max_depth: usize,
    ) -> bool {
        if max_depth == 0 {
            return false;
        }
        let max_depth = max_depth - 1;

        self.json.push('{');
        if self.pretty_print {
            self.json.push_str(PRETTY_PRINT_LINE_ENDING);
        }

        let mut first_value_has_been_output = false;
        let mut result = true;
        for (key, value) in dict {
            if first_value_has_been_output {
                self.json.push(',');
                if self.pretty_print {
                    self.json.push_str(PRETTY_PRINT_LINE_ENDING);
                }
            }

            if self.pretty_print {
                self.indent_line(indent_depth + 1);
            }

            self.build_string(key);
            self.json.push(':');
            if self.pretty_print {
                self.json.push(' ');
            }

            result &= self.build(value, indent_depth + 1, max_depth);
            first_value_has_been_output = true;
        }

        if self.pretty_print {
            if first_value_has_been_output {
                self.json.push_str(PRETTY_PRINT_LINE_ENDING);
            }
            self.indent_line(indent_depth);
        }

        self.json.push('}');
        result
    }

    fn build_list(&mut self, list: &[Value], indent_depth: usize, max_depth: usize) -> bool {
        if max_depth == 0 {
            return false;
        }
        let max_depth = max_depth - 1;

        self.json.push('[');
        if self.pretty_print {
            self.json.push(' ');
        }

        let mut first_value_has_been_output = false;
        let mut result = true;
        for value in list {
            if first_value_has_been_output {
                self.json.push(',');
                if self.pretty_print {
                    self.json.push(' ');
                }
            }

            result &= self.build(value, indent_depth, max_depth);
            first_value_has_been_output = true;
        }

        if self.pretty_print {
            self.json.push(' ');
        }
        self.json.push(']');
        result
    }

    /// `IndentLine`: three spaces for each level.
    fn indent_line(&mut self, depth: usize) {
        for _ in 0..depth * 3 {
            self.json.push(' ');
        }
    }
}

/// `base::NumberToString(double)`: the shortest form that reads back as the
/// same value, from `double_conversion` with `EMIT_POSITIVE_EXPONENT_SIGN`.
/// Fixed notation is used for exponents from -6 to 11, and exponential
/// notation otherwise. The value must be finite. Zero is "0" or "-0".
fn double_to_string(value: f64) -> String {
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }
    // `{:e}` without a precision gives the shortest digits that read back.
    let scientific = format!("{:e}", value.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let length = digits.len() as i32;

    let mut out = String::new();
    if value < 0.0 {
        out.push('-');
    }
    if (-6..12).contains(&exponent) {
        // The decimal point comes after `decimal_point` digits.
        let decimal_point = exponent + 1;
        if decimal_point <= 0 {
            out.push_str("0.");
            for _ in 0..-decimal_point {
                out.push('0');
            }
            out.push_str(&digits);
        } else if decimal_point >= length {
            out.push_str(&digits);
            for _ in 0..decimal_point - length {
                out.push('0');
            }
        } else {
            let (head, tail) = digits.split_at(decimal_point as usize);
            out.push_str(head);
            out.push('.');
            out.push_str(tail);
        }
    } else {
        let (first, rest) = digits.split_at(1);
        out.push_str(first);
        if !rest.is_empty() {
            out.push('.');
            out.push_str(rest);
        }
        out.push('e');
        if exponent < 0 {
            out.push('-');
        } else {
            out.push('+');
        }
        let _ = write!(out, "{}", exponent.unsigned_abs());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::{Dict, JsonOptions};

    fn dict(entries: Vec<(&str, Value)>) -> Value {
        Value::Dict(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect::<Dict>(),
        )
    }

    fn list(values: Vec<Value>) -> Value {
        Value::List(values)
    }

    #[test]
    fn basic_types() {
        assert_eq!(write_json(&Value::Null, 200).as_deref(), Some("null"));
        assert_eq!(write_json(&dict(vec![]), 200).as_deref(), Some("{}"));
        assert_eq!(write_json(&list(vec![]), 200).as_deref(), Some("[]"));
        assert_eq!(write_json(&Value::Int(42), 200).as_deref(), Some("42"));
        assert_eq!(write_json(&Value::Bool(true), 200).as_deref(), Some("true"));
        // Real values should always have a decimal or an 'e'.
        assert_eq!(write_json(&Value::Double(1.0), 200).as_deref(), Some("1.0"));
        // Real values in the range (-1, 1) must have leading zeros.
        assert_eq!(write_json(&Value::Double(0.2), 200).as_deref(), Some("0.2"));
        assert_eq!(
            write_json(&Value::Double(-0.8), 200).as_deref(),
            Some("-0.8")
        );
        assert_eq!(
            write_json(&Value::String("foo".into()), 200).as_deref(),
            Some("\"foo\"")
        );
    }

    #[test]
    fn nested_types() {
        let value = dict(vec![(
            "list",
            list(vec![
                dict(vec![("inner int", Value::Int(10))]),
                dict(vec![]),
                list(vec![]),
                Value::Bool(true),
            ]),
        )]);

        assert_eq!(
            write_json(&value, 200).as_deref(),
            Some("{\"list\":[{\"inner int\":10},{},[],true]}")
        );

        // The pretty-printer.
        assert_eq!(
            write_json_with_options(&value, OPTIONS_PRETTY_PRINT, 200).as_deref(),
            Some("{\n   \"list\": [ {\n      \"inner int\": 10\n   }, {\n   }, [  ], true ]\n}\n")
        );
    }

    #[test]
    fn keys_with_periods() {
        assert_eq!(
            write_json(
                &dict(vec![
                    ("a.b", Value::Int(3)),
                    ("c", Value::Int(2)),
                    ("d.e.f", dict(vec![("g.h.i.j", Value::Int(1))])),
                ]),
                200
            )
            .as_deref(),
            Some(r#"{"a.b":3,"c":2,"d.e.f":{"g.h.i.j":1}}"#)
        );

        // `SetByDottedPath("a.b", 2)` makes a nested dictionary, and `Set` adds
        // a key with a period in its name.
        assert_eq!(
            write_json(
                &dict(vec![
                    ("a", dict(vec![("b", Value::Int(2))])),
                    ("a.b", Value::Int(1)),
                ]),
                200
            )
            .as_deref(),
            Some(r#"{"a":{"b":2},"a.b":1}"#)
        );
    }

    #[test]
    fn doubles_as_ints() {
        assert_eq!(
            write_json_with_options(
                &Value::Double(1e10),
                OPTIONS_OMIT_DOUBLE_TYPE_PRESERVATION,
                200
            )
            .as_deref(),
            Some("10000000000")
        );
    }

    #[test]
    fn double_formats() {
        assert_eq!(double_to_string(1e10), "10000000000");
        assert_eq!(double_to_string(1e12), "1e+12");
        assert_eq!(double_to_string(1.5e-7), "1.5e-7");
        assert_eq!(double_to_string(0.000001), "0.000001");
        assert_eq!(double_to_string(-0.0), "-0");
        assert_eq!(double_to_string(123.25), "123.25");
        assert_eq!(double_to_string(-2.0), "-2");
    }

    #[test]
    fn stack_overflow() {
        // 100000 nested lists. Dropping them recursively could overflow the
        // stack, so they are taken apart in a loop.
        let mut deep = list(vec![]);
        for _ in 0..100000 {
            deep = list(vec![deep]);
        }

        assert_eq!(write_json(&deep, 200), None);
        assert_eq!(
            write_json_with_options(&deep, OPTIONS_PRETTY_PRINT, 200),
            None
        );

        let mut current = deep;
        while let Value::List(mut inner) = current {
            match inner.pop() {
                Some(next) => current = next,
                None => break,
            }
        }
    }

    #[test]
    fn test_max_depth_with_valid_nodes() {
        // Nesting up to the max depth - 1 can be read and written, as
        // JSONReader allows.
        let mut nested_json = String::new();
        for _ in 0..199 {
            let mut node = String::from("[");
            for j in 0..5 {
                node.push_str(&format!("{j},"));
            }
            nested_json.insert_str(0, &node);
            nested_json.push(']');
        }

        let value = Value::from_json_with(
            &nested_json,
            JsonOptions {
                trailing_commas: true,
                ..JsonOptions::default()
            },
        );
        let Some(value) = value else {
            panic!("the nested JSON should be read");
        };
        assert!(write_json(&value, 200).is_some());

        assert_eq!(write_json(&Value::Bool(true), 1).as_deref(), Some("true"));
        assert_eq!(write_json(&dict(vec![]), 1), None);
        assert_eq!(write_json(&list(vec![]), 1), None);
    }

    #[test]
    #[should_panic]
    fn invalid_max_depth_zero() {
        let _ = write_json(&Value::Bool(true), 0);
    }

    #[test]
    #[should_panic]
    fn invalid_max_depth_too_large() {
        let _ = write_json(&Value::Bool(true), ABSOLUTE_MAX_DEPTH + 1);
    }

    #[test]
    fn json_writer_write_success() {
        let mut output = String::new();
        assert!(write(
            &dict(vec![("key", Value::String("value".into()))]),
            &mut output,
            200
        ));
        assert_eq!(output, r#"{"key":"value"}"#);
    }

    #[test]
    fn json_writer_write_failure() {
        let mut output = String::new();
        assert!(!write(
            &dict(vec![("key", dict(vec![("nested-key", dict(vec![]))]))]),
            &mut output,
            1
        ));
    }

    #[test]
    fn json_writer_write_with_options_success() {
        let mut output = String::new();
        assert!(write_with_options(
            &dict(vec![("key", Value::String("value".into()))]),
            OPTIONS_PRETTY_PRINT,
            &mut output,
            200
        ));
        assert_eq!(output, "{\n   \"key\": \"value\"\n}\n");
    }

    #[test]
    fn json_writer_write_with_options_failure() {
        let mut output = String::new();
        assert!(!write_with_options(
            &dict(vec![("key", dict(vec![("nested-key", dict(vec![]))]))]),
            OPTIONS_PRETTY_PRINT,
            &mut output,
            1
        ));
    }
}
