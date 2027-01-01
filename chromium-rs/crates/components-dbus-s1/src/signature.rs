// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/dbus/utils/signature.h`.
//!
//! The C++ header computes D-Bus signatures and parses them at compile time:
//! `ParseDBusSignature<"a{si}">` is a C++ type, and a bad signature is a
//! compile error. In Rust the signature of a type is [`DBusType::signature`],
//! computed at run time from the type. The parsers here are the run-time form
//! of the compile-time ones: [`parse_dbus_signature`] and
//! [`parse_dbus_signature_pack`] return the shape of the signature as a
//! [`ParsedType`] tree, or `None` where the C++ code would not compile. The
//! tree does not name Rust types: the caller names the type, and
//! [`DBusType::signature`] checks that it has the signature.
//!
//! `SignatureLiteral` is a compile-time string. Its Rust counterpart is a
//! `&str`. `SignatureLiteralSubstring` is [`signature_literal_substring`].

use crate::types::DBusType;

/// Returns the D-Bus signature for `T`, as the C++ `GetDBusTypeSignature`.
pub fn get_dbus_type_signature<T: DBusType>() -> String {
    T::signature()
}

/// One complete type of a D-Bus signature, as the compile-time parser of the
/// C++ code sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParsedType {
    /// A basic type or `v`, given by its type code: one of `b`, `y`, `n`, `q`,
    /// `i`, `u`, `x`, `t`, `d`, `s`, `o`, `g`, `h` and `v`.
    Basic(u8),
    /// An array `a` of one element type. The C++ type is a `std::vector`.
    Array(Box<ParsedType>),
    /// A dictionary `a{kv}`, with a key type and a value type. The C++ type is
    /// a `std::map`.
    Dict {
        /// The key type.
        key: Box<ParsedType>,
        /// The value type.
        value: Box<ParsedType>,
    },
    /// A structure `(...)`, given by its element types. The C++ type is a
    /// `std::tuple`.
    Struct(Vec<ParsedType>),
}

impl ParsedType {
    /// Returns the D-Bus signature of this type. It is the signature that
    /// the parser read, so parsing and then calling this gives the input back.
    pub fn signature(&self) -> String {
        let mut out = String::new();
        self.append_signature(&mut out);
        out
    }

    fn append_signature(&self, out: &mut String) {
        match self {
            ParsedType::Basic(code) => out.push(char::from(*code)),
            ParsedType::Array(element) => {
                out.push('a');
                element.append_signature(out);
            }
            ParsedType::Dict { key, value } => {
                out.push_str("a{");
                key.append_signature(out);
                value.append_signature(out);
                out.push('}');
            }
            ParsedType::Struct(elements) => {
                out.push('(');
                for element in elements {
                    element.append_signature(out);
                }
                out.push(')');
            }
        }
    }
}

/// Returns the part of `signature` that starts at byte `start`, as the C++
/// `SignatureLiteralSubstring<K>` does. Returns `None` if `start` is past the
/// end of the signature.
pub fn signature_literal_substring(signature: &str, start: usize) -> Option<&str> {
    signature.get(start..)
}

/// Parses a signature that is exactly one complete type, such as `"s"`,
/// `"a{si}"` or `"(is)"`.
///
/// Returns `None` for a signature that is invalid or that holds zero or more
/// than one type. The C++ `ParseDBusSignature` fails to compile for these.
pub fn parse_dbus_signature(signature: &str) -> Option<ParsedType> {
    let mut parser = Parser::new(signature);
    let parsed = parser.parse_one()?;
    parser.at_end().then_some(parsed)
}

/// Parses a signature that holds a sequence of complete types, such as
/// `"si"` or `"a{si}(is)"`. An empty signature gives no types. This is the
/// form of a method's argument list.
///
/// Returns `None` for an invalid signature. The C++ `ParseDBusSignaturePack`
/// fails to compile for these.
pub fn parse_dbus_signature_pack(signature: &str) -> Option<Vec<ParsedType>> {
    let mut parser = Parser::new(signature);
    let parsed = parser.parse_list()?;
    parser.at_end().then_some(parsed)
}

