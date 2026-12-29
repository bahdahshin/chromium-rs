// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/system/name_value_pairs_parser.h` and `.cc`.
//!
//! The file is read as UTF-8. A file that is not UTF-8 is a read error: the parser
//! returns false and adds nothing. The C++ keeps the bytes, but the map here holds
//! `String`s.

use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::path::Path;

/// The map that the parser writes to. `base::flat_map<std::string, std::string>`
/// in C++.
pub type NameValueMap = BTreeMap<String, String>;

/// The formats of name-value pairs that the parser understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameValuePairsFormat {
    /// The output of the VPD filtering tool. Each key and value is in double
    /// quotes and separated by `=`, with no whitespace around them.
    VpdDump,
    /// The output of `write-machine-info`. It is the VPD dump format, but keys may
    /// be unquoted.
    MachineInfo,
}

/// Parses name-value pairs into a map. The map is borrowed, as in C++.
pub struct NameValuePairsParser<'a> {
    map: &'a mut NameValueMap,
}

/// Unquotes `input`, and says whether it was quoted. The quotes are removed only
/// when the first and the last characters are both `"`.
fn get_unquoted_string(input: &str) -> (String, bool) {
    match input
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        Some(unquoted) => (unquoted.to_string(), true),
        None => (input.to_string(), false),
    }
}

/// Parses a name from `input` in `format`. The name must not be empty.
fn parse_name(input: &str, format: NameValuePairsFormat) -> Option<String> {
    let (name, quoted) = get_unquoted_string(input);
    let parsed_ok = match format {
        // The name must be quoted.
        NameValuePairsFormat::VpdDump => quoted,
        // The name may be quoted.
        NameValuePairsFormat::MachineInfo => true,
    };
    (parsed_ok && !name.is_empty()).then_some(name)
}

/// Parses a value. It must be quoted.
fn parse_value(input: &str) -> Option<String> {
    let (value, quoted) = get_unquoted_string(input);
    quoted.then_some(value)
}

/// Whitespace of `base::TrimWhitespaceASCII`.
fn is_ascii_whitespace(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{000B}' | '\u{000C}' | '\r' | ' ')
}

/// `AppendStringViewKeyValue`. Splits `input` at its first `delimiter`. The value
/// is what follows the run of `delimiter` characters.
///
/// The key is always set when the delimiter is found, and the value is empty when
/// there is none. The flag is false when the input has no delimiter or no value.
fn split_key_value(input: &str, delimiter: char) -> ((String, String), bool) {
    let Some(end_key) = input.find(delimiter) else {
        return ((String::new(), String::new()), false);
    };
    let key = input.get(..end_key).unwrap_or_default().to_string();
    let remains = input.get(end_key..).unwrap_or_default();
    let value = remains.trim_start_matches(delimiter);
    if value.is_empty() {
        ((key, String::new()), false)
    } else {
        ((key, value.to_string()), true)
    }
}

/// `base::SplitStringIntoKeyValuePairs(input, '=', '\n')`.
///
/// The input is split at `'\n'`, and each piece is trimmed of whitespace. Empty
/// pieces are dropped. Each remaining piece is split as in [`split_key_value`].
/// The pieces that fail are kept, with the parts that were found. As in C++, the
/// result is not reported to the caller.
fn split_key_value_pairs(input: &str) -> Vec<(String, String)> {
    input
        .split('\n')
        .map(|piece| piece.trim_matches(is_ascii_whitespace))
        .filter(|piece| !piece.is_empty())
        .map(|piece| split_key_value(piece, '=').0)
        .collect()
}

impl<'a> NameValuePairsParser<'a> {
    /// The constructor. The parsed values are written into `map`.
    pub fn new(map: &'a mut NameValueMap) -> Self {
        Self { map }
    }

    /// Parses the name-value pairs in `format` from the file at `file_path`.
    ///
    /// Returns false if there was an error. The valid pairs are still added. A
    /// file that cannot be read adds nothing and returns false.
    pub fn parse_name_value_pairs_from_file(
        &mut self,
        file_path: &Path,
        format: NameValuePairsFormat,
    ) -> bool {
        match std::fs::read_to_string(file_path) {
            Ok(file_contents) => self.parse_name_value_pairs(&file_contents, format),
            Err(_) => {
                // The C++ logs this only on ChromeOS. Here the message is always
                // written at verbose level 1.
                base_vlog!(1, "Statistics file not present: {}", file_path.display());
                false
            }
        }
    }

    /// Parses the name-value pairs in `format` from `input`.
    ///
    /// Returns false if there was an error. The valid pairs are still added.
    pub fn parse_name_value_pairs_from_string(
        &mut self,
        input: &str,
        format: NameValuePairsFormat,
    ) -> bool {
        self.parse_name_value_pairs(input, format)
    }

    /// Adds a pair. The first value for a name is kept. A later different value
    /// is ignored, and that is logged.
    fn add_name_value_pair(&mut self, name: String, value: String) {
        match self.map.entry(name) {
            Entry::Vacant(entry) => {
                base_vlog!(
                    1,
                    "Name: {}, {}",
                    entry.key(),
                    get_logging_string_for_value(&value)
                );
                entry.insert(value);
            }
            Entry::Occupied(entry) => {
                if *entry.get() != value {
                    base_log!(
                        Warning,
                        "Name: {} already has {}, ignoring new {}",
                        entry.key(),
                        get_logging_string_for_value(entry.get()),
                        get_logging_string_for_value(&value)
                    );
                }
            }
        }
    }

