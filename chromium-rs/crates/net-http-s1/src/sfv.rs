// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Structured field values, after RFC 9651 (which replaces RFC 8941).
//!
//! This module is written in this crate. It is not a copy of the QUICHE or
//! `sfv` code that `net/http/structured_headers.cc` wraps, so the behaviour is
//! that of RFC 9651, plus the lenient rules that the C++ tests show. In
//! `decode_*` functions, `strict` selects the strict parser. The lenient parser
//! accepts these inputs that the strict one rejects:
//!
//! - a decimal with a trailing `.` at the end of the input, such as `1.`;
//! - ASCII whitespace inside a byte sequence (SP, HTAB, LF, VT, FF and CR);
//! - `.` as an alias for `=` in the base64 padding of a byte sequence;
//! - base64 with missing or partial padding, decoded as the web platform
//!   decodes "forgiving" base64.
//!
//! The strict parser also rejects a non-canonical base64 byte sequence, one
//! whose unused bits are not zero, as RFC 9651 section 3.3.5 requires.
//!
//! Decimals are stored exactly, as an integer number of thousandths. This
//! follows RFC 9651: a decimal has at most 12 integer digits and 3 fraction
//! digits. Serialization is exact, and only the `f64` accessor rounds.

use chromium_base::strings::base64_decode_forgiving;

/// The largest absolute value of an integer item (RFC 9651 section 3.3.1).
pub const INTEGER_MAX: i64 = 999_999_999_999_999;

/// The largest absolute value of a decimal item in thousandths: 12 integer
/// digits and 3 fraction digits (RFC 9651 section 3.3.2).
pub const DECIMAL_MAX_THOUSANDTHS: i64 = 999_999_999_999_999;

/// The type of a bare item. Same names as RFC 9651 section 3.3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemType {
    Integer,
    Decimal,
    String,
    Token,
    ByteSequence,
    Boolean,
}

/// A bare item: an integer, decimal, string, token, byte sequence or boolean.
/// Same as RFC 9651 section 3.3.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BareItem {
    Integer(i64),
    /// A decimal, as a number of thousandths. `1.5` is `Decimal(1500)`.
    Decimal(i64),
    String(String),
    Token(String),
    ByteSequence(Vec<u8>),
    Boolean(bool),
}

impl BareItem {
    /// The type of this item.
    pub fn item_type(&self) -> ItemType {
        match self {
            BareItem::Integer(_) => ItemType::Integer,
            BareItem::Decimal(_) => ItemType::Decimal,
            BareItem::String(_) => ItemType::String,
            BareItem::Token(_) => ItemType::Token,
            BareItem::ByteSequence(_) => ItemType::ByteSequence,
            BareItem::Boolean(_) => ItemType::Boolean,
        }
    }

    /// Returns true if this is a decimal.
    pub fn is_decimal(&self) -> bool {
        matches!(self, BareItem::Decimal(_))
    }

    /// The value as an `f64`, if this is a decimal. The conversion rounds.
    pub fn get_decimal(&self) -> Option<f64> {
        match self {
            BareItem::Decimal(thousandths) => Some(*thousandths as f64 / 1000.0),
            _ => None,
        }
    }

    /// The value, if this is an integer.
    pub fn get_if_integer(&self) -> Option<i64> {
        match self {
            BareItem::Integer(value) => Some(*value),
            _ => None,
        }
    }

    /// The text, if this is a string.
    pub fn get_if_string(&self) -> Option<&str> {
        match self {
            BareItem::String(value) => Some(value),
            _ => None,
        }
    }

    /// The text, if this is a token.
    pub fn get_if_token(&self) -> Option<&str> {
        match self {
            BareItem::Token(value) => Some(value),
            _ => None,
        }
    }

    /// The bytes, if this is a byte sequence.
    pub fn get_if_byte_sequence(&self) -> Option<&[u8]> {
        match self {
            BareItem::ByteSequence(value) => Some(value),
            _ => None,
        }
    }

