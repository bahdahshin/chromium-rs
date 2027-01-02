// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/onc/variable_expander.h` and `.cc`.
//!
//! The strings are byte strings (`Vec<u8>`), as `std::string` is in the C++.
//! Positions and counts of `${name,pos,count}` are byte positions.

use std::collections::BTreeMap;

use chromium_base::strings::string_to_int;
use chromium_base::value::Value;

/// `base::TRIM_WHITESPACE` on a `std::string`: the six ASCII whitespace bytes.
fn trim_whitespace(bytes: &[u8]) -> &[u8] {
    let is_space = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r');
    let start = bytes
        .iter()
        .position(|b| !is_space(b))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| !is_space(b))
        .map_or(start, |last| last + 1);
    bytes.get(start..end).unwrap_or_default()
}

/// `base::StringToSizeT`. Only a `+` sign is accepted, no whitespace.
fn parse_size(bytes: &[u8]) -> Option<usize> {
    string_to_int(std::str::from_utf8(bytes).ok()?)
}

/// `ParseRange`: parses the `,pos,count` part of `${name,pos,count}`. The
/// result is `(start, count)` with the C++ defaults `0` and `npos` for the
/// parts that are missing.
fn parse_range(range: &[u8]) -> Option<(usize, usize)> {
    let parts: Vec<&[u8]> = range.split(|&b| b == b',').map(trim_whitespace).collect();
    // Splitting always gives at least one part.
    if !parts.first()?.is_empty() {
        return None;
    }
    let mut start = 0;
    let mut count = usize::MAX;
    if let Some(part) = parts.get(1) {
        start = parse_size(part)?;
    }
    if let Some(part) = parts.get(2) {
        count = parse_size(part)?;
    }
    if parts.len() > 3 {
        return None;
    }
    Some((start, count))
}

/// Finds `needle` in `haystack` at or after `from`.
fn find_from(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let tail = haystack.get(from..)?;
    tail.windows(needle.len())
        .position(|window| window == needle)
        .map(|pos| pos + from)
}

/// `Expand`: replaces every `${variable_name...}` in `str`.
fn expand(variable_name: &[u8], replacement: &[u8], str: &mut Vec<u8>) -> bool {
    let mut token = b"${".to_vec();
    token.extend_from_slice(variable_name);
    let mut token_start = 0;
    let mut no_error = true;
    let mut count = 0;
    while let Some(found) = find_from(str, &token, token_start) {
        token_start = found;
        // Exit if the token is found too often.
        count += 1;
        if count > 100 {
            no_error = false;
            break;
        }
        // Find the closing brace.
        let range_start = token_start + token.len();
        let Some(range_end) = find_from(str, b"}", range_start) else {
            token_start += 1;
            no_error = false;
            continue;
        };
        // Full variable, e.g. ${machine_name} or ${machine_name,8,3}.
        let full_len = range_end + 1 - token_start;

        // Determine if the variable defines a range, e.g. ${machine_name,8,3}.
        let mut replacement_start = 0;
        let mut replacement_count = usize::MAX;
        if range_end > range_start {
            let Some(range) = str.get(range_start..range_end) else {
                token_start += full_len;
                no_error = false;
                continue;
            };
            match parse_range(range) {
                Some((start, count)) => {
                    replacement_start = start;
                    replacement_count = count;
                }
                None => {
                    token_start += full_len;
                    no_error = false;
                    continue;
                }
            }
        }

        // `std::string_view::substr` clamps both the position and the count.
        let begin = replacement_start.min(replacement.len());
        let end = begin
            .saturating_add(replacement_count)
            .min(replacement.len());
        let replacement_part = replacement.get(begin..end).unwrap_or_default();

        // The token at `token_start` is the whole `${...}` found above, so
        // replacing it in place is the C++ ReplaceFirstSubstringAfterOffset.
        str.splice(
            token_start..token_start + full_len,
            replacement_part.iter().copied(),
        );
        // Do not scan the replacement again: it may contain the token.
        token_start += replacement_part.len();
    }
    no_error
}

/// `chromeos::VariableExpander`.
pub struct VariableExpander {
    /// Maps variable -> value, in the order of the C++ `flat_map`.
    variables: BTreeMap<String, String>,
}

impl VariableExpander {
    /// Takes a map of variables to values.
    pub fn new(variables: BTreeMap<String, String>) -> Self {
        Self { variables }
    }

