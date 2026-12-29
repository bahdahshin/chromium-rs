// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/hls/variable_dictionary.{h,cc}`.
//!
//! The dictionary maps variable names to values. [`VariableDictionary::resolve`]
//! replaces the `{$name}` references in a string. The strings are bytes, as in
//! C++.

use std::collections::BTreeMap;

use crate::hls_parse_status::{ParseStatus, ParseStatusCode};
use crate::hls_source_string::{ResolvedSourceString, SourceString, SubstitutionState};
use crate::hls_types::VariableName;

/// `VariableDictionary::SubstitutionBuffer`: holds the strings that
/// [`VariableDictionary::resolve`] makes when a string has several variables.
#[derive(Debug, Default)]
pub struct SubstitutionBuffer {
    /// `strings_`. The C++ `std::list` keeps the strings in place; each `Vec`
    /// here does the same for its own bytes.
    strings: Vec<Vec<u8>>,
}

impl SubstitutionBuffer {
    /// `SubstitutionBuffer()`.
    pub fn new() -> Self {
        Self::default()
    }
}

/// The result of `GetNextVariable`: the text before the next reference, and
/// the variable with the text after it, if there is a reference.
struct GetNextVariableResult<'a> {
    /// `head`.
    head: SourceString<'a>,
    /// `tail`.
    tail: Option<(VariableName, SourceString<'a>)>,
}

/// Finds the first `needle` in `haystack` at or after `from`.
fn find_bytes(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let tail = haystack.get(from..)?;
    tail.windows(needle.len())
        .position(|window| window == needle)
        .map(|offset| offset + from)
}

/// `GetNextVariable`: finds the next valid `{$name}` in `input`. A reference
/// whose name is not valid is skipped.
fn get_next_variable(input: SourceString<'_>) -> GetNextVariableResult<'_> {
    let mut ref_start = find_bytes(input.str(), b"{$", 0);
    while let Some(start) = ref_start {
        let mut remaining_input = input;
        let head = remaining_input.consume(start);
        remaining_input.consume(2);
        let Some(ref_end) = remaining_input.str().iter().position(|&byte| byte == b'}') else {
            break;
        };
        let var_name_result = VariableName::parse(remaining_input.consume(ref_end));
        remaining_input.consume(1);
        if let Ok(var_name) = var_name_result {
            return GetNextVariableResult {
                head,
                tail: Some((var_name, remaining_input)),
            };
        }
        ref_start = find_bytes(input.str(), b"{$", start + 2);
    }
    GetNextVariableResult {
        head: input,
        tail: None,
    }
}

/// `media::hls::VariableDictionary`.
#[derive(Debug, Default)]
pub struct VariableDictionary {
    /// `entries_`.
    entries: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl VariableDictionary {
    /// `VariableDictionary()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Find`: the value of `name`, if it is defined.
    pub fn find(&self, name: &VariableName) -> Option<&[u8]> {
        self.entries.get(name.name()).map(Vec::as_slice)
    }

    /// `Insert`: defines `name`. A name can be defined only once. Returns
    /// whether it was added.
    pub fn insert(&mut self, name: VariableName, value: Vec<u8>) -> bool {
        let key = name.name().to_vec();
        if self.entries.contains_key(&key) {
            return false;
        }
        self.entries.insert(key, value);
        true
    }

    /// `Resolve`: replaces the variables in `input` with their values. Fails with
    /// `kVariableUndefined` when a variable is not defined.
    pub fn resolve<'r>(
        &'r self,
        input: SourceString<'r>,
        buffer: &'r mut SubstitutionBuffer,
    ) -> Result<ResolvedSourceString<'r>, ParseStatus> {
        let mut next_var = get_next_variable(input);
        let Some((name, tail)) = next_var.tail.take() else {
            return Ok(ResolvedSourceString::create_without_substitutions(
                input.line(),
                input.column(),
                input.str(),
            ));
        };

        if next_var.head.empty() && tail.empty() {
            let Some(value) = self.find(&name) else {
                return Err(undefined_variable(&name));
            };
            return Ok(ResolvedSourceString::create(
                input.line(),
                input.column(),
                value,
                SubstitutionState::ContainsSubstitutions,
            ));
        }

        let mut output: Vec<u8> = Vec::new();
        let mut current = Some((name, tail));
        loop {
            output.extend_from_slice(next_var.head.str());
            let Some((name, tail)) = current.take() else {
                break;
            };
            let Some(value) = self.find(&name) else {
                return Err(undefined_variable(&name));
            };
            output.extend_from_slice(value);
            next_var = get_next_variable(tail);
            current = next_var.tail.take();
        }

        buffer.strings.push(output);
        let stored: &'r [u8] = match buffer.strings.last() {
            Some(string) => string.as_slice(),
            None => &[],
        };
        Ok(ResolvedSourceString::create(
            input.line(),
            input.column(),
            stored,
            SubstitutionState::ContainsSubstitutions,
        ))
    }
}

