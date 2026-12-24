// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::Value` with JSON reading and writing.

use std::collections::BTreeMap;
use std::fmt::Write;

pub type Dict = BTreeMap<String, Value>;
pub type List = Vec<Value>;

/// `base::Value`, without the binary type. `None` is called `Null` here.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    #[default]
    Null,
    Bool(bool),
    Int(i32),
    Double(f64),
    String(String),
    List(List),
    Dict(Dict),
}

macro_rules! from {
    ($($type:ty => $name:ident),*) => {$(
        impl From<$type> for Value {
            fn from(value: $type) -> Self {
                Self::$name(value.into())
            }
        }
    )*};
}
from!(bool => Bool, i32 => Int, f64 => Double, &str => String, String => String,
      List => List, Dict => Dict);

/// `JSONReader` allows 200 nested lists and dictionaries.
const MAX_DEPTH: usize = 200;

impl Value {
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_int(&self) -> Option<i32> {
        match self {
            Self::Int(n) => Some(*n),
            _ => None,
        }
    }
    /// Integers are converted, as in `GetIfDouble`.
    pub fn as_double(&self) -> Option<f64> {
        match self {
            Self::Int(n) => Some(f64::from(*n)),
            Self::Double(n) => Some(*n),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_list(&self) -> Option<&List> {
        match self {
            Self::List(l) => Some(l),
            _ => None,
        }
    }
    pub fn as_dict(&self) -> Option<&Dict> {
        match self {
            Self::Dict(d) => Some(d),
            _ => None,
        }
    }
    pub fn as_dict_mut(&mut self) -> Option<&mut Dict> {
        match self {
            Self::Dict(d) => Some(d),
            _ => None,
        }
    }
    /// `Dict::FindByDottedPath`.
    pub fn find_path(&self, path: &str) -> Option<&Value> {
        path.split('.')
            .try_fold(self, |value, key| value.as_dict()?.get(key))
    }

    /// Strict JSON, as `JSONReader::Read` with `JSON_PARSE_RFC`. Integers that
    /// do not fit in `i32` become doubles. The last of repeated keys wins.
    pub fn from_json(text: &str) -> Option<Value> {
        let mut parser = Parser { rest: text };
        let value = parser.value(0)?;
        parser.space();
        parser.rest.is_empty().then_some(value)
    }

    /// Compact JSON with sorted keys, as `WriteJson`. Doubles use Rust's shortest
    /// form, which can differ from C++ for very large and small numbers.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    fn write(&self, out: &mut String) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            // Writing to a string cannot fail.
            Self::Int(n) => {
                let _ = write!(out, "{n}");
            }
            Self::Double(n) if n.is_finite() => {
                let _ = write!(out, "{n:?}");
            }
            Self::Double(_) => out.push_str("null"),
            Self::String(s) => write_string(s, out),
            Self::List(list) => {
                out.push('[');
                for (i, value) in list.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    value.write(out);
                }
                out.push(']');
            }
            Self::Dict(dict) => {
                out.push('{');
                for (i, (key, value)) in dict.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_string(key, out);
                    out.push(':');
                    value.write(out);
                }
                out.push('}');
            }
        }
    }
}

/// `base::EscapeJSONString` with quotes. `<` and two line separators are escaped.
fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '\u{8}' => out.push_str("\\b"),
            '\u{C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '<' | '\u{2028}' | '\u{2029}' | '\0'..='\x1F' => {
                let _ = write!(out, "\\u{:04X}", u32::from(c));
            }
            _ => out.push(c),
        }
    }
    out.push('"');
}

struct Parser<'a> {
    rest: &'a str,
}

