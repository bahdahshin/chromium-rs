// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/shared_highlighting/core/common/text_fragment.h` and
//! `.cc`.
//!
//! Differences from the C++:
//! - The escaped string is bytes, `&[u8]`, as `std::string_view` is. The parts
//!   are `String`s, which are valid UTF-8 after a successful parse, as the
//!   C++ requires with `IsStringUTF8`.
//! - `TextFragment(text_start, ...)` overloads are [`TextFragment::new`] and
//!   [`TextFragment::with_parts`].
//! - `FromValue` takes an `Option<&Value>`, where the C++ takes a pointer that
//!   may be null.

use chromium_base::escape::{
    escape_query_param_value, unescape_binary_url_component, unescape_rule,
};
use chromium_base::strings::is_string_utf8;
use chromium_base::value::{Dict, Value};

use crate::fragment_directives_constants::{
    FRAGMENT_PREFIX_KEY, FRAGMENT_SUFFIX_KEY, FRAGMENT_TEXT_END_KEY, FRAGMENT_TEXT_START_KEY,
    TEXT_DIRECTIVE_PARAMETER_NAME,
};

/// `shared_highlighting::TextFragment`: a text that is highlighted in a page,
/// with the context that makes it unique.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextFragment {
    // Values of a fragment, stored unescaped.
    text_start: String,
    text_end: String,
    prefix: String,
    suffix: String,
}

/// `TextFragment::EscapedStringFormat`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EscapedStringFormat {
    /// `[prefix-,]textStart[,textEnd][,=suffix]`
    WithoutTextDirective,
    /// `text=[prefix-,]textStart[,textEnd][,=suffix]`
    #[default]
    WithTextDirective,
}

impl TextFragment {
    /// Creates a fragment with only a text start. The special characters must
    /// not be escaped.
    pub fn new(text_start: impl Into<String>) -> Self {
        Self::with_parts(text_start, String::new(), String::new(), String::new())
    }

    /// Creates a fragment with all its parts. The special characters must not
    /// be escaped.
    pub fn with_parts(
        text_start: impl Into<String>,
        text_end: impl Into<String>,
        prefix: impl Into<String>,
        suffix: impl Into<String>,
    ) -> Self {
        Self {
            text_start: text_start.into(),
            text_end: text_end.into(),
            prefix: prefix.into(),
            suffix: suffix.into(),
        }
    }

    /// Returns the fragment of `escaped_string`, whose special characters are
    /// escaped. It has the format `[prefix-,]textStart[,textEnd][,-suffix]`.
    /// Returns `None` if the parsing fails.
    pub fn from_escaped_string(escaped_string: &[u8]) -> Option<TextFragment> {
        // The prefix and the suffix have a '-' as their last or first character,
        // which is not part of their values.
        let mut rest = escaped_string;
        let mut prefix: &[u8] = b"";
        if let Some(pos) = find_subslice(rest, b"-,") {
            prefix = &rest[..pos];
            rest = &rest[pos + 2..];
        }

        let mut suffix: &[u8] = b"";
        if let Some(pos) = rfind_subslice(rest, b",-") {
            suffix = &rest[pos + 2..];
            rest = &rest[..pos];
        }

        // Empty pieces are skipped.
        let pieces: Vec<&[u8]> = rest
            .split(|byte| *byte == b',')
            .filter(|piece| !piece.is_empty())
            .collect();
        if pieces.len() > 2 || pieces.is_empty() || pieces[0].is_empty() {
            // Malformed if no piece is left for the text start.
            return None;
        }
        let text_start = pieces[0];
        let text_end: &[u8] = if pieces.len() == 2 { pieces[1] } else { b"" };

        // Malformed if any piece contains a character that must be escaped.
        let has_unescaped_special =
            |piece: &[u8]| piece.iter().any(|b| matches!(b, b'&' | b'-' | b','));
        if has_unescaped_special(prefix)
            || has_unescaped_special(text_start)
            || has_unescaped_special(text_end)
            || has_unescaped_special(suffix)
        {
            return None;
        }

        let unescaped_text_start = unescape(text_start)?;
        let unescaped_text_end = unescape(text_end)?;
        let unescaped_prefix = unescape(prefix)?;
        let unescaped_suffix = unescape(suffix)?;
        Some(TextFragment::with_parts(
            unescaped_text_start,
            unescaped_text_end,
            unescaped_prefix,
            unescaped_suffix,
        ))
    }

