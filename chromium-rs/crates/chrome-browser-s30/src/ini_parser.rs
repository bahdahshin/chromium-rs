// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/ini_parser.h` and `ini_parser.cc`.
//!
//! This is a very basic INI parser:
//!  - It ignores blank lines.
//!  - It ignores comment lines beginning with '#' or ';'.
//!  - Duplicate keys in the same section cause repeated calls to
//!    [`IniHandler::handle_triplet`] with the same section and key.
//!  - No escape characters are supported.
//!  - Global properties result in calls with an empty section.
//!  - Section headers begin with '['. The closing ']' is optional. All
//!    characters after the last ']' are ignored.
//!  - Key value pairs are indicated with '='. Whitespace is not ignored.
//!    Everything before the first '=' is the key, and everything after is the
//!    value.
//!
//! The C++ passes `std::string_view`s of arbitrary bytes, so the handler gets
//! `&[u8]`.

use chromium_base::value::{Dict, Value};

/// `INIParser::HandleTriplet`: the callback for each key and value.
pub trait IniHandler {
    /// Called once for each key and value, in file order.
    fn handle_triplet(&mut self, section: &[u8], key: &[u8], value: &[u8]);
}

/// `INIParser`. A parser may only be used once.
#[derive(Debug, Default)]
pub struct IniParser {
    used: bool,
}

impl IniParser {
    /// `INIParser::INIParser`.
    pub fn new() -> Self {
        Self { used: false }
    }

    /// `INIParser::Parse`. May only be called once per instance.
    pub fn parse<H: IniHandler + ?Sized>(&mut self, content: &[u8], handler: &mut H) {
        debug_assert!(!self.used);
        self.used = true;

        // `base::StringTokenizer(content, "\r\n")` returns only the non-empty
        // tokens.
        let mut current_section: &[u8] = &[];
        for line in content
            .split(|&byte| byte == b'\r' || byte == b'\n')
            .filter(|line| !line.is_empty())
        {
            match line.first() {
                // A comment.
                Some(b'#' | b';') => {}
                // A section header. The closing bracket is optional.
                Some(b'[') => {
                    let rest = line.get(1..).unwrap_or_default();
                    current_section = match rest.iter().rposition(|&byte| byte == b']') {
                        Some(end) => rest.get(..end).unwrap_or_default(),
                        None => rest,
                    };
                }
                _ => {
                    if let Some(equal) = line.iter().position(|&byte| byte == b'=') {
                        let key = line.get(..equal).unwrap_or_default();
                        let value = line.get(equal + 1..).unwrap_or_default();
                        handler.handle_triplet(current_section, key, value);
                    }
                }
            }
        }
    }
}

/// `DictionaryValueINIParser`: stores the values as strings at the
/// "section.key" path. Triplets whose section or key contains '.', or is not
/// valid UTF-8, are ignored.
#[derive(Debug, Default)]
pub struct DictionaryValueIniParser {
    parser: IniParser,
    root: Dict,
}

impl DictionaryValueIniParser {
    /// `DictionaryValueINIParser::DictionaryValueINIParser`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `DictionaryValueINIParser::Parse`, which is `INIParser::Parse`.
    pub fn parse(&mut self, content: &[u8]) {
        let mut handler = DictionaryHandler {
            root: &mut self.root,
        };
        self.parser.parse(content, &mut handler);
    }

    /// `DictionaryValueINIParser::root`.
    pub fn root(&self) -> &Dict {
        &self.root
    }
}

/// The handler that stores the triplets of a [`DictionaryValueIniParser`].
struct DictionaryHandler<'a> {
    root: &'a mut Dict,
}