    /// Expands all variables in `str`. Returns `true` if no error has
    /// occurred. Returns `false` if at least one variable was malformed and
    /// could not be expanded; the good ones are still expanded.
    pub fn expand_string(&self, str: &mut Vec<u8>) -> bool {
        let mut no_error = true;
        for (name, value) in &self.variables {
            no_error &= expand(name.as_bytes(), value.as_bytes(), str);
        }
        no_error
    }

    /// Calls [`Self::expand_string`] on every string contained in `value`,
    /// recursively. Returns `true` if no error has occurred.
    ///
    /// A string whose expansion is not valid UTF-8 (a `${name,pos,count}` can
    /// cut a multi-byte character of a value) is left unchanged, and the
    /// result is `false`. `base::Value` strings are kept as `String` here.
    pub fn expand_value(&self, value: &mut Value) -> bool {
        let mut no_error = true;
        match value {
            Value::String(text) => {
                let mut bytes = text.as_bytes().to_vec();
                no_error &= self.expand_string(&mut bytes);
                match String::from_utf8(bytes) {
                    Ok(expanded) => *text = expanded,
                    Err(_) => no_error = false,
                }
            }
            Value::Dict(dict) => {
                for child in dict.values_mut() {
                    no_error &= self.expand_value(child);
                }
            }
            Value::List(list) => {
                for child in list.iter_mut() {
                    no_error &= self.expand_value(child);
                }
            }
            Value::Null | Value::Bool(_) | Value::Int(_) | Value::Double(_) => {}
        }
        no_error
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expander(pairs: &[(&str, &str)]) -> VariableExpander {
        VariableExpander::new(
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        )
    }

    /// Runs `expand_string` on `input` and returns the result and the output.
    fn run(expander: &VariableExpander, input: &str) -> (bool, Vec<u8>) {
        let mut str = input.as_bytes().to_vec();
        let ok = expander.expand_string(&mut str);
        (ok, str)
    }

    #[test]
    fn does_nothing_without_variables() {
        let e = expander(&[("machine_name", "chromebook")]);
        let (ok, str) = run(&e, "String without variable");
        assert!(ok);
        assert_eq!(str.as_slice(), b"String without variable");
    }

    #[test]
    fn expands_full_variables() {
        let e = expander(&[("machine_name", "chromebook")]);
        let (ok, str) = run(&e, "${machine_name}");
        assert!(ok);
        assert_eq!(str.as_slice(), b"chromebook");
    }

    #[test]
    fn expands_substrings_with_pos() {
        let e = expander(&[("machine_name", "chromebook")]);
        let (ok, str) = run(&e, "${machine_name,6}");
        assert!(ok);
        assert_eq!(str.as_slice(), b"book");
    }

    #[test]
    fn expands_substrings_with_pos_and_count() {
        let e = expander(&[("machine_name", "chromebook")]);
        let (ok, str) = run(&e, "${machine_name,3,5}");
        assert!(ok);
        assert_eq!(str.as_slice(), b"omebo");
    }

    #[test]
    fn expands_multiple_variables() {
        let e = expander(&[("machine_name", "chromebook")]);
        let (ok, str) = run(&e, "I run ${machine_name,0,6} on my ${machine_name}");
        assert!(ok);
        assert_eq!(str.as_slice(), b"I run chrome on my chromebook");
    }

    #[test]
    fn expands_all_the_good_variables() {
        let e = expander(&[("machine_name", "chromebook")]);
        let (ok, str) = run(&e, "I run ${machine_nameBAD} on my ${machine_name}");
        assert!(!ok);
        assert_eq!(str.as_slice(), b"I run ${machine_nameBAD} on my chromebook");
    }

    #[test]
    fn expands_different_variables() {
        let e = expander(&[("food", "bananas"), ("sauce", "bbq")]);
        let (ok, str) = run(&e, "I like to eat ${food} with ${sauce} sauce");
        assert!(ok);
        assert_eq!(str.as_slice(), b"I like to eat bananas with bbq sauce");
    }

    #[test]
    fn expands_empty_if_pos_too_large() {
        let e = expander(&[("machine_name", "chromebook")]);
        let (ok, str) = run(&e, "${machine_name,20}");
        assert!(ok);
        assert_eq!(str.as_slice(), b"");
    }

    #[test]
    fn expands_full_if_count_too_large() {
        let e = expander(&[("machine_name", "chromebook")]);
        let (ok, str) = run(&e, "${machine_name,6,20}");
        assert!(ok);
        assert_eq!(str.as_slice(), b"book");
    }

    #[test]
    fn fails_if_pos_is_negative() {
        let e = expander(&[("machine_name", "chromebook")]);
        let (ok, str) = run(&e, "${machine_name,-3,10}");
        assert!(!ok);
        assert_eq!(str.as_slice(), b"${machine_name,-3,10}");
    }

    #[test]
    fn fails_if_count_is_negative() {
        let e = expander(&[("machine_name", "chromebook")]);
        let (ok, str) = run(&e, "${machine_name,2,-3}");
        assert!(!ok);
        assert_eq!(str.as_slice(), b"${machine_name,2,-3}");
    }

    #[test]
    fn ignores_whitespace() {
        let e = expander(&[("machine_name", "chromebook")]);
        let (ok, str) = run(&e, "${machine_name , 2 ,   4 }");
        assert!(ok);
        assert_eq!(str.as_slice(), b"rome");
    }

    #[test]
    fn fails_on_invalid_range() {
        let e = expander(&[("machine_name", "chromebook")]);
        let (ok, str) = run(&e, "${machine_name,2-wo,4$$our}");
        assert!(!ok);
        assert_eq!(str.as_slice(), b"${machine_name,2-wo,4$$our}");
    }

    #[test]
    fn fails_if_token_has_postfix() {
        let e = expander(&[("machine_name", "chromebook")]);
        let (ok, str) = run(&e, "${machine_namePOSTFIX}");
        assert!(!ok);
        assert_eq!(str.as_slice(), b"${machine_namePOSTFIX}");
    }

    #[test]
    fn does_not_recurse() {
        let e = expander(&[("machine_name", "${machine_name}${machine_name}")]);
        let (ok, str) = run(&e, "${machine_name}${machine_name}");
        assert!(ok);
        assert_eq!(
            str.as_slice(),
            b"${machine_name}${machine_name}${machine_name}${machine_name}"
        );
    }

    #[test]
    fn edge_cases() {
        let e = expander(&[("machine_name", "XXX")]);
        let (ok, str) = run(&e, "$${${ma${${machine_name${machine_name}}}${machine_name");
        assert!(!ok);
        assert_eq!(
            str.as_slice(),
            b"$${${ma${${machine_name${machine_name}}}${machine_name"
        );
    }

    #[test]
    fn expands_bytes_that_are_not_utf8() {
        let e = expander(&[("name", "x")]);
        let mut str = b"\xff${name}\xfe".to_vec();
        assert!(e.expand_string(&mut str));
        assert_eq!(str.as_slice(), b"\xffx\xfe");
    }

    #[test]
    fn expand_value_succeeds() {
        let mut root = Value::Dict(Default::default());
        let list = Value::List(vec![
            Value::Int(123),
            Value::String("${machine_name}".to_string()),
            Value::Bool(true),
        ]);
        if let Some(dict) = root.as_dict_mut() {
            dict.insert("list".to_string(), list);
            dict.insert("str".to_string(), Value::String("${machine_name}".into()));
            dict.insert("double".to_string(), Value::Double(123.45));
        }
        let e = expander(&[("machine_name", "chromebook")]);
        assert!(e.expand_value(&mut root));
        let Some(dict) = root.as_dict() else {
            panic!("root is not a dictionary");
        };
        let Some(Value::List(expanded_list)) = dict.get("list") else {
            panic!("list is missing");
        };
        assert_eq!(expanded_list.first(), Some(&Value::Int(123)));
        assert_eq!(
            expanded_list.get(1),
            Some(&Value::String("chromebook".into()))
        );
        assert_eq!(expanded_list.get(2), Some(&Value::Bool(true)));
        assert_eq!(dict.get("str"), Some(&Value::String("chromebook".into())));
        assert_eq!(dict.get("double").and_then(Value::as_double), Some(123.45));
    }

    #[test]
    fn expand_value_expands_only_good_variables() {
        let mut root = Value::Dict(Default::default());
        if let Some(dict) = root.as_dict_mut() {
            dict.insert(
                "str1".to_string(),
                Value::String("${machine_nameBAD}".into()),
            );
            dict.insert("str2".to_string(), Value::String("${machine_name}".into()));
        }
        let e = expander(&[("machine_name", "chromebook")]);
        assert!(!e.expand_value(&mut root));
        let Some(dict) = root.as_dict() else {
            panic!("root is not a dictionary");
        };
        assert_eq!(
            dict.get("str1"),
            Some(&Value::String("${machine_nameBAD}".into()))
        );
        assert_eq!(dict.get("str2"), Some(&Value::String("chromebook".into())));
    }
}
