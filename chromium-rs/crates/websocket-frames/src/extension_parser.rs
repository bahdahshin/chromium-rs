// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parser for the `Sec-WebSocket-Extensions` header (RFC 6455 Section 9.1).
//!
//! Port of `net/websockets/websocket_extension_parser.{h,cc}`. The C++ file
//! also had an FFI path to a Rust implementation behind a feature flag. Only
//! the logic is kept here, and there is no flag.

use crate::extension::{is_token_char, Parameter, WebSocketExtension};

/// Returns true for HTTP linear white space (SP or HT).
fn is_lws(c: u8) -> bool {
    c == b' ' || c == b'\t'
}

/// A recursive-descent parser over the unconsumed input.
struct Parser<'a> {
    remaining: &'a [u8],
}

impl<'a> Parser<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { remaining: data }
    }

    /// Parses the whole input. Returns `None` on any syntax error.
    fn parse(mut self) -> Option<Vec<WebSocketExtension>> {
        let mut extensions = Vec::new();
        loop {
            self.consume_extension(&mut extensions)?;
            if !self.consume_spaces_then_consume_if_match(b',') {
                break;
            }
        }
        if !self.remaining.is_empty() {
            return None;
        }
        Some(extensions)
    }

    fn consume_extension(&mut self, extensions: &mut Vec<WebSocketExtension>) -> Option<()> {
        let name = self.consume_token()?;
        let mut extension = WebSocketExtension::new(name);
        while self.consume_spaces_then_consume_if_match(b';') {
            let parameter = self.consume_extension_parameter()?;
            extension.add(parameter);
        }
        extensions.push(extension);
        Some(())
    }

    fn consume_extension_parameter(&mut self) -> Option<Parameter> {
        let name = self.consume_token()?;
        if !self.consume_spaces_then_consume_if_match(b'=') {
            return Some(Parameter::new(name));
        }
        let value = if self.consume_spaces_then_consume_if_match(b'"') {
            self.consume_rest_of_quoted_token()?
        } else {
            self.consume_token()?.to_owned()
        };
        // Values are never empty here, and every byte is a token character.
        Parameter::with_value(name, value)
    }

    /// Consumes a token, after any leading spaces.
    fn consume_token(&mut self) -> Option<&'a str> {
        self.consume_spaces();
        let count = self
            .remaining
            .iter()
            .take_while(|&&c| is_token_char(c))
            .count();
        if count == 0 {
            return None;
        }
        let (token, rest) = self.remaining.split_at_checked(count)?;
        self.remaining = rest;
        // Token characters are all ASCII, so this does not fail.
        std::str::from_utf8(token).ok()
    }

    /// Consumes the rest of a quoted-string value, after the opening quote.
    /// Per RFC 6455 Section 9.1, the unescaped value must be a non-empty token.
    fn consume_rest_of_quoted_token(&mut self) -> Option<String> {
        let mut token = String::new();
        while let Some((&first, rest)) = self.remaining.split_first() {
            self.remaining = rest;
            let mut c = first;
            if c == b'"' {
                if token.is_empty() {
                    return None;
                }
                return Some(token);
            }
            if c == b'\\' {
                let (&escaped, rest) = self.remaining.split_first()?;
                self.remaining = rest;
                c = escaped;
            }
            if !is_token_char(c) {
                return None;
            }
            token.push(char::from(c));
        }
        None
    }

    fn consume_spaces(&mut self) {
        while let Some((&c, rest)) = self.remaining.split_first() {
            if !is_lws(c) {
                break;
            }
            self.remaining = rest;
        }
    }

    fn consume_spaces_then_consume_if_match(&mut self, expected: u8) -> bool {
        self.consume_spaces();
        match self.remaining.split_first() {
            Some((&c, rest)) if c == expected => {
                self.remaining = rest;
                true
            }
            _ => false,
        }
    }
}