    /// Returns the fragment of a dictionary `value` that holds the parts of a
    /// fragment. The values must already be unescaped. Returns `None` if the
    /// parsing fails.
    pub fn from_value(value: Option<&Value>) -> Option<TextFragment> {
        let Some(Value::Dict(dict)) = value else {
            return None;
        };
        let text_start = find_string(dict, FRAGMENT_TEXT_START_KEY);
        let text_end = find_string(dict, FRAGMENT_TEXT_END_KEY);
        let prefix = find_string(dict, FRAGMENT_PREFIX_KEY);
        let suffix = find_string(dict, FRAGMENT_SUFFIX_KEY);
        // The text start is the only required part.
        let text_start = text_start.filter(|text| has_value(Some(text.as_str())))?;
        Some(TextFragment::with_parts(
            text_start,
            value_or_default(text_end),
            value_or_default(prefix),
            value_or_default(suffix),
        ))
    }

    /// Returns the text start.
    pub fn text_start(&self) -> &str {
        &self.text_start
    }

    /// Returns the text end.
    pub fn text_end(&self) -> &str {
        &self.text_end
    }

    /// Returns the prefix.
    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    /// Returns the suffix.
    pub fn suffix(&self) -> &str {
        &self.suffix
    }

    /// Converts the fragment to its escaped URL parameter format. Returns an
    /// empty string if the text start has no value.
    pub fn to_escaped_string(&self, format: EscapedStringFormat) -> String {
        if self.text_start.is_empty() {
            return String::new();
        }
        let mut text = String::new();
        if format == EscapedStringFormat::WithTextDirective {
            text.push_str(TEXT_DIRECTIVE_PARAMETER_NAME);
        }
        if !self.prefix.is_empty() {
            text.push_str(&escape(&self.prefix));
            text.push_str("-,");
        }
        text.push_str(&escape(&self.text_start));
        if !self.text_end.is_empty() {
            text.push(',');
            text.push_str(&escape(&self.text_end));
        }
        if !self.suffix.is_empty() {
            text.push_str(",-");
            text.push_str(&escape(&self.suffix));
        }
        text
    }

    /// Converts the fragment to a dictionary value. Empty parts are left out,
    /// except the text start.
    pub fn to_value(&self) -> Value {
        let mut dict = Dict::new();
        if !self.prefix.is_empty() {
            dict.insert(
                FRAGMENT_PREFIX_KEY.to_string(),
                Value::from(self.prefix.as_str()),
            );
        }
        dict.insert(
            FRAGMENT_TEXT_START_KEY.to_string(),
            Value::from(self.text_start.as_str()),
        );
        if !self.text_end.is_empty() {
            dict.insert(
                FRAGMENT_TEXT_END_KEY.to_string(),
                Value::from(self.text_end.as_str()),
            );
        }
        if !self.suffix.is_empty() {
            dict.insert(
                FRAGMENT_SUFFIX_KEY.to_string(),
                Value::from(self.suffix.as_str()),
            );
        }
        Value::Dict(dict)
    }
}

/// Escapes any special character, so that the fragment can be added to a URL.
/// Hyphens are escaped too, since they mark the prefix and the suffix.
fn escape(text: &str) -> String {
    escape_query_param_value(text.as_bytes(), false).replace('-', "%2D")
}

/// Unescapes a part of a fragment that may come from a URL. Returns `None` if
/// the result is not UTF-8.
fn unescape(text: &[u8]) -> Option<String> {
    let unescaped = unescape_binary_url_component(text, unescape_rule::NORMAL);
    if !is_string_utf8(&unescaped) {
        return None;
    }
    String::from_utf8(unescaped).ok()
}

/// `FindString`: the string stored under `key`, if the value is a string.
fn find_string(dict: &Dict, key: &str) -> Option<String> {
    match dict.get(key) {
        Some(Value::String(text)) => Some(text.clone()),
        _ => None,
    }
}

/// `HasValue`: true if there is a string, and it is not empty.
fn has_value(text: Option<&str>) -> bool {
    text.is_some_and(|text| !text.is_empty())
}