/// `ParseStatus(kVariableUndefined).WithData("key", name)`.
fn undefined_variable(name: &VariableName) -> ParseStatus {
    // The names are ASCII, so the bytes are valid UTF-8.
    let key = String::from_utf8_lossy(name.name()).into_owned();
    ParseStatus::from_code(ParseStatusCode::VariableUndefined).with_data("key", key)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `CreateVarName`.
    fn create_var_name(name: &str) -> VariableName {
        VariableName::parse(SourceString::create_for_testing(name.as_bytes())).unwrap()
    }

    fn create_basic_dictionary() -> VariableDictionary {
        let mut dict = VariableDictionary::new();
        assert!(dict.insert(create_var_name("NAME"), b"bond".to_vec()));
        assert!(dict.insert(create_var_name("IDENT"), b"007".to_vec()));
        assert!(dict.insert(create_var_name("_0THER-1dent"), b"{$james}".to_vec()));
        dict
    }

    fn ok_test(
        dict: &VariableDictionary,
        input: &str,
        expected_out: &str,
        substitutions_expected: bool,
    ) {
        let source = SourceString::create_for_testing(input.as_bytes());
        assert!(!source.contains_substitutions());
        let mut buffer = SubstitutionBuffer::new();
        let result = dict.resolve(source, &mut buffer).unwrap();
        assert_eq!(result.str(), expected_out.as_bytes(), "input: {input}");
        assert_eq!(result.contains_substitutions(), substitutions_expected);
    }

    fn error_test(dict: &VariableDictionary, input: &str, expected_error: ParseStatusCode) {
        let source = SourceString::create_for_testing(input.as_bytes());
        let mut buffer = SubstitutionBuffer::new();
        let error = dict.resolve(source, &mut buffer).err().unwrap();
        assert_eq!(error.code(), Some(expected_error), "input: {input}");
    }

    fn nop_test(dict: &VariableDictionary, input: &str) {
        ok_test(dict, input, input, false);
    }

    #[test]
    fn basic_substitution() {
        let dict = create_basic_dictionary();
        ok_test(
            &dict,
            "The NAME's {$NAME}, {$_0THER-1dent} {$NAME}. Agent {$IDENT}",
            "The NAME's bond, {$james} bond. Agent 007",
            true,
        );
        nop_test(&dict, "This $tring {has} ${no} v{}{}ar}}s");
    }

    #[test]
    fn variable_undefined() {
        let mut dict = VariableDictionary::new();
        assert!(dict.insert(create_var_name("TEST"), b"FOO".to_vec()));
        assert_eq!(dict.find(&create_var_name("TEST")), Some(&b"FOO"[..]));
        assert_eq!(dict.find(&create_var_name("test")), None);
        error_test(&dict, "Hello {$test}", ParseStatusCode::VariableUndefined);
        ok_test(&dict, "Hello {$TEST}", "Hello FOO", true);
        error_test(
            &dict,
            "Hello {$TEST} {$TEST1}",
            ParseStatusCode::VariableUndefined,
        );
    }

    #[test]
    fn redefinition_not_allowed() {
        let mut dict = VariableDictionary::new();
        assert!(dict.insert(create_var_name("TEST"), b"FOO".to_vec()));
        assert_eq!(dict.find(&create_var_name("TEST")), Some(&b"FOO"[..]));
        assert!(!dict.insert(create_var_name("TEST"), b"FOO".to_vec()));
        assert!(!dict.insert(create_var_name("TEST"), b"BAR".to_vec()));
        assert_eq!(dict.find(&create_var_name("TEST")), Some(&b"FOO"[..]));
        assert!(dict.insert(create_var_name("TEsT"), b"BAR".to_vec()));
        assert_eq!(dict.find(&create_var_name("TEsT")), Some(&b"BAR"[..]));
        assert_eq!(dict.find(&create_var_name("TEST")), Some(&b"FOO"[..]));
        assert!(dict.insert(create_var_name("TEST2"), b"BAZ".to_vec()));
        assert_eq!(dict.find(&create_var_name("TEST2")), Some(&b"BAZ"[..]));
        assert_eq!(dict.find(&create_var_name("TEsT")), Some(&b"BAR"[..]));
        assert_eq!(dict.find(&create_var_name("TEST")), Some(&b"FOO"[..]));
    }

    #[test]
    fn ignore_invalid_ref_sequence() {
        let dict = create_basic_dictionary();
        nop_test(&dict, "http://{$}.com");
        nop_test(&dict, "http://{$ NAME}.com");
        nop_test(&dict, "http://{$NAME }.com");
        nop_test(&dict, "http://{$:NAME}.com");
        nop_test(&dict, "http://{$NAME");
        nop_test(&dict, "http://{NAME}.com");
        nop_test(&dict, "http://${NAME}.com");
        nop_test(&dict, "http://$NAME.com");
        ok_test(
            &dict,
            "http://{$}{$ NAME}{$NAME}}{$NAME }.com",
            "http://{$}{$ NAME}bond}{$NAME }.com",
            true,
        );
        ok_test(&dict, "http://{$ {$NAME}}.com", "http://{$ bond}.com", true);
    }

    #[test]
    fn explosive_variable_defs() {
        let mut dict = VariableDictionary::new();
        assert!(dict.insert(create_var_name("LOL1"), b"LOLLOLLOL".to_vec()));
        assert!(dict.insert(create_var_name("LOL2"), b"{$LOL1}{$LOL1}{$LOL1}".to_vec()));
        assert!(dict.insert(create_var_name("LOL3"), b"{$LOL2}{$LOL2}{$LOL2}".to_vec()));
        ok_test(
            &dict,
            "{$LOL3}{$LOL3}{$LOL3}",
            "{$LOL2}{$LOL2}{$LOL2}{$LOL2}{$LOL2}{$LOL2}{$LOL2}{$LOL2}{$LOL2}",
            true,
        );
        assert!(dict.insert(create_var_name("CYCLE"), b"{$CYCLE}".to_vec()));
        ok_test(&dict, "{$CYCLE}", "{$CYCLE}", true);
    }
}