    /// The value, if this is a boolean.
    pub fn get_if_boolean(&self) -> Option<bool> {
        match self {
            BareItem::Boolean(value) => Some(*value),
            _ => None,
        }
    }
}

/// An ordered list of parameters. A key that appears twice keeps its first
/// position, and gets the last value.
pub type Parameters = Vec<(String, BareItem)>;

/// An item with its parameters. Same as RFC 9651 `parameterized item`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParameterizedItem {
    pub item: BareItem,
    pub params: Parameters,
}

/// An inner list: `(` items `)` with parameters. Same as RFC 9651.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InnerList {
    pub items: Vec<ParameterizedItem>,
    pub params: Parameters,
}

/// A member of a list or a dictionary value: an item or an inner list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParameterizedMember {
    Item(ParameterizedItem),
    InnerList(InnerList),
}

impl ParameterizedMember {
    /// The item, if this member is an item.
    pub fn get_if_item(&self) -> Option<&ParameterizedItem> {
        match self {
            ParameterizedMember::Item(item) => Some(item),
            ParameterizedMember::InnerList(_) => None,
        }
    }

    /// The inner list, if this member is one.
    pub fn get_if_inner_list(&self) -> Option<&InnerList> {
        match self {
            ParameterizedMember::Item(_) => None,
            ParameterizedMember::InnerList(list) => Some(list),
        }
    }
}

/// A list. Same as RFC 9651 `List`.
pub type List = Vec<ParameterizedMember>;

/// A dictionary: ordered keys with members. A key that appears twice keeps its
/// first position, and gets the last value, with its parameters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dictionary {
    pub members: Vec<(String, ParameterizedMember)>,
}

/// A token with parameters. Used by the parameterised lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParameterisedIdentifier {
    pub identifier: String,
    pub params: Parameters,
}

/// A list of parameterised identifiers.
pub type ParameterisedList = Vec<ParameterisedIdentifier>;

/// A list of inner lists of items.
pub type ListOfLists = Vec<Vec<ParameterizedItem>>;

// Characters.

fn is_sp(c: u8) -> bool {
    c == b' '
}

fn is_ows(c: u8) -> bool {
    c == b' ' || c == b'\t'
}

fn is_lcalpha(c: u8) -> bool {
    c.is_ascii_lowercase()
}

fn is_tchar(c: u8) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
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
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
                | b':'
                | b'/'
        )
}

/// ASCII whitespace that the lenient byte sequence parser skips.
fn is_lenient_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

// The parser state. Each function reads from `pos` and moves it past what it
// read. It returns `None` on a syntax error.

struct Parser<'a> {
    input: &'a [u8],
    pos: usize,
    strict: bool,
}