/// Parses a `Sec-WebSocket-Extensions` header value.
///
/// The input must not contain newlines, and any LWS folding must already be
/// removed. Returns the parsed extensions in order. Returns an empty vector on
/// a syntax error, and also for empty input, which the C++ version treats as
/// an error too.
#[must_use]
pub fn parse_websocket_extensions(data: &[u8]) -> Vec<WebSocketExtension> {
    Parser::new(data).parse().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(input: &[u8]) -> Vec<WebSocketExtension> {
        parse_websocket_extensions(input)
    }

    fn with_value(name: &str, value: &str) -> Parameter {
        Parameter::with_value(name, value).unwrap()
    }

    #[test]
    fn parse_empty() {
        assert_eq!(parse(b"").len(), 0);
    }

    #[test]
    fn parse_simple() {
        let expected = WebSocketExtension::new("foo");
        let extensions = parse(b"foo");
        assert_eq!(extensions.len(), 1);
        assert!(expected.equivalent(&extensions[0]));
    }

    #[test]
    fn parse_one_extension_with_one_param_without_value() {
        let mut expected = WebSocketExtension::new("foo");
        expected.add(Parameter::new("bar"));
        let extensions = parse(b"\tfoo ; bar");
        assert_eq!(extensions.len(), 1);
        assert!(expected.equivalent(&extensions[0]));
    }

    #[test]
    fn parse_one_extension_with_one_param_with_value() {
        let mut expected = WebSocketExtension::new("foo");
        expected.add(with_value("bar", "baz"));
        let extensions = parse(b"foo ; bar= baz\t");
        assert_eq!(extensions.len(), 1);
        assert!(expected.equivalent(&extensions[0]));
    }

    #[test]
    fn parse_one_extension_with_params() {
        let mut expected = WebSocketExtension::new("foo");
        expected.add(with_value("bar", "baz"));
        expected.add(with_value("hoge", "fuga"));
        let extensions = parse(b"foo ; bar= baz;\t \thoge\t\t=fuga");
        assert_eq!(extensions.len(), 1);
        assert!(expected.equivalent(&extensions[0]));
    }

    #[test]
    fn parse_two_extensions() {
        let mut expected0 = WebSocketExtension::new("foo");
        expected0.add(with_value("alpha", "x"));
        let mut expected1 = WebSocketExtension::new("bar");
        expected1.add(with_value("beta", "y"));

        let extensions = parse(b" foo ; alpha = x , bar ; beta = y ");
        assert_eq!(extensions.len(), 2);
        assert!(expected0.equivalent(&extensions[0]));
        assert!(expected1.equivalent(&extensions[1]));
    }

    #[test]
    fn invalid_patterns() {
        let patterns: &[&[u8]] = &[
            b",",                   // just a comma
            b" , ",                 // just a comma with surrounding spaces
            b"foo,",                // second extension is incomplete (empty)
            b"foo , ",              // second extension is incomplete (space)
            b"foo,;",               // second extension is incomplete (semicolon)
            b"foo;, bar",           // first extension is incomplete
            b"fo\x07o",             // control in extension name
            b"fo\x01o",             // control in extension name
            b"fo<o",                // separator in extension name
            b"foo/",                // separator in extension name
            b";bar",                // empty extension name
            b"foo bar",             // missing ';'
            b"foo;",                // extension parameter without name and value
            b"foo; b\x07r",         // control in parameter name
            b"foo; b\x7Fr",         // control in parameter name
            b"foo; b[r",            // separator in parameter name
            b"foo; ba:",            // separator in parameter name
            b"foo; =baz",           // empty parameter name
            b"foo; bar=",           // empty parameter value
            b"foo; =",              // empty parameter name and value
            b"foo; bar=b\x02z",     // control in parameter value
            b"foo; bar=b@z",        // separator in parameter value
            b"foo; bar=b\\z",       // separator in parameter value
            b"foo; bar=b?z",        // separator in parameter value
            b"\"foo\"",             // quoted extension name
            b"foo; \"bar\"",        // quoted parameter name
            b"foo; bar=\"\x072\"",  // control in quoted parameter value
            b"foo; bar=\"b@z\"",    // separator in quoted parameter value
            b"foo; bar=\"b\\\\z\"", // separator in quoted parameter value
            b"foo; bar=\"\"",       // quoted empty parameter value
            b"foo; bar=\"baz",      // unterminated quoted string
            b"foo; bar=\"baz \"",   // space in quoted string
            b"foo; bar baz",        // missing '='
            b"foo; bar - baz",      // '-' instead of '=' (note: "foo; bar-baz" is valid).
            b"foo; bar=\r\nbaz",    // CRNL not followed by a space
            b"foo; bar=\r\n baz",   // CRNL followed by a space
            b"f\xFFpp",             // 8-bit character in extension name
            b"foo; b\xFFr=baz",     // 8-bit character in parameter name
            b"foo; bar=b\xFF",      // 8-bit character in parameter value
            b"foo; bar=\"b\xFF\"",  // 8-bit character in quoted parameter value
            b"foo; bar=\"baz\\",    // ends with backslash
        ];
        for pattern in patterns {
            assert_eq!(
                parse(pattern).len(),
                0,
                "{:?}",
                String::from_utf8_lossy(pattern)
            );
        }
    }

    #[test]
    fn quoted_parameter_value() {
        let mut expected = WebSocketExtension::new("foo");
        expected.add(with_value("bar", "baz"));
        let extensions = parse(b"foo; bar = \"ba\\z\" ");
        assert_eq!(extensions.len(), 1);
        assert!(expected.equivalent(&extensions[0]));
    }

    // Regression test for crbug.com/647156.
    #[test]
    fn invalid_token() {
        let input: &[u8] = b"\xC4;\xC4!*777\xFF=\xFF\xAC\xFF";
        assert!(parse(input).is_empty());
    }
}