impl IniHandler for DictionaryHandler<'_> {
    fn handle_triplet(&mut self, section: &[u8], key: &[u8], value: &[u8]) {
        // The section and key must not contain '.', which breaks the path
        // format of `base::DictValue`.
        if section.contains(&b'.') || key.contains(&b'.') {
            return;
        }
        // `base::IsStringUTF8AllowingNoncharacters`.
        let (Ok(section), Ok(key), Ok(value)) = (
            std::str::from_utf8(section),
            std::str::from_utf8(key),
            std::str::from_utf8(value),
        ) else {
            return;
        };
        // `root_.SetByDottedPath(section + "." + key, value)`. Without a '.' in
        // the section or the key, the path has exactly two components.
        let section_dict = self
            .root
            .entry(section.to_owned())
            .or_insert_with(|| Value::Dict(Dict::new()));
        if let Value::Dict(section_dict) = section_dict {
            section_dict.insert(key.to_owned(), Value::String(value.to_owned()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `TestINIParser`: checks each triplet against the expected list, in order.
    struct TestIniHandler {
        expected: Vec<(&'static str, &'static str, &'static str)>,
        pair_i: usize,
    }

    impl IniHandler for TestIniHandler {
        fn handle_triplet(&mut self, section: &[u8], key: &[u8], value: &[u8]) {
            let (expected_section, expected_key, expected_value) = self.expected[self.pair_i];
            assert_eq!(expected_section.as_bytes(), section);
            assert_eq!(expected_key.as_bytes(), key);
            assert_eq!(expected_value.as_bytes(), value);
            self.pair_i += 1;
        }
    }

    fn check(content: &[u8], expected: Vec<(&'static str, &'static str, &'static str)>) {
        let count = expected.len();
        let mut handler = TestIniHandler {
            expected,
            pair_i: 0,
        };
        IniParser::new().parse(content, &mut handler);
        assert_eq!(handler.pair_i, count);
    }

    /// `Dict::FindByDottedPath` for the paths of these tests.
    fn lookup<'a>(root: &'a Dict, path: &str) -> Option<&'a Value> {
        let mut parts = path.split('.');
        let first = root.get(parts.next()?)?;
        parts.try_fold(first, |value, key| value.as_dict()?.get(key))
    }

    #[test]
    fn basic_valid() {
        check(
            b"[section1]\n\
              key1=value1\n\
              key2=value2\r\n\
              key3=value3\n\
              [section2\n\
              key4=value4\r\
              key5=value=with=equals\n\
              key6=value6",
            vec![
                ("section1", "key1", "value1"),
                ("section1", "key2", "value2"),
                ("section1", "key3", "value3"),
                ("section2", "key4", "value4"),
                ("section2", "key5", "value=with=equals"),
                ("section2", "key6", "value6"),
            ],
        );
    }

    #[test]
    fn ignore_blank_lines_and_comments() {
        check(
            b"\n\
              [section1]\n\
              key1=value1\n\
              \n\
              \n\
              key2=value2\n\
              key3=value3\n\
              \n\
              ;Comment1\
              \n\
              [section2]\n\
              key4=value4\n\
              #Comment2\n\
              key5=value5\n\
              \n\
              key6=value6\n",
            vec![
                ("section1", "key1", "value1"),
                ("section1", "key2", "value2"),
                ("section1", "key3", "value3"),
                ("section2", "key4", "value4"),
                ("section2", "key5", "value5"),
                ("section2", "key6", "value6"),
            ],
        );
    }

    #[test]
    fn lines_without_equals_are_ignored() {
        check(b"[s]\nnoequals\nk=v\n", vec![("s", "k", "v")]);
    }

    #[test]
    fn global_properties_have_empty_section() {
        check(b"g=1\n[s]\nk=2\n", vec![("", "g", "1"), ("s", "k", "2")]);
    }

    #[test]
    fn content_after_closing_bracket_is_ignored() {
        check(b"[a]b]c\nk=v\n", vec![("a]b", "k", "v")]);
    }

    #[test]
    fn dictionary_value_ini_parser() {
        let mut parser = DictionaryValueIniParser::new();
        parser.parse(
            b"[section1]\n\
              key1=value1\n\
              key.2=value2\n\
              key3=va.lue3\n\
              [se.ction2]\n\
              key.4=value4\n\
              key5=value5\n",
        );
        let root = parser.root();
        assert_eq!(
            lookup(root, "section1.key1"),
            Some(&Value::String("value1".to_owned()))
        );
        assert_eq!(lookup(root, "section1.key.2"), None);
        assert_eq!(
            lookup(root, "section1.key3"),
            Some(&Value::String("va.lue3".to_owned()))
        );
        assert_eq!(lookup(root, "se.ction2.key.4"), None);
        assert_eq!(lookup(root, "se.ction2.key5"), None);
    }

    #[test]
    fn dictionary_value_ignores_invalid_utf8() {
        let mut parser = DictionaryValueIniParser::new();
        parser.parse(b"[s]\nbad=\xff\xfe\ngood=ok\n");
        assert_eq!(lookup(parser.root(), "s.bad"), None);
        assert_eq!(
            lookup(parser.root(), "s.good"),
            Some(&Value::String("ok".to_owned()))
        );
    }

    #[test]
    fn dictionary_value_keeps_last_duplicate() {
        let mut parser = DictionaryValueIniParser::new();
        parser.parse(b"[s]\nk=1\nk=2\n");
        assert_eq!(
            lookup(parser.root(), "s.k"),
            Some(&Value::String("2".to_owned()))
        );
    }
}