impl<'a> Parser<'a> {
    fn new(input: &'a [u8], strict: bool) -> Self {
        Parser {
            input,
            pos: 0,
            strict,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.input.get(self.pos).copied()
    }

    fn at_end(&self) -> bool {
        self.pos >= self.input.len()
    }

    fn skip_sp(&mut self) {
        while self.peek().is_some_and(is_sp) {
            self.pos += 1;
        }
    }

    fn skip_ows(&mut self) {
        while self.peek().is_some_and(is_ows) {
            self.pos += 1;
        }
    }

    /// `bare-item = integer / decimal / string / token / byte-sequence / boolean`
    fn parse_bare_item(&mut self) -> Option<BareItem> {
        match self.peek()? {
            b'-' | b'0'..=b'9' => self.parse_number(),
            b'"' => self.parse_string().map(BareItem::String),
            b'a'..=b'z' | b'A'..=b'Z' | b'*' => self.parse_token().map(BareItem::Token),
            b':' => self.parse_byte_sequence().map(BareItem::ByteSequence),
            b'?' => self.parse_boolean().map(BareItem::Boolean),
            _ => None,
        }
    }

    /// `integer` or `decimal`, read as one of them.
    fn parse_number(&mut self) -> Option<BareItem> {
        let negative = self.peek() == Some(b'-');
        if negative {
            self.pos += 1;
        }
        let digits_start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        let int_digits = &self.input[digits_start..self.pos];
        if int_digits.is_empty() {
            return None;
        }
        if self.peek() != Some(b'.') {
            // An integer has at most 15 digits.
            if int_digits.len() > 15 {
                return None;
            }
            let magnitude = parse_digits(int_digits)?;
            let value = if negative { -magnitude } else { magnitude };
            return Some(BareItem::Integer(value));
        }
        // A decimal has at most 12 integer digits.
        if int_digits.len() > 12 {
            return None;
        }
        self.pos += 1;
        let frac_start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        let frac_digits = &self.input[frac_start..self.pos];
        if frac_digits.is_empty() {
            // Lenient mode accepts `1.` at the end of the input.
            if !self.strict && self.at_end() {
                let whole = parse_digits(int_digits)? * 1000;
                return Some(BareItem::Decimal(if negative { -whole } else { whole }));
            }
            return None;
        }
        if frac_digits.len() > 3 {
            return None;
        }
        let whole = parse_digits(int_digits)?;
        let mut fraction = parse_digits(frac_digits)?;
        // Scale the fraction to thousandths: "5" is 500, "25" is 250.
        for _ in frac_digits.len()..3 {
            fraction *= 10;
        }
        let magnitude = whole.checked_mul(1000)?.checked_add(fraction)?;
        if magnitude > DECIMAL_MAX_THOUSANDTHS {
            return None;
        }
        Some(BareItem::Decimal(if negative {
            -magnitude
        } else {
            magnitude
        }))
    }

    /// `string = DQUOTE *( chr ) DQUOTE`, with `\"` and `\\` escapes.
    fn parse_string(&mut self) -> Option<String> {
        if self.peek() != Some(b'"') {
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        loop {
            let c = self.peek()?;
            self.pos += 1;
            match c {
                b'"' => return Some(out),
                b'\\' => {
                    let escaped = self.peek()?;
                    self.pos += 1;
                    if escaped != b'"' && escaped != b'\\' {
                        return None;
                    }
                    out.push(char::from(escaped));
                }
                0x20..=0x7e => out.push(char::from(c)),
                _ => return None,
            }
        }
    }

    /// `token = ( ALPHA / "*" ) *tchar`
    fn parse_token(&mut self) -> Option<String> {
        let start = self.pos;
        match self.peek()? {
            b'a'..=b'z' | b'A'..=b'Z' | b'*' => self.pos += 1,
            _ => return None,
        }
        while self.peek().is_some_and(is_tchar) {
            self.pos += 1;
        }
        let text = self.input.get(start..self.pos)?;
        String::from_utf8(text.to_vec()).ok()
    }

    /// `byte-sequence = ":" *(base64) ":"`
    fn parse_byte_sequence(&mut self) -> Option<Vec<u8>> {
        if self.peek() != Some(b':') {
            return None;
        }
        self.pos += 1;
        let start = self.pos;
        let end = self.input[start..].iter().position(|&c| c == b':')? + start;
        let body = &self.input[start..end];
        self.pos = end + 1;
        if self.strict {
            decode_base64_strict(body)
        } else {
            decode_base64_lenient(body)
        }
    }

    /// `boolean = "?" ( "0" / "1" )`
    fn parse_boolean(&mut self) -> Option<bool> {
        if self.peek() != Some(b'?') {
            return None;
        }
        self.pos += 1;
        match self.peek()? {
            b'0' => {
                self.pos += 1;
                Some(false)
            }
            b'1' => {
                self.pos += 1;
                Some(true)
            }
            _ => None,
        }
    }

    /// `key = ( lcalpha / "*" ) *( lcalpha / DIGIT / "_" / "-" / "." / "*" )`
    fn parse_key(&mut self) -> Option<String> {
        match self.peek()? {
            c if is_lcalpha(c) || c == b'*' => self.pos += 1,
            _ => return None,
        }
        let start = self.pos - 1;
        while self.peek().is_some_and(|c| {
            is_lcalpha(c) || c.is_ascii_digit() || matches!(c, b'_' | b'-' | b'.' | b'*')
        }) {
            self.pos += 1;
        }
        let text = self.input.get(start..self.pos)?;
        String::from_utf8(text.to_vec()).ok()
    }

    /// `parameters = *( ";" *SP parameter )`
    fn parse_parameters(&mut self) -> Option<Parameters> {
        let mut params: Parameters = Vec::new();
        while self.peek() == Some(b';') {
            self.pos += 1;
            self.skip_sp();
            let key = self.parse_key()?;
            let value = if self.peek() == Some(b'=') {
                self.pos += 1;
                self.parse_bare_item()?
            } else {
                BareItem::Boolean(true)
            };
            insert_or_replace(&mut params, key, value);
        }
        Some(params)
    }

    /// `parameterized-item = bare-item parameters`
    fn parse_item(&mut self) -> Option<ParameterizedItem> {
        let item = self.parse_bare_item()?;
        let params = self.parse_parameters()?;
        Some(ParameterizedItem { item, params })
    }

    /// `inner-list = "(" *SP [ parameterized-item *( 1*SP parameterized-item ) *SP ] ")" parameters`
    fn parse_inner_list(&mut self) -> Option<InnerList> {
        if self.peek() != Some(b'(') {
            return None;
        }
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            self.skip_sp();
            if self.peek() == Some(b')') {
                self.pos += 1;
                let params = self.parse_parameters()?;
                return Some(InnerList { items, params });
            }
            items.push(self.parse_item()?);
            match self.peek() {
                Some(b' ') | Some(b')') => {}
                _ => return None,
            }
        }
    }

    /// `item-or-inner-list = inner-list / parameterized-item`
    fn parse_item_or_inner_list(&mut self) -> Option<ParameterizedMember> {
        if self.peek() == Some(b'(') {
            self.parse_inner_list().map(ParameterizedMember::InnerList)
        } else {
            self.parse_item().map(ParameterizedMember::Item)
        }
    }
}

/// Parses ASCII digits into a number. Returns `None` on overflow.
fn parse_digits(digits: &[u8]) -> Option<i64> {
    let mut value: i64 = 0;
    for &c in digits {
        value = value.checked_mul(10)?.checked_add(i64::from(c - b'0'))?;
    }
    Some(value)
}

/// Sets `key` to `value`. An existing key keeps its position.
fn insert_or_replace(params: &mut Parameters, key: String, value: BareItem) {
    match params.iter_mut().find(|(existing, _)| *existing == key) {
        Some(entry) => entry.1 = value,
        None => params.push((key, value)),
    }
}

/// Strict base64 for a byte sequence. The body must have a multiple of four
/// characters, `=` may appear only as padding at the end, and the unused bits
/// of the last group must be zero.
fn decode_base64_strict(body: &[u8]) -> Option<Vec<u8>> {
    if !body.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() / 4 * 3);
    let groups = body.len() / 4;
    for (index, group) in body.chunks_exact(4).enumerate() {
        let last = index + 1 == groups;
        let pad = group.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 0 && (!last || pad > 2) {
            return None;
        }
        let mut bits: u32 = 0;
        for &c in &group[..4 - pad] {
            bits = (bits << 6) | u32::from(base64_value(c)?);
        }
        bits <<= 6 * pad as u32;
        match pad {
            0 => {
                out.push((bits >> 16) as u8);
                out.push((bits >> 8) as u8);
                out.push(bits as u8);
            }
            1 => {
                // Two bytes; the low 2 bits of the last character are unused.
                if bits & 0xff != 0 {
                    return None;
                }
                out.push((bits >> 16) as u8);
                out.push((bits >> 8) as u8);
            }
            _ => {
                // One byte; the low 4 bits of the second character are unused.
                if bits & 0xffff != 0 {
                    return None;
                }
                out.push((bits >> 16) as u8);
            }
        }
    }
    Some(out)
}