impl Parser<'_> {
    fn space(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\t', '\n', '\r']);
    }

    fn eat(&mut self, token: &str) -> bool {
        match self.rest.strip_prefix(token) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn next(&mut self) -> Option<char> {
        let mut chars = self.rest.chars();
        let c = chars.next()?;
        self.rest = chars.as_str();
        Some(c)
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        self.space();
        if self.eat("null") {
            Some(Value::Null)
        } else if self.eat("true") {
            Some(Value::Bool(true))
        } else if self.eat("false") {
            Some(Value::Bool(false))
        } else if self.eat("\"") {
            self.string().map(Value::String)
        } else if self.eat("[") {
            self.list(depth + 1).map(Value::List)
        } else if self.eat("{") {
            self.dict(depth + 1).map(Value::Dict)
        } else {
            self.number()
        }
    }

    fn list(&mut self, depth: usize) -> Option<List> {
        let mut list = List::new();
        self.space();
        if depth > MAX_DEPTH {
            return None;
        }
        if self.eat("]") {
            return Some(list);
        }
        loop {
            list.push(self.value(depth)?);
            self.space();
            if self.eat("]") {
                return Some(list);
            }
            if !self.eat(",") {
                return None;
            }
        }
    }

    fn dict(&mut self, depth: usize) -> Option<Dict> {
        let mut dict = Dict::new();
        self.space();
        if depth > MAX_DEPTH {
            return None;
        }
        if self.eat("}") {
            return Some(dict);
        }
        loop {
            self.space();
            if !self.eat("\"") {
                return None;
            }
            let key = self.string()?;
            self.space();
            if !self.eat(":") {
                return None;
            }
            dict.insert(key, self.value(depth)?);
            self.space();
            if self.eat("}") {
                return Some(dict);
            }
            if !self.eat(",") {
                return None;
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        let mut out = String::new();
        loop {
            match self.next()? {
                '"' => return Some(out),
                '\0'..='\x1F' => return None,
                '\\' => out.push(match self.next()? {
                    c @ ('"' | '\\' | '/') => c,
                    'b' => '\u{8}',
                    'f' => '\u{C}',
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'u' => self.escaped()?,
                    _ => return None,
                }),
                c => out.push(c),
            }
        }
    }

    fn escaped(&mut self) -> Option<char> {
        let first = self.hex4()?;
        if !(0xD800..0xDC00).contains(&first) {
            return char::from_u32(first);
        }
        if !self.eat("\\u") {
            return None;
        }
        let second = self.hex4()?.checked_sub(0xDC00).filter(|n| *n < 0x400)?;
        char::from_u32(0x10000 + ((first - 0xD800) << 10) + second)
    }

    fn hex4(&mut self) -> Option<u32> {
        (0..4).try_fold(0, |n, _| Some(n << 4 | self.next()?.to_digit(16)?))
    }

    fn digits(&mut self) -> Option<()> {
        let rest = self.rest.trim_start_matches(|c: char| c.is_ascii_digit());
        let any = rest.len() < self.rest.len();
        self.rest = rest;
        any.then_some(())
    }

    fn number(&mut self) -> Option<Value> {
        let start = self.rest;
        self.eat("-");
        if !self.eat("0") {
            self.digits()?;
        }
        let mut is_int = true;
        if self.eat(".") {
            is_int = false;
            self.digits()?;
        }
        if self.eat("e") || self.eat("E") {
            is_int = false;
            if !self.eat("+") {
                self.eat("-");
            }
            self.digits()?;
        }
        let text = start.get(..start.len() - self.rest.len())?;
        // "-0" is a double in C++.
        if is_int && text != "-0" {
            if let Ok(n) = text.parse() {
                return Some(Value::Int(n));
            }
        }
        let number: f64 = text.parse().ok()?;
        number.is_finite().then_some(Value::Double(number))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip() {
        let text = r#"{"a":[1,-2.5,true,null],"b":{"c":"x\n\u003C\"é"}}"#;
        let value = Value::from_json(text).unwrap_or_default();
        assert_eq!(text, value.to_json());
        assert_eq!(
            Some("x\n<\"é"),
            value.find_path("b.c").and_then(Value::as_str)
        );
        assert_eq!(None, value.find_path("a.c"));
    }

    #[test]
    fn numbers_and_escapes() {
        assert_eq!(
            Some(Value::Double(2147483648.0)),
            Value::from_json("2147483648")
        );
        assert_eq!(Some(Value::Int(-7)), Value::from_json(" -7 "));
        assert_eq!(Some("😀".into()), Value::from_json(r#""\uD83D\uDE00""#));
    }

    #[test]
    fn rejects_invalid_json() {
        for bad in [
            "",
            "01",
            "1.",
            ".5",
            "+1",
            "[1,]",
            "{\"a\":1,}",
            "{a:1}",
            "'a'",
            "\"\n\"",
            "1 2",
            "\"\\uD83D\"",
            "nul",
            "1e999",
            "[",
        ] {
            assert_eq!(None, Value::from_json(bad), "{bad}");
        }
        assert!(Value::from_json(&("[".repeat(200) + &"]".repeat(200))).is_some());
        assert!(Value::from_json(&("[".repeat(201) + &"]".repeat(201))).is_none());
    }
}
