// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A WebSocket extension and its parameters, as in RFC 6455 Section 9.1.
//!
//! Port of `net/websockets/websocket_extension.{h,cc}`.

use std::fmt;

/// Returns true if `c` is an HTTP `tchar` (RFC 7230 Section 3.2.6).
#[must_use]
pub(crate) fn is_token_char(c: u8) -> bool {
    matches!(
        c,
        b'!' | b'#'
            | b'$'
            | b'%'
            | b'&'
            | b'\''
            | b'*'
            | b'+'
            | b'-'
            | b'.'
            | b'0'..=b'9'
            | b'A'..=b'Z'
            | b'^'
            | b'_'
            | b'`'
            | b'a'..=b'z'
            | b'|'
            | b'~'
    )
}

/// Returns true if `value` is a non-empty token.
#[must_use]
fn is_token(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(is_token_char)
}

/// One parameter of an extension. The value is empty when the parameter has
/// no value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parameter {
    name: String,
    value: String,
}

impl Parameter {
    /// Creates a parameter without a value.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: String::new(),
        }
    }

    /// Creates a parameter with a value. Returns `None` if `value` is not a
    /// token, because RFC 6455 requires `extension-param` to be one.
    #[must_use]
    pub fn with_value(name: impl Into<String>, value: impl Into<String>) -> Option<Self> {
        let value = value.into();
        if !is_token(&value) {
            return None;
        }
        Some(Self {
            name: name.into(),
            value,
        })
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }

    /// Returns true if the parameter has a value.
    #[must_use]
    pub fn has_value(&self) -> bool {
        !self.value.is_empty()
    }
}

/// A WebSocket extension: a name plus an ordered list of parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebSocketExtension {
    name: String,
    parameters: Vec<Parameter>,
}

impl WebSocketExtension {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            parameters: Vec::new(),
        }
    }

    /// Appends a parameter. Order is kept.
    pub fn add(&mut self, parameter: Parameter) {
        self.parameters.push(parameter);
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn parameters(&self) -> &[Parameter] {
        &self.parameters
    }

    /// Returns true if both extensions have the same name and the same
    /// parameters, ignoring the order of parameters with different names.
    /// Parameters with the same name must appear in the same order.
    #[must_use]
    pub fn equivalent(&self, other: &Self) -> bool {
        if self.name != other.name {
            return false;
        }
        if self.parameters.len() != other.parameters.len() {
            return false;
        }
        // Sort copies by name. The sort is stable, so values keep their order.
        let mut mine = self.parameters.clone();
        let mut theirs = other.parameters.clone();
        mine.sort_by(|a, b| a.name.cmp(&b.name));
        theirs.sort_by(|a, b| a.name.cmp(&b.name));
        mine == theirs
    }
}

impl fmt::Display for WebSocketExtension {
    /// Formats the extension as `name; param; param=value`. An extension with
    /// an empty name formats as an empty string.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.name.is_empty() {
            return Ok(());
        }
        f.write_str(&self.name)?;
        for parameter in &self.parameters {
            write!(f, "; {}", parameter.name)?;
            if parameter.has_value() {
                write!(f, "={}", parameter.value)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_value(name: &str, value: &str) -> Parameter {
        Parameter::with_value(name, value).unwrap()
    }

    #[test]
    fn equivalence_test1() {
        let e1 = WebSocketExtension::new("hello");
        let e2 = WebSocketExtension::new("world");
        assert!(!e1.equivalent(&e2));
        assert!(!e2.equivalent(&e1));
    }

    #[test]
    fn equivalence_test2() {
        let mut e1 = WebSocketExtension::new("world");
        let mut e2 = WebSocketExtension::new("world");
        e1.add(with_value("foo", "bar"));
        e2.add(Parameter::new("foo"));
        assert!(!e1.equivalent(&e2));
        assert!(!e2.equivalent(&e1));
    }

    #[test]
    fn equivalence_test3() {
        let mut e1 = WebSocketExtension::new("world");
        let mut e2 = WebSocketExtension::new("world");
        e1.add(with_value("foo", "bar"));
        e1.add(with_value("bar", "baz"));
        e2.add(with_value("bar", "baz"));
        e2.add(with_value("foo", "bar"));
        assert!(e1.equivalent(&e2));
        assert!(e2.equivalent(&e1));
    }

    #[test]
    fn value_order_matters_to_equivalence() {
        let mut e1 = WebSocketExtension::new("world");
        let e2 = WebSocketExtension::new("world");
        e1.add(with_value("foo", "1"));
        e1.add(with_value("foo", "2"));
        e1.add(with_value("foo", "2"));
        e1.add(with_value("foo", "1"));
        assert!(!e1.equivalent(&e2));
        assert!(!e2.equivalent(&e1));
    }

    #[test]
    fn empty_to_string() {
        assert_eq!(WebSocketExtension::new("").to_string(), "");
    }

    #[test]
    fn simple_to_string() {
        assert_eq!(WebSocketExtension::new("foo").to_string(), "foo");
    }

    #[test]
    fn to_string_with_parameters() {
        let mut e = WebSocketExtension::new("foo");
        e.add(Parameter::new("bar"));
        e.add(with_value("baz", "hoge"));
        assert_eq!(e.to_string(), "foo; bar; baz=hoge");
    }

    #[test]
    fn with_value_rejects_non_token() {
        assert!(Parameter::with_value("bar", "").is_none());
        assert!(Parameter::with_value("bar", "a b").is_none());
        assert!(Parameter::with_value("bar", "\"x\"").is_none());
    }
}