/// The value of one base64 character, or `None` if it is not in the alphabet.
fn base64_value(c: u8) -> Option<u8> {
    match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Lenient base64 for a byte sequence. Whitespace is skipped, `.` stands for
/// `=`, and the padding may be missing or partial. The rest is decoded as the
/// web platform decodes base64 (see `base64_decode_forgiving`).
fn decode_base64_lenient(body: &[u8]) -> Option<Vec<u8>> {
    let mut text = String::with_capacity(body.len());
    for &c in body {
        if is_lenient_space(c) {
            continue;
        }
        let c = if c == b'.' { b'=' } else { c };
        if c != b'=' && base64_value(c).is_none() {
            return None;
        }
        text.push(char::from(c));
    }
    // Padding is removed first, so that the forgiving decoder sees data only.
    let data = text.trim_end_matches('=');
    base64_decode_forgiving(data)
}

/// Parses an item. `strict` selects the strict parser. Same as the RFC 9651
/// `parse-item`, with the lenient rules above.
pub fn decode_item(input: &[u8], strict: bool) -> Option<ParameterizedItem> {
    let mut parser = Parser::new(input, strict);
    parser.skip_sp();
    let item = parser.parse_item()?;
    parser.skip_sp();
    if !parser.at_end() {
        return None;
    }
    Some(item)
}

/// Parses a list. An empty input is an empty list.
pub fn decode_list(input: &[u8], strict: bool) -> Option<List> {
    let mut parser = Parser::new(input, strict);
    let mut list = Vec::new();
    parser.skip_sp();
    if parser.at_end() {
        return Some(list);
    }
    loop {
        list.push(parser.parse_item_or_inner_list()?);
        parser.skip_ows();
        if parser.at_end() {
            return Some(list);
        }
        if parser.peek() != Some(b',') {
            return None;
        }
        parser.pos += 1;
        parser.skip_ows();
        if parser.at_end() {
            // A trailing comma.
            return None;
        }
    }
}

/// Parses a dictionary. An empty input is an empty dictionary.
pub fn decode_dictionary(input: &[u8], strict: bool) -> Option<Dictionary> {
    let mut parser = Parser::new(input, strict);
    let mut members: Vec<(String, ParameterizedMember)> = Vec::new();
    parser.skip_sp();
    if parser.at_end() {
        return Some(Dictionary { members });
    }
    loop {
        let key = parser.parse_key()?;
        let member = if parser.peek() == Some(b'=') {
            parser.pos += 1;
            parser.parse_item_or_inner_list()?
        } else {
            // A key without a value is a true boolean.
            let params = parser.parse_parameters()?;
            ParameterizedMember::Item(ParameterizedItem {
                item: BareItem::Boolean(true),
                params,
            })
        };
        match members.iter_mut().find(|(existing, _)| *existing == key) {
            Some(entry) => entry.1 = member,
            None => members.push((key, member)),
        }
        parser.skip_ows();
        if parser.at_end() {
            return Some(Dictionary { members });
        }
        if parser.peek() != Some(b',') {
            return None;
        }
        parser.pos += 1;
        parser.skip_ows();
        if parser.at_end() {
            return None;
        }
    }
}

// Serialization. Each function returns `None` for a value that cannot be
// serialized, as RFC 9651 section 4.1 says.

fn serialize_key(key: &str) -> Option<String> {
    let bytes = key.as_bytes();
    let first = *bytes.first()?;
    if !(is_lcalpha(first) || first == b'*') {
        return None;
    }
    if !bytes[1..]
        .iter()
        .all(|&c| is_lcalpha(c) || c.is_ascii_digit() || matches!(c, b'_' | b'-' | b'.' | b'*'))
    {
        return None;
    }
    Some(key.to_string())
}

fn serialize_bare(item: &BareItem) -> Option<String> {
    match item {
        BareItem::Integer(value) => {
            if value.abs() > INTEGER_MAX {
                return None;
            }
            Some(value.to_string())
        }
        BareItem::Decimal(thousandths) => {
            if thousandths.abs() > DECIMAL_MAX_THOUSANDTHS {
                return None;
            }
            let sign = if *thousandths < 0 { "-" } else { "" };
            let magnitude = thousandths.abs();
            let whole = magnitude / 1000;
            let fraction = magnitude % 1000;
            // At least one fraction digit, and no trailing zeros beyond it.
            let mut digits = format!("{fraction:03}");
            while digits.len() > 1 && digits.ends_with('0') {
                digits.pop();
            }
            Some(format!("{sign}{whole}.{digits}"))
        }
        BareItem::String(text) => {
            let mut out = String::from("\"");
            for c in text.bytes() {
                if !(0x20..=0x7e).contains(&c) {
                    return None;
                }
                if c == b'"' || c == b'\\' {
                    out.push('\\');
                }
                out.push(char::from(c));
            }
            out.push('"');
            Some(out)
        }
        BareItem::Token(text) => {
            let bytes = text.as_bytes();
            let first = *bytes.first()?;
            if !(first.is_ascii_alphabetic() || first == b'*') {
                return None;
            }
            if !bytes.iter().all(|&c| is_tchar(c)) {
                return None;
            }
            Some(text.clone())
        }
        BareItem::ByteSequence(bytes) => Some(format!(":{}:", base64_encode_standard(bytes))),
        BareItem::Boolean(value) => Some(if *value { "?1" } else { "?0" }.to_string()),
    }
}

/// Standard base64 with padding, as RFC 4648 section 4 defines it.
fn base64_encode_standard(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let bits = (b0 << 16) | (b1 << 8) | b2;
        for index in 0..4 {
            if index <= chunk.len() {
                let shift = 18 - 6 * index;
                out.push(char::from(ALPHABET[((bits >> shift) & 0x3f) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn serialize_params(params: &Parameters) -> Option<String> {
    let mut out = String::new();
    for (key, value) in params {
        out.push(';');
        out.push_str(&serialize_key(key)?);
        if *value != BareItem::Boolean(true) {
            out.push('=');
            out.push_str(&serialize_bare(value)?);
        }
    }
    Some(out)
}

fn serialize_parameterized(item: &ParameterizedItem) -> Option<String> {
    Some(format!(
        "{}{}",
        serialize_bare(&item.item)?,
        serialize_params(&item.params)?
    ))
}

fn serialize_inner_list(list: &InnerList) -> Option<String> {
    let mut parts = Vec::with_capacity(list.items.len());
    for item in &list.items {
        parts.push(serialize_parameterized(item)?);
    }
    Some(format!(
        "({}){}",
        parts.join(" "),
        serialize_params(&list.params)?
    ))
}

fn serialize_member(member: &ParameterizedMember) -> Option<String> {
    match member {
        ParameterizedMember::Item(item) => serialize_parameterized(item),
        ParameterizedMember::InnerList(list) => serialize_inner_list(list),
    }
}

/// Serializes a bare item. Same as `SerializeItem(ItemView)` in the C++ API.
pub fn serialize_bare_item(item: &BareItem) -> Option<String> {
    serialize_bare(item)
}

/// Serializes an item with its parameters. Same as `SerializeItem()`.
pub fn serialize_item(item: &ParameterizedItem) -> Option<String> {
    serialize_parameterized(item)
}

/// Serializes a list. Same as `SerializeList()`.
pub fn serialize_list(list: &List) -> Option<String> {
    let mut parts = Vec::with_capacity(list.len());
    for member in list {
        parts.push(serialize_member(member)?);
    }
    Some(parts.join(", "))
}

/// Serializes a dictionary. Same as `SerializeDictionary()`.
pub fn serialize_dictionary(dictionary: &Dictionary) -> Option<String> {
    let mut parts = Vec::with_capacity(dictionary.members.len());
    for (key, member) in &dictionary.members {
        let key = serialize_key(key)?;
        let value = match member {
            // A true boolean with no parameters is written as the key alone.
            ParameterizedMember::Item(ParameterizedItem {
                item: BareItem::Boolean(true),
                params,
            }) => format!("{}{}", key, serialize_params(params)?),
            _ => format!("{}={}", key, serialize_member(member)?),
        };
        parts.push(value);
    }
    Some(parts.join(", "))
}

/// Returns the name of an item type. Same as `ItemTypeToString()`. The names
/// are those of RFC 9651 section 3.3.
pub fn item_type_to_string(item_type: ItemType) -> &'static str {
    match item_type {
        ItemType::Integer => "Integer",
        ItemType::Decimal => "Decimal",
        ItemType::String => "String",
        ItemType::Token => "Token",
        ItemType::ByteSequence => "Byte Sequence",
        ItemType::Boolean => "Boolean",
    }
}

// Builder helpers. These match the C++ functions in the `sfv` namespace of
// `structured_headers.cc`, which the Rust side of that library called. Each
// pushes a value and returns a reference into the container, so the caller
// can fill it in. The C++ code returns a reference in every case; here the
// reference is an `Option`, which is always `Some` after a push.

/// Appends an item to a list and returns it. Same as `list_append_item()`.
pub fn list_append_item(list: &mut List) -> Option<&mut ParameterizedItem> {
    list.push(ParameterizedMember::Item(ParameterizedItem {
        item: BareItem::Integer(0),
        params: Vec::new(),
    }));
    match list.last_mut() {
        Some(ParameterizedMember::Item(item)) => Some(item),
        _ => None,
    }
}

/// Appends an empty inner list to a list and returns it. Same as
/// `list_append_inner_list()`.
pub fn list_append_inner_list(list: &mut List) -> Option<&mut InnerList> {
    list.push(ParameterizedMember::InnerList(InnerList::default()));
    match list.last_mut() {
        Some(ParameterizedMember::InnerList(inner)) => Some(inner),
        _ => None,
    }
}

/// Appends a member with `key` to a dictionary, and returns its item. Same as
/// `dictionary_append_item()`.
pub fn dictionary_append_item<'a>(
    dictionary: &'a mut Dictionary,
    key: &str,
) -> Option<&'a mut ParameterizedItem> {
    dictionary.members.push((
        key.to_string(),
        ParameterizedMember::Item(ParameterizedItem {
            item: BareItem::Integer(0),
            params: Vec::new(),
        }),
    ));
    match dictionary.members.last_mut().map(|(_, member)| member) {
        Some(ParameterizedMember::Item(item)) => Some(item),
        _ => None,
    }
}

/// Sets the member at `index` to an item with no parameters, if it is not
/// already one, and returns it. Parameters of an existing item are cleared.
/// Returns `None` if `index` is out of range, or if the member is an inner
/// list. Same as `dictionary_set_item()`, which throws for an index out of
/// range.
pub fn dictionary_set_item(
    dictionary: &mut Dictionary,
    index: usize,
) -> Option<&mut ParameterizedItem> {
    let (_, member) = dictionary.members.get_mut(index)?;
    if let ParameterizedMember::Item(item) = member {
        item.params.clear();
    } else {
        *member = ParameterizedMember::Item(ParameterizedItem {
            item: BareItem::Integer(0),
            params: Vec::new(),
        });
    }
    match member {
        ParameterizedMember::Item(item) => Some(item),
        ParameterizedMember::InnerList(_) => None,
    }
}

/// Appends a member with `key` that is an empty inner list, and returns the
/// inner list. Same as `dictionary_append_inner_list()`.
pub fn dictionary_append_inner_list<'a>(
    dictionary: &'a mut Dictionary,
    key: &str,
) -> Option<&'a mut InnerList> {
    dictionary.members.push((
        key.to_string(),
        ParameterizedMember::InnerList(InnerList::default()),
    ));
    match dictionary.members.last_mut().map(|(_, member)| member) {
        Some(ParameterizedMember::InnerList(inner)) => Some(inner),
        _ => None,
    }
}

/// Makes the member at `index` an empty inner list, and returns it. Returns
/// `None` if `index` is out of range, or if the member is an item after all.
/// Same as `dictionary_set_inner_list()`.
pub fn dictionary_set_inner_list(
    dictionary: &mut Dictionary,
    index: usize,
) -> Option<&mut InnerList> {
    let (_, member) = dictionary.members.get_mut(index)?;
    if let ParameterizedMember::InnerList(inner) = member {
        inner.items.clear();
        inner.params.clear();
    } else {
        *member = ParameterizedMember::InnerList(InnerList::default());
    }
    match member {
        ParameterizedMember::InnerList(inner) => Some(inner),
        ParameterizedMember::Item(_) => None,
    }
}

/// Appends an item to an inner list and returns it. Same as
/// `inner_list_append_item()`.
pub fn inner_list_append_item(
    items: &mut Vec<ParameterizedItem>,
) -> Option<&mut ParameterizedItem> {
    items.push(ParameterizedItem {
        item: BareItem::Integer(0),
        params: Vec::new(),
    });
    items.last_mut()
}

/// Appends a parameter with `key` and returns its value. Same as
/// `params_append()`. A key that is already present is not merged: the C++
/// code appends a second entry, and this port does the same.
pub fn params_append<'a>(params: &'a mut Parameters, key: &str) -> Option<&'a mut BareItem> {
    params.push((key.to_string(), BareItem::Boolean(false)));
    params.last_mut().map(|(_, value)| value)
}

