// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A small writer for the traced values of `base::trace_event::TracedValue`.
//!
//! `base::trace_event` is not in `chromium-base`. This writes the same kind of
//! dictionary as `TracedValueJSON::ToJSON()`: keys in sorted order, strings,
//! integers and doubles. The text of doubles is Rust's, which may differ from
//! the text that base writes.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
enum Node {
    Str(String),
    Int(i64),
    Double(f64),
    Dict(BTreeMap<String, Node>),
}

/// `base::trace_event::TracedValue`, with the setters that the subresource
/// filter uses.
#[derive(Debug, Default)]
pub struct TracedValue {
    /// The dictionary that each open `begin_dictionary` is writing to. The
    /// first one is the root.
    stack: Vec<BTreeMap<String, Node>>,
    /// The key of each open dictionary, below the root.
    keys: Vec<String>,
}

impl TracedValue {
    /// Creates an empty value.
    pub fn new() -> Self {
        Self {
            stack: vec![BTreeMap::new()],
            keys: Vec::new(),
        }
    }

    fn insert(&mut self, key: &str, node: Node) {
        if let Some(current) = self.stack.last_mut() {
            current.insert(key.to_owned(), node);
        }
    }

    /// `SetString`.
    pub fn set_string(&mut self, key: &str, value: &str) {
        self.insert(key, Node::Str(value.to_owned()));
    }

    /// `SetInteger`.
    pub fn set_integer(&mut self, key: &str, value: i64) {
        self.insert(key, Node::Int(value));
    }

    /// `SetDouble`.
    pub fn set_double(&mut self, key: &str, value: f64) {
        self.insert(key, Node::Double(value));
    }

    /// `BeginDictionary`: the following setters write into a new dictionary
    /// under `key`, until [`Self::end_dictionary`].
    pub fn begin_dictionary(&mut self, key: &str) {
        self.keys.push(key.to_owned());
        self.stack.push(BTreeMap::new());
    }

    /// `EndDictionary`. Does nothing when no dictionary is open.
    pub fn end_dictionary(&mut self) {
        if self.keys.is_empty() {
            return;
        }
        let Some(dictionary) = self.stack.pop() else {
            return;
        };
        let key = self.keys.pop().unwrap_or_default();
        self.insert(&key, Node::Dict(dictionary));
    }

    /// `ToJSON()`: the text of the root dictionary. Dictionaries that are still
    /// open are closed first.
    pub fn to_json(&self) -> String {
        let mut stack = self.stack.clone();
        let mut keys = self.keys.clone();
        while stack.len() > 1 {
            let Some(dictionary) = stack.pop() else { break };
            let key = keys.pop().unwrap_or_default();
            if let Some(parent) = stack.last_mut() {
                parent.insert(key, Node::Dict(dictionary));
            }
        }
        let mut out = String::new();
        if let Some(root) = stack.first() {
            write_dictionary(root, &mut out);
        }
        out
    }
}

fn write_dictionary(dictionary: &BTreeMap<String, Node>, out: &mut String) {
    out.push('{');
    for (index, (key, node)) in dictionary.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        write_string(key, out);
        out.push(':');
        match node {
            Node::Str(value) => write_string(value, out),
            Node::Int(value) => out.push_str(&value.to_string()),
            Node::Double(value) => {
                if value.is_finite() {
                    out.push_str(&value.to_string());
                } else {
                    out.push_str("null");
                }
            }
            Node::Dict(inner) => write_dictionary(inner, out),
        }
    }
    out.push('}');
}

fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_nested_dictionaries_with_sorted_keys() {
        let mut value = TracedValue::new();
        value.set_string("b", "x\"y");
        value.begin_dictionary("a");
        value.set_integer("n", -3);
        value.end_dictionary();
        assert_eq!(r#"{"a":{"n":-3},"b":"x\"y"}"#, value.to_json());
    }

    #[test]
    fn closes_open_dictionaries() {
        let mut value = TracedValue::new();
        value.begin_dictionary("a");
        value.set_double("d", 0.5);
        assert_eq!(r#"{"a":{"d":0.5}}"#, value.to_json());
    }
}