/// A recursive-descent parser over the bytes of a signature.
struct Parser<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Parser<'a> {
    fn new(signature: &'a str) -> Self {
        Self {
            bytes: signature.as_bytes(),
            position: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.position).copied()
    }

    fn at_end(&self) -> bool {
        self.position == self.bytes.len()
    }

    /// Consumes `expected` if it is the next byte. Returns true if it did.
    fn consume(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.position += 1;
            true
        } else {
            false
        }
    }

    /// Parses one complete type, as `ParseLeadingOneType` does.
    fn parse_one(&mut self) -> Option<ParsedType> {
        let code = self.peek()?;
        self.position += 1;
        match code {
            b'b' | b'y' | b'n' | b'q' | b'i' | b'u' | b'x' | b't' | b'd' | b's' | b'o' | b'g'
            | b'h' | b'v' => Some(ParsedType::Basic(code)),
            b'a' if self.peek() == Some(b'{') => {
                self.position += 1;
                let key = self.parse_one()?;
                let value = self.parse_one()?;
                if !self.consume(b'}') {
                    return None;
                }
                Some(ParsedType::Dict {
                    key: Box::new(key),
                    value: Box::new(value),
                })
            }
            b'a' => Some(ParsedType::Array(Box::new(self.parse_one()?))),
            b'(' => {
                let elements = self.parse_list()?;
                if !self.consume(b')') {
                    return None;
                }
                Some(ParsedType::Struct(elements))
            }
            _ => None,
        }
    }

    /// Parses types until the end, a `)` or a `}`, as `ParseLeadingTypeList`
    /// does. The caller checks what stopped the list.
    fn parse_list(&mut self) -> Option<Vec<ParsedType>> {
        let mut elements = Vec::new();
        while let Some(code) = self.peek() {
            if code == b')' || code == b'}' {
                break;
            }
            elements.push(self.parse_one()?);
        }
        Some(elements)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use dbus_s1::object_path::ObjectPath;

    use super::*;
    use crate::types::{ScopedFd, Signature};
    use crate::variant::Variant;

    type TestTuple = (i32, String, Vec<u8>);
    type TestTupleWithVector = (String, Vec<i32>);
    type TestTupleWithMap = (i32, BTreeMap<String, bool>);
    type TestMapWithTupleKey = BTreeMap<(i32, String), bool>;

    fn basic(code: char) -> ParsedType {
        ParsedType::Basic(code as u8)
    }

    fn array(element: ParsedType) -> ParsedType {
        ParsedType::Array(Box::new(element))
    }

    fn dict(key: ParsedType, value: ParsedType) -> ParsedType {
        ParsedType::Dict {
            key: Box::new(key),
            value: Box::new(value),
        }
    }

    // Port of `DBusSignatureTest.GetSignature`.
    #[test]
    fn get_signature() {
        assert_eq!(get_dbus_type_signature::<bool>(), "b");
        assert_eq!(get_dbus_type_signature::<i16>(), "n");
        assert_eq!(get_dbus_type_signature::<u16>(), "q");
        assert_eq!(get_dbus_type_signature::<i32>(), "i");
        assert_eq!(get_dbus_type_signature::<u32>(), "u");
        assert_eq!(get_dbus_type_signature::<i64>(), "x");
        assert_eq!(get_dbus_type_signature::<u64>(), "t");
        assert_eq!(get_dbus_type_signature::<f64>(), "d");
        assert_eq!(get_dbus_type_signature::<u8>(), "y");
        assert_eq!(get_dbus_type_signature::<String>(), "s");
        assert_eq!(get_dbus_type_signature::<ObjectPath>(), "o");
        assert_eq!(get_dbus_type_signature::<Signature>(), "g");
        assert_eq!(get_dbus_type_signature::<Variant>(), "v");
        assert_eq!(get_dbus_type_signature::<ScopedFd>(), "h");
        assert_eq!(get_dbus_type_signature::<Vec<i32>>(), "ai");
        assert_eq!(get_dbus_type_signature::<Vec<String>>(), "as");
        assert_eq!(get_dbus_type_signature::<Vec<bool>>(), "ab");
        assert_eq!(get_dbus_type_signature::<Vec<Vec<i32>>>(), "aai");
        assert_eq!(get_dbus_type_signature::<BTreeMap<String, i32>>(), "a{si}");
        assert_eq!(get_dbus_type_signature::<TestTuple>(), "(isay)");
        assert_eq!(get_dbus_type_signature::<TestTupleWithVector>(), "(sai)");
        assert_eq!(get_dbus_type_signature::<TestTupleWithMap>(), "(ia{sb})");
        assert_eq!(get_dbus_type_signature::<TestMapWithTupleKey>(), "a{(is)b}");
        assert_eq!(get_dbus_type_signature::<Vec<TestTuple>>(), "a(isay)");
        assert_eq!(
            get_dbus_type_signature::<BTreeMap<String, TestTuple>>(),
            "a{s(isay)}"
        );
        assert_eq!(
            get_dbus_type_signature::<BTreeMap<TestTuple, i32>>(),
            "a{(isay)i}"
        );
    }

    // Port of `DBusSignatureTest.ParseDBusSignature`. Each `static_assert` of
    // the C++ test is one assertion on the parsed shape.
    #[test]
    fn parse_dbus_signature_shapes() {
        assert_eq!(parse_dbus_signature("b"), Some(basic('b')));
        assert_eq!(parse_dbus_signature("y"), Some(basic('y')));
        assert_eq!(parse_dbus_signature("n"), Some(basic('n')));
        assert_eq!(parse_dbus_signature("q"), Some(basic('q')));
        assert_eq!(parse_dbus_signature("i"), Some(basic('i')));
        assert_eq!(parse_dbus_signature("u"), Some(basic('u')));
        assert_eq!(parse_dbus_signature("x"), Some(basic('x')));
        assert_eq!(parse_dbus_signature("t"), Some(basic('t')));
        assert_eq!(parse_dbus_signature("d"), Some(basic('d')));
        assert_eq!(parse_dbus_signature("s"), Some(basic('s')));
        assert_eq!(parse_dbus_signature("o"), Some(basic('o')));
        assert_eq!(parse_dbus_signature("g"), Some(basic('g')));
        assert_eq!(parse_dbus_signature("h"), Some(basic('h')));
        assert_eq!(parse_dbus_signature("v"), Some(basic('v')));
        assert_eq!(parse_dbus_signature("ai"), Some(array(basic('i'))));
        assert_eq!(parse_dbus_signature("aai"), Some(array(array(basic('i')))));
        assert_eq!(
            parse_dbus_signature("(is)"),
            Some(ParsedType::Struct(vec![basic('i'), basic('s')]))
        );
        assert_eq!(
            parse_dbus_signature("a(is)"),
            Some(array(ParsedType::Struct(vec![basic('i'), basic('s')])))
        );
        assert_eq!(
            parse_dbus_signature("(sa{sv}(iv))"),
            Some(ParsedType::Struct(vec![
                basic('s'),
                dict(basic('s'), basic('v')),
                ParsedType::Struct(vec![basic('i'), basic('v')]),
            ]))
        );
        assert_eq!(
            parse_dbus_signature("a{si}"),
            Some(dict(basic('s'), basic('i')))
        );
        assert_eq!(
            parse_dbus_signature("a{s(iv)}"),
            Some(dict(
                basic('s'),
                ParsedType::Struct(vec![basic('i'), basic('v')])
            ))
        );
        assert_eq!(
            parse_dbus_signature("(ia{sv})"),
            Some(ParsedType::Struct(vec![
                basic('i'),
                dict(basic('s'), basic('v')),
            ]))
        );
        assert_eq!(
            parse_dbus_signature("a(ia{sv})"),
            Some(array(ParsedType::Struct(vec![
                basic('i'),
                dict(basic('s'), basic('v')),
            ])))
        );
    }

    // Each parsed shape gives the signature back, and the Rust type of the same
    // shape has that signature too.
    #[test]
    fn parsed_shape_matches_rust_type() {
        let parsed = parse_dbus_signature("a{(is)b}").map(|parsed| parsed.signature());
        assert_eq!(parsed.as_deref(), Some("a{(is)b}"));
        assert_eq!(
            parsed.as_deref(),
            Some(get_dbus_type_signature::<TestMapWithTupleKey>().as_str())
        );
        let parsed = parse_dbus_signature("(isay)").map(|parsed| parsed.signature());
        assert_eq!(
            parsed.as_deref(),
            Some(get_dbus_type_signature::<TestTuple>().as_str())
        );
    }

    #[test]
    fn parse_rejects_invalid_and_multiple_types() {
        assert_eq!(parse_dbus_signature(""), None);
        assert_eq!(parse_dbus_signature("si"), None);
        assert_eq!(parse_dbus_signature("a"), None);
        assert_eq!(parse_dbus_signature("("), None);
        assert_eq!(parse_dbus_signature("(s"), None);
        assert_eq!(parse_dbus_signature("(s}"), None);
        assert_eq!(parse_dbus_signature("a{s}"), None);
        assert_eq!(parse_dbus_signature("a{si"), None);
        assert_eq!(parse_dbus_signature("{s}"), None);
        assert_eq!(parse_dbus_signature("z"), None);
        assert_eq!(parse_dbus_signature("s)"), None);
        assert_eq!(parse_dbus_signature("a{sv}}"), None);
    }

    #[test]
    fn substring_from_a_position() {
        assert_eq!(signature_literal_substring("a{si}", 2), Some("si}"));
        assert_eq!(signature_literal_substring("a{si}", 5), Some(""));
        assert_eq!(signature_literal_substring("a{si}", 6), None);
    }

    #[test]
    fn parse_empty_structure_is_empty_tuple() {
        assert_eq!(
            parse_dbus_signature("()"),
            Some(ParsedType::Struct(Vec::new()))
        );
    }

    #[test]
    fn parse_pack_of_argument_list() {
        assert_eq!(parse_dbus_signature_pack(""), Some(Vec::new()));
        assert_eq!(
            parse_dbus_signature_pack("si"),
            Some(vec![basic('s'), basic('i')])
        );
        assert_eq!(
            parse_dbus_signature_pack("a{si}(is)"),
            Some(vec![
                dict(basic('s'), basic('i')),
                ParsedType::Struct(vec![basic('i'), basic('s')]),
            ])
        );
        assert_eq!(parse_dbus_signature_pack("s)"), None);
        assert_eq!(parse_dbus_signature_pack("}"), None);
        assert_eq!(parse_dbus_signature_pack("a"), None);
    }
}