    fn parse_name_value_pairs(&mut self, input: &str, format: NameValuePairsFormat) -> bool {
        let mut all_valid = true;
        for (key, value_text) in split_key_value_pairs(input) {
            let Some(name) = parse_name(&key, format) else {
                base_log!(
                    Warning,
                    "Could not parse {} name-value name from: {}",
                    format_name(format),
                    key
                );
                all_valid = false;
                continue;
            };
            let Some(value) = parse_value(&value_text) else {
                base_log!(
                    Warning,
                    "Could not parse {} name-value value from: {}",
                    format_name(format),
                    value_text
                );
                all_valid = false;
                continue;
            };
            self.add_name_value_pair(name, value);
        }
        all_valid
    }
}

/// `GetLoggingStringForValue`.
fn get_logging_string_for_value(value: &str) -> String {
    format!("value: {value}")
}

/// `GetNameValuePairsFormatName`.
fn format_name(format: NameValuePairsFormat) -> &'static str {
    match format {
        NameValuePairsFormat::VpdDump => "VPD dump",
        NameValuePairsFormat::MachineInfo => "machine info",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_FORMATS: [NameValuePairsFormat; 2] = [
        NameValuePairsFormat::VpdDump,
        NameValuePairsFormat::MachineInfo,
    ];

    /// `VpdDumpNameValuePairsParserTest.TestParseNameValuePairs`, run for each
    /// format that is compatible with VPD dumps.
    #[test]
    fn test_parse_name_value_pairs() {
        for format in ALL_FORMATS {
            let mut map = NameValueMap::new();
            let mut parser = NameValuePairsParser::new(&mut map);

            let contents1 = r#"
"initial_locale"="ja"
"keyboard_layout"="mozc-jp"
"empty"=""
"#;
            assert!(parser.parse_name_value_pairs(contents1, format));
            assert_eq!(3, map.len());
            assert_eq!(Some(&"ja".to_string()), map.get("initial_locale"));
            assert_eq!(Some(&"mozc-jp".to_string()), map.get("keyboard_layout"));
            assert_eq!(Some(&String::new()), map.get("empty"));
            map.clear();

            let mut parser = NameValuePairsParser::new(&mut map);
            let contents2 = r#"
"quoted"=""quote""
"serial_number"="BADBADBAD""
"model_name"="15" Chromebook"
"#;
            assert!(parser.parse_name_value_pairs(contents2, format));
            assert_eq!(3, map.len());
            assert_eq!(Some(&"\"quote\"".to_string()), map.get("quoted"));
            assert_eq!(Some(&"BADBADBAD\"".to_string()), map.get("serial_number"));
            assert_eq!(Some(&"15\" Chromebook".to_string()), map.get("model_name"));
            map.clear();

            let mut parser = NameValuePairsParser::new(&mut map);
            let contents3 = r#"
"a"="
"a"=
"a=b"="c"
""="value"
"#;
            assert!(!parser.parse_name_value_pairs(contents3, format));
            assert_eq!(0, map.len());
        }
    }

    #[test]
    fn test_parse_name_value_pairs_in_vpd_dump_format() {
        let format = NameValuePairsFormat::VpdDump;
        let mut map = NameValueMap::new();
        let mut parser = NameValuePairsParser::new(&mut map);
        // Names must be quoted in the VPD dump format. Unquoted names are ignored.
        let contents1 = r#"
"name1"="value1"
name2="value2"
"name3"="value3"
name4="value4"
"#;
        assert!(!parser.parse_name_value_pairs(contents1, format));
        assert_eq!(2, map.len());
        assert_eq!(Some(&"value1".to_string()), map.get("name1"));
        assert_eq!(Some(&"value3".to_string()), map.get("name3"));
    }

    #[test]
    fn test_parse_error_in_vpd_dump_format() {
        let format = NameValuePairsFormat::VpdDump;
        let mut map = NameValueMap::new();
        let mut parser = NameValuePairsParser::new(&mut map);
        let contents1 = r#"
"name1"="value1"
# RW_VPD execute error.
"#;
        assert!(!parser.parse_name_value_pairs(contents1, format));
        assert_eq!(1, map.len());
        assert_eq!(Some(&"value1".to_string()), map.get("name1"));
    }

    #[test]
    fn test_parse_name_value_pairs_in_machine_info_format() {
        let format = NameValuePairsFormat::MachineInfo;
        let mut map = NameValueMap::new();
        let mut parser = NameValuePairsParser::new(&mut map);
        // Names do not have to be quoted in the machine info format.
        let contents1 = r#"
"name1"="value1"
name2="value2"
"name3"="value3"
name4="value4"
"#;
        assert!(parser.parse_name_value_pairs(contents1, format));
        assert_eq!(4, map.len());
        assert_eq!(Some(&"value1".to_string()), map.get("name1"));
        assert_eq!(Some(&"value2".to_string()), map.get("name2"));
        assert_eq!(Some(&"value3".to_string()), map.get("name3"));
        assert_eq!(Some(&"value4".to_string()), map.get("name4"));
        map.clear();

        let mut parser = NameValuePairsParser::new(&mut map);
        let contents2 = r#"
="value"
"#;
        assert!(!parser.parse_name_value_pairs(contents2, format));
        assert_eq!(0, map.len());
    }
}