/// `ValueOrDefault`: the string, or an empty string if there is none.
fn value_or_default(text: Option<String>) -> String {
    text.unwrap_or_default()
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn rfind_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .rposition(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `TextFragmentToValue`: the value of a parsed fragment, or null.
    fn text_fragment_to_value(fragment: &[u8]) -> Value {
        match TextFragment::from_escaped_string(fragment) {
            Some(fragment) => fragment.to_value(),
            None => Value::Null,
        }
    }

    /// The dictionary of a value that must be a dictionary.
    fn dict_of(value: &Value) -> &Dict {
        match value {
            Value::Dict(dict) => dict,
            other => panic!("expected a dictionary, got {other:?}"),
        }
    }

    fn string_of<'a>(dict: &'a Dict, key: &str) -> &'a str {
        match dict.get(key) {
            Some(Value::String(text)) => text,
            other => panic!("expected a string for {key}, got {other:?}"),
        }
    }

    #[test]
    fn fragment_to_value_from_encoded_string() {
        // Success cases.
        let result = text_fragment_to_value(b"start");
        let result = dict_of(&result);
        assert!(!result.contains_key(FRAGMENT_PREFIX_KEY));
        assert_eq!("start", string_of(result, FRAGMENT_TEXT_START_KEY));
        assert!(!result.contains_key(FRAGMENT_TEXT_END_KEY));
        assert!(!result.contains_key(FRAGMENT_SUFFIX_KEY));

        let result = text_fragment_to_value(b"start,end");
        let result = dict_of(&result);
        assert!(!result.contains_key(FRAGMENT_PREFIX_KEY));
        assert_eq!("start", string_of(result, FRAGMENT_TEXT_START_KEY));
        assert_eq!("end", string_of(result, FRAGMENT_TEXT_END_KEY));
        assert!(!result.contains_key(FRAGMENT_SUFFIX_KEY));

        let result = text_fragment_to_value(b"prefix-,start");
        let result = dict_of(&result);
        assert_eq!("prefix", string_of(result, FRAGMENT_PREFIX_KEY));
        assert_eq!("start", string_of(result, FRAGMENT_TEXT_START_KEY));
        assert!(!result.contains_key(FRAGMENT_TEXT_END_KEY));
        assert!(!result.contains_key(FRAGMENT_SUFFIX_KEY));

        let result = text_fragment_to_value(b"start,-suffix");
        let result = dict_of(&result);
        assert!(!result.contains_key(FRAGMENT_PREFIX_KEY));
        assert_eq!("start", string_of(result, FRAGMENT_TEXT_START_KEY));
        assert!(!result.contains_key(FRAGMENT_TEXT_END_KEY));
        assert_eq!("suffix", string_of(result, FRAGMENT_SUFFIX_KEY));

        let result = text_fragment_to_value(b"prefix-,start,end");
        let result = dict_of(&result);
        assert_eq!("prefix", string_of(result, FRAGMENT_PREFIX_KEY));
        assert_eq!("start", string_of(result, FRAGMENT_TEXT_START_KEY));
        assert_eq!("end", string_of(result, FRAGMENT_TEXT_END_KEY));
        assert!(!result.contains_key(FRAGMENT_SUFFIX_KEY));

        let result = text_fragment_to_value(b"start,end,-suffix");
        let result = dict_of(&result);
        assert!(!result.contains_key(FRAGMENT_PREFIX_KEY));
        assert_eq!("start", string_of(result, FRAGMENT_TEXT_START_KEY));
        assert_eq!("end", string_of(result, FRAGMENT_TEXT_END_KEY));
        assert_eq!("suffix", string_of(result, FRAGMENT_SUFFIX_KEY));

        let result = text_fragment_to_value(b"prefix-,start,end,-suffix");
        let result = dict_of(&result);
        assert_eq!("prefix", string_of(result, FRAGMENT_PREFIX_KEY));
        assert_eq!("start", string_of(result, FRAGMENT_TEXT_START_KEY));
        assert_eq!("end", string_of(result, FRAGMENT_TEXT_END_KEY));
        assert_eq!("suffix", string_of(result, FRAGMENT_SUFFIX_KEY));

        // A trailing comma does not break an otherwise valid fragment.
        let result = text_fragment_to_value(b"start,");
        let result = dict_of(&result);
        assert!(!result.contains_key(FRAGMENT_PREFIX_KEY));
        assert_eq!("start", string_of(result, FRAGMENT_TEXT_START_KEY));
        assert!(!result.contains_key(FRAGMENT_TEXT_END_KEY));
        assert!(!result.contains_key(FRAGMENT_SUFFIX_KEY));

        // Failure cases.
        assert_eq!(text_fragment_to_value(b""), Value::Null);
        assert_eq!(
            text_fragment_to_value(b"some,really-,malformed,-thing,with,too,many,commas"),
            Value::Null
        );
        assert_eq!(text_fragment_to_value(b"prefix-,-suffix"), Value::Null);
        assert_eq!(
            text_fragment_to_value(b"start,prefix-,-suffix"),
            Value::Null
        );
        assert_eq!(
            text_fragment_to_value(b"prefix-,-suffix,start"),
            Value::Null
        );
        assert_eq!(text_fragment_to_value(b"prefix-"), Value::Null);
        assert_eq!(text_fragment_to_value(b"-suffix"), Value::Null);

        // Invalid characters.
        assert_eq!(text_fragment_to_value(b"\xFF\xFF"), Value::Null);
    }

    #[test]
    fn fragment_to_escaped_string_empty() {
        assert_eq!(
            "",
            TextFragment::new("").to_escaped_string(EscapedStringFormat::default())
        );
    }

    #[test]
    fn fragment_to_escaped_string_empty_text_start() {
        assert_eq!(
            "",
            TextFragment::with_parts("", "a", "b", "c")
                .to_escaped_string(EscapedStringFormat::default())
        );
    }

    #[test]
    fn fragment_to_escaped_string_only_text_start() {
        assert_eq!(
            "text=only%20start",
            TextFragment::new("only start").to_escaped_string(EscapedStringFormat::default())
        );
    }

    #[test]
    fn fragment_to_escaped_string_with_text_end() {
        assert_eq!(
            "text=only%20start,and%20end",
            TextFragment::with_parts("only start", "and end", "", "")
                .to_escaped_string(EscapedStringFormat::default())
        );
    }

    #[test]
    fn fragment_to_escaped_string_with_prefix() {
        assert_eq!(
            "text=and%20prefix-,only%20start",
            TextFragment::with_parts("only start", "", "and prefix", "")
                .to_escaped_string(EscapedStringFormat::default())
        );
    }

    #[test]
    fn fragment_to_escaped_string_with_prefix_and_suffix() {
        assert_eq!(
            "text=and%20prefix-,only%20start,-and%20suffix",
            TextFragment::with_parts("only start", "", "and prefix", "and suffix")
                .to_escaped_string(EscapedStringFormat::default())
        );
    }

    #[test]
    fn fragment_to_escaped_string_without_text_directive() {
        assert_eq!(
            "only%20start,and%20end",
            TextFragment::with_parts("only start", "and end", "", "")
                .to_escaped_string(EscapedStringFormat::WithoutTextDirective)
        );
    }

    #[test]
    fn fragment_to_escaped_string_all_with_special_characters() {
        let test_fragment = TextFragment::with_parts(
            "text, Start-&",
            "end of, & Text-",
            "pre-fix&, !",
            "suff,i,x-+&",
        );
        assert_eq!(
            "text=pre%2Dfix%26%2C%20!-,\
             text%2C%20Start%2D%26\
             ,end%20of%2C%20%26%20Text%2D\
             ,-suff%2Ci%2Cx%2D%2B%26",
            test_fragment.to_escaped_string(EscapedStringFormat::default())
        );
    }

    #[test]
    fn from_value() {
        let text_start = "test text start, * - &";
        let text_end = "test text end, * - &";
        let prefix = "prefix, * - &";
        let suffix = "suffix, * - &";

        // Empty value cases.
        let mut fragment_value = Value::Dict(Dict::new());
        assert!(TextFragment::from_value(Some(&fragment_value)).is_none());
        assert!(TextFragment::from_value(None).is_none());
        let string_value = Value::from("text");
        assert!(TextFragment::from_value(Some(&string_value)).is_none());

        let Value::Dict(dict) = &mut fragment_value else {
            panic!("the value is a dictionary");
        };
        dict.insert(FRAGMENT_TEXT_START_KEY.to_string(), Value::from(text_start));
        dict.insert(FRAGMENT_TEXT_END_KEY.to_string(), Value::from(text_end));
        dict.insert(FRAGMENT_PREFIX_KEY.to_string(), Value::from(prefix));
        dict.insert(FRAGMENT_SUFFIX_KEY.to_string(), Value::from(suffix));

        let fragment = TextFragment::from_value(Some(&fragment_value));
        let Some(fragment) = fragment else {
            panic!("the fragment parses");
        };
        assert_eq!(text_start, fragment.text_start());
        assert_eq!(text_end, fragment.text_end());
        assert_eq!(prefix, fragment.prefix());
        assert_eq!(suffix, fragment.suffix());

        // The text start is the only required part.
        if let Value::Dict(dict) = &mut fragment_value {
            assert!(dict.remove(FRAGMENT_TEXT_START_KEY).is_some());
        }
        assert!(TextFragment::from_value(Some(&fragment_value)).is_none());
    }
}