/// Returns the value of the parameter at `index`, or `None` if it is out of
/// range. Same as `params_get()`.
pub fn params_get(params: &mut Parameters, index: usize) -> Option<&mut BareItem> {
    params.get_mut(index).map(|(_, value)| value)
}

/// Sets a bare item to a boolean. Same as `set_bare_item_boolean()`.
pub fn set_bare_item_boolean(out: &mut BareItem, value: bool) {
    *out = BareItem::Boolean(value);
}

/// Sets a bare item to an integer. Same as `set_bare_item_integer()`.
pub fn set_bare_item_integer(out: &mut BareItem, value: i64) {
    *out = BareItem::Integer(value);
}

/// Sets a bare item to a decimal. The value is rounded to thousandths, and
/// `NaN` or infinities are stored as zero. Same as `set_bare_item_decimal()`,
/// which the C++ API takes as a double.
pub fn set_bare_item_decimal(out: &mut BareItem, value: f64) {
    let thousandths = if value.is_finite() {
        (value * 1000.0).round() as i64
    } else {
        0
    };
    *out = BareItem::Decimal(thousandths);
}

/// Sets a bare item to a string. Same as `set_bare_item_string()`.
pub fn set_bare_item_string(out: &mut BareItem, value: &str) {
    *out = BareItem::String(value.to_string());
}

/// Sets a bare item to a token. Same as `set_bare_item_token()`.
pub fn set_bare_item_token(out: &mut BareItem, value: &str) {
    *out = BareItem::Token(value.to_string());
}

/// Sets a bare item to a byte sequence. Same as
/// `set_bare_item_byte_sequence()`.
pub fn set_bare_item_byte_sequence(out: &mut BareItem, value: &[u8]) {
    *out = BareItem::ByteSequence(value.to_vec());
}
