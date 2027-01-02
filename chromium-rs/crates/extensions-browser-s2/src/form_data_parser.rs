// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/api/web_request/form_data_parser.h` and `.cc`:
//! parses the body of a POST request, in the two encodings of HTML forms.
//!
//! The C++ code matches the body with RE2 patterns. Here each pattern is a
//! small matcher that gives the same result for the patterns in the C++ file.
//! The matchers work on bytes, and `.` matches any byte except `\n`. A
//! pattern match that the C++ computes with leftmost-first alternation is
//! written out in the order that RE2 tries it. See the crate documentation for
//! the details.
//!
//! The source is copied into the parser, so the caller does not need to keep
//! it alive, unlike the `string_view` of the C++ code.

use net_http_s1::http_request_headers::{HttpRequestHeaders, CONTENT_TYPE};

use chromium_base::escape::{unescape_binary_url_component, unescape_rule};
use chromium_base::strings::is_string_utf8;

/// `kContentDisposition`.
const CONTENT_DISPOSITION: &[u8] = b"content-disposition:";

/// `kCRLF`.
const CRLF: &[u8] = b"\r\n";

/// `kContentTypeOctetString`.
const CONTENT_TYPE_OCTET_STRING: &[u8] = b"Content-Type: application/octet-stream\r\n";

/// The value of one name-value pair, as `base::Value` holds it: a string, or a
/// binary blob. `Null` is the value before any pair is read.
///
/// The text is kept as bytes, because form data need not be UTF-8. Strings
/// are `Vec<u8>` here, and `base::Value` has no binary type in `chromium-base`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FormDataValue {
    /// The value of the `base::Value` that is not set.
    #[default]
    Null,
    /// `base::Value` holding a string.
    String(Vec<u8>),
    /// `base::Value` holding a binary blob.
    Binary(Vec<u8>),
}

/// `FormDataParser::Result`: one name-value pair.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormDataResult {
    name: Vec<u8>,
    value: FormDataValue,
}

impl FormDataResult {
    /// `name()`.
    pub fn name(&self) -> &[u8] {
        &self.name
    }

    /// `take_value()`: moves the value out. The result holds `Null` after.
    pub fn take_value(&mut self) -> FormDataValue {
        std::mem::take(&mut self.value)
    }

    /// `set_name(std::string_view)`.
    pub fn set_name(&mut self, name: &[u8]) {
        self.name = name.to_vec();
    }

    /// `SetBinaryValue(std::string_view)`.
    pub fn set_binary_value(&mut self, value: &[u8]) {
        self.value = FormDataValue::Binary(value.to_vec());
    }

    /// `SetStringValue(std::string)`.
    pub fn set_string_value(&mut self, value: Vec<u8>) {
        self.value = FormDataValue::String(value);
    }
}

/// `FormDataParser`: parses the body of a POST request into name-value pairs.
pub trait FormDataParser {
    /// Returns true if there was some data, it was well formed and all was
    /// read.
    fn all_data_read_ok(&self) -> bool;

    /// Gets the next name-value pair from the source data and stores it in
    /// `result`. Returns true if a pair was found. Callers must have previously
    /// successfully called [`FormDataParser::set_source`].
    fn get_next_name_value(&mut self, result: &mut FormDataResult) -> bool;

    /// Sets the source of the data to be parsed. Returns true on success. The
    /// multipart parser accepts the source in chunks, and the chunks are read
    /// in order.
    fn set_source(&mut self, source: &[u8]) -> bool;
}

/// `FormDataParser::Create(const net::HttpRequestHeaders&)`.
pub fn create(request_headers: &HttpRequestHeaders) -> Option<Box<dyn FormDataParser>> {
    create_from_content_type_header(request_headers.get_header(CONTENT_TYPE).as_deref())
}

/// `FormDataParser::CreateFromContentTypeHeader`. `None` as the header means
/// "application/x-www-form-urlencoded". Returns `None` on failure.
pub fn create_from_content_type_header(
    content_type_header: Option<&[u8]>,
) -> Option<Box<dyn FormDataParser>> {
    enum ParserChoice {
        UrlEncoded,
        Multipart,
        ErrorChoice,
    }
    let mut choice = ParserChoice::ErrorChoice;
    let mut boundary: Vec<u8> = Vec::new();
    match content_type_header {
        None => choice = ParserChoice::UrlEncoded,
        Some(header) => {
            let content_type = substr(header, 0, find_byte_from(header, b';', 0));
            if content_type.eq_ignore_ascii_case(b"application/x-www-form-urlencoded") {
                choice = ParserChoice::UrlEncoded;
            } else if content_type.eq_ignore_ascii_case(b"multipart/form-data") {
                let Some(mut offset) = find_subslice(header, b"boundary=") else {
                    // Malformed header.
                    return None;
                };
                offset += b"boundary=".len();
                // The count is the absolute position of the next ';', which is
                // passed as the length. A parameter after the boundary is
                // therefore kept in the boundary text.
                boundary = substr(header, offset, find_byte_from(header, b';', offset)).to_vec();
                if !boundary.is_empty() {
                    choice = ParserChoice::Multipart;
                }
            }
        }
    }
    // Other cases are unparseable, including when the content type is
    // "text/plain".
    match choice {
        ParserChoice::UrlEncoded => Some(Box::new(FormDataParserUrlEncoded::new())),
        ParserChoice::Multipart => Some(Box::new(FormDataParserMultipart::new(&boundary))),
        ParserChoice::ErrorChoice => None,
    }
}

/// `FormDataParserUrlEncoded`: the parser of `application/x-www-form-urlencoded`.
#[derive(Debug, Default)]
pub struct FormDataParserUrlEncoded {
    /// The unread part of the source, `source_`.
    source: Input,
    /// `source_set_`.
    source_set: bool,
    /// `source_malformed_`.
    source_malformed: bool,
}

impl FormDataParserUrlEncoded {
    /// `FormDataParserUrlEncoded()`.
    pub fn new() -> Self {
        Self::default()
    }
}

impl FormDataParser for FormDataParserUrlEncoded {
    /// `AllDataReadOK()`: all OK means we read the whole source.
    fn all_data_read_ok(&self) -> bool {
        self.source_set && self.source.is_empty() && !self.source_malformed
    }

    /// `GetNextNameValue(Result*)`.
    fn get_next_name_value(&mut self, result: &mut FormDataResult) -> bool {
        if !self.source_set || self.source_malformed {
            return false;
        }
        let matched = get_patterns()
            .match_url_encoded(self.source.rest())
            .map(|(name, value, consumed)| (name.to_vec(), value.to_vec(), consumed));
        let success = matched.is_some();
        if let Some((name, value, consumed)) = matched {
            self.source.skip(consumed);
            let unescaped_name =
                unescape_binary_url_component(&name, unescape_rule::REPLACE_PLUS_WITH_SPACE);
            result.set_name(&unescaped_name);
            let unescaped_value =
                unescape_binary_url_component(&value, unescape_rule::REPLACE_PLUS_WITH_SPACE);
            if is_string_utf8(&unescaped_value) {
                result.set_string_value(unescaped_value);
            } else {
                result.set_binary_value(&unescaped_value);
            }
        }
        match self.source.rest().first() {
            Some(b'&') => self.source.skip(1),       // Remove the leading '&'.
            Some(_) => self.source_malformed = true, // '&' missing between two pairs.
            None => {}
        }
        success && !self.source_malformed
    }

    /// `SetSource(std::string_view)`. This parser takes one source only.
    fn set_source(&mut self, source: &[u8]) -> bool {
        if self.source_set {
            return false; // We do not allow multiple sources for this parser.
        }
        self.source = Input::new(source);
        self.source_set = true;
        self.source_malformed = false;
        true
    }
}

/// The state of [`FormDataParserMultipart`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MultipartState {
    /// No input read yet.
    Init,
    /// Ready to call `get_next_name_value`.
    Ready,
    /// Read the input until the end.
    Finished,
    /// Waiting until a new source is set.
    Suspend,
    Error,
}

/// `FormDataParserMultipart`: the parser of `multipart/form-data`.
#[derive(Debug)]
pub struct FormDataParserMultipart {
    /// `dash_boundary_separator_`: "--" followed by the boundary.
    dash_boundary_separator: Vec<u8>,
    state: MultipartState,
    /// The unread part of the source, `source_`. The parsed message can be
    /// split into multiple sources, which are read in order.
    source: Input,
}

impl FormDataParserMultipart {
    /// `FormDataParserMultipart(const std::string& boundary_separator)`.
    pub fn new(boundary_separator: &[u8]) -> Self {
        let mut dash_boundary_separator = b"--".to_vec();
        dash_boundary_separator.extend_from_slice(boundary_separator);
        Self {
            dash_boundary_separator,
            state: MultipartState::Init,
            source: Input::default(),
        }
    }

    /// `TryReadHeader(name, value, value_assigned, value_is_binary)`. Reads one
    /// header of a body part. Returns true iff a header was consumed, or the
    /// octet-stream content type was. `name` and `value` are set when the
    /// content disposition has them.
    fn try_read_header(
        &mut self,
        name: &mut Vec<u8>,
        value: &mut Vec<u8>,
        value_assigned: &mut bool,
        value_is_binary: &mut bool,
    ) -> bool {
        *value_assigned = false;
        *value_is_binary = false;
        // Support Content-Type: application/octet-stream. Form data with this
        // content type is represented as string of bytes.
        if self.source.consume_prefix(CONTENT_TYPE_OCTET_STRING) {
            *value_is_binary = true;
            return true;
        }
        let header_start = self.source.pos;
        let Some(consumed) = get_patterns().match_header_pattern(self.source.rest()) else {
            return false;
        };
        self.source.skip(consumed);
        // (*) After this point we must return true, because we consumed one
        // header. Subtract 2 for the trailing "\r\n".
        let header = self
            .source
            .bytes
            .get(header_start..self.source.pos.saturating_sub(2))
            .unwrap_or_default();
        if !starts_with_pattern(header, |text| {
            get_patterns().match_content_disposition_pattern(text)
        }) {
            return true; // Skip headers that don't describe the content-disposition.
        }
        let Some(name_group) = find_quoted_group(header, CONTENT_DISPOSITION.len(), b"name=\"")
        else {
            self.state = MultipartState::Error;
            return true; // See (*) for why true.
        };
        *name = name_group.to_vec();
        if let Some(value_group) =
            find_quoted_group(header, CONTENT_DISPOSITION.len(), b"filename=\"")
        {
            *value = value_group.to_vec();
            *value_assigned = true;
        }
        true
    }

    /// `FinishReadingPart(data)`: helper of `get_next_name_value`. Expects that
    /// the input starts with the data portion of a body part, and reads it up to
    /// the end of that part. If `data` is given, it is set to the data portion.
    /// Returns true iff the reading was successful.
    fn finish_reading_part(&mut self, data: Option<&mut Vec<u8>>) -> bool {
        let orig_pos = self.source.pos;
        while !self.source.starts_with(&self.dash_boundary_separator) {
            let crlf_free = get_patterns().match_crlf_free_pattern(self.source.rest());
            self.source.skip(crlf_free);
            if !self.source.consume_prefix(CRLF) {
                self.state = MultipartState::Error;
                return false;
            }
        }
        if let Some(data) = data {
            if orig_pos == self.source.pos {
                // No data in this body part.
                self.state = MultipartState::Error;
                return false;
            }
            // Return the data consumed, minus two bytes for the trailing "\r\n".
            *data = self
                .source
                .bytes
                .get(orig_pos..self.source.pos.saturating_sub(2))
                .unwrap_or_default()
                .to_vec();
        }
        // Finally, read the dash-boundary and either skip to the next body
        // part, or finish reading the source.
        let dash_found = self.source.consume_prefix(&self.dash_boundary_separator);
        assert!(dash_found, "CHECK failed: the dash-boundary is next");
        if starts_with_pattern(self.source.rest(), |text| {
            get_patterns().match_closing_pattern(text)
        }) {
            let closing = get_patterns().match_closing_pattern(self.source.rest());
            assert!(
                closing.is_some(),
                "CHECK failed: the closing pattern is next"
            );
            self.source.skip(closing.unwrap_or_default());
            if let Some(epilogue) = get_patterns().match_epilogue_pattern(self.source.rest()) {
                self.source.skip(epilogue);
                self.state = MultipartState::Finished;
            } else {
                self.state = MultipartState::Error;
            }
        } else {
            // Next body part ahead.
            match get_patterns().match_transfer_padding_pattern(self.source.rest()) {
                Some(padding) => self.source.skip(padding),
                None => self.state = MultipartState::Error,
            }
        }
        self.state != MultipartState::Error
    }
}

impl FormDataParser for FormDataParserMultipart {
    /// `AllDataReadOK()`.
    fn all_data_read_ok(&self) -> bool {
        self.state == MultipartState::Finished
    }

    /// `GetNextNameValue(Result*)`.
    fn get_next_name_value(&mut self, result: &mut FormDataResult) -> bool {
        if self.source.is_empty() || self.state != MultipartState::Ready {
            return false;
        }
        // 1. Read body-part headers.
        let mut name: Vec<u8> = Vec::new();
        let mut value: Vec<u8> = Vec::new();
        let mut value_assigned = false;
        let mut value_is_binary = false;
        loop {
            let mut value_assigned_temp = false;
            let mut value_is_binary_temp = false;
            if !self.try_read_header(
                &mut name,
                &mut value,
                &mut value_assigned_temp,
                &mut value_is_binary_temp,
            ) {
                break;
            }
            value_is_binary |= value_is_binary_temp;
            value_assigned |= value_assigned_temp;
        }
        if name.is_empty() || self.state == MultipartState::Error {
            self.state = MultipartState::Error;
            return false;
        }
        // 2. Read the trailing CRLF after headers.
        if !self.source.consume_prefix(CRLF) {
            self.state = MultipartState::Error;
            return false;
        }
        // 3. Read the data of this body part, i.e., everything until the first
        // dash-boundary.
        let return_value = if value_assigned && self.source.is_empty() {
            // Wait for a new source.
            self.state = MultipartState::Suspend;
            true
        } else if value_assigned {
            self.finish_reading_part(None)
        } else {
            self.finish_reading_part(Some(&mut value))
        };
        result.set_name(&unescape_binary_url_component(&name, unescape_rule::NORMAL));
        if value_assigned {
            // Hold the filename as the value.
            result.set_string_value(value);
        } else if value_is_binary {
            result.set_binary_value(&value);
        } else {
            result.set_string_value(value);
        }
        return_value
    }

    /// `SetSource(std::string_view)`.
    fn set_source(&mut self, source: &[u8]) -> bool {
        if !self.source.is_empty() {
            return false;
        }
        self.source = Input::new(source);
        match self.state {
            MultipartState::Init => {
                // Seek behind the preamble.
                while !self.source.starts_with(&self.dash_boundary_separator) {
                    match get_patterns().match_preamble_pattern(self.source.rest()) {
                        Some(len) => self.source.skip(len),
                        None => {
                            self.state = MultipartState::Error;
                            break;
                        }
                    }
                }
                // Read dash-boundary, transfer padding, and CRLF.
                if self.state != MultipartState::Error {
                    let dash_found = self.source.consume_prefix(&self.dash_boundary_separator);
                    let padding = if dash_found {
                        get_patterns().match_transfer_padding_pattern(self.source.rest())
                    } else {
                        None
                    };
                    match padding {
                        Some(len) => {
                            self.source.skip(len);
                            self.state = MultipartState::Ready;
                        }
                        None => self.state = MultipartState::Error,
                    }
                }
            }
            MultipartState::Ready => {} // Nothing to do.
            MultipartState::Suspend => {
                let ok = self.finish_reading_part(None);
                self.state = if ok {
                    MultipartState::Ready
                } else {
                    MultipartState::Error
                };
            }
            MultipartState::Finished | MultipartState::Error => {
                self.state = MultipartState::Error;
            }
        }
        self.state != MultipartState::Error
    }
}

/// The unread part of a source: the `std::string_view source_` of the C++ code,
/// with a copy of the bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Input {
    bytes: Vec<u8>,
    /// Where the unread part starts.
    pos: usize,
}

impl Input {
    fn new(bytes: &[u8]) -> Self {
        Self {
            bytes: bytes.to_vec(),
            pos: 0,
        }
    }

    /// The unread part.
    fn rest(&self) -> &[u8] {
        self.bytes.get(self.pos..).unwrap_or_default()
    }

    fn is_empty(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    /// `remove_prefix(n)`.
    fn skip(&mut self, n: usize) {
        self.pos = self.pos.saturating_add(n).min(self.bytes.len());
    }

    fn starts_with(&self, prefix: &[u8]) -> bool {
        self.rest().starts_with(prefix)
    }

    /// `ConsumePrefix(&str, prefix)`.
    fn consume_prefix(&mut self, prefix: &[u8]) -> bool {
        if !self.starts_with(prefix) {
            return false;
        }
        self.skip(prefix.len());
        true
    }
}

/// `std::string::substr(pos, count)` for the positions of the callers. A count
/// past the end is cut at the end, as in C++.
fn substr(text: &[u8], pos: usize, count: usize) -> &[u8] {
    let pos = pos.min(text.len());
    let end = pos.saturating_add(count).min(text.len());
    text.get(pos..end).unwrap_or_default()
}

/// `std::string::find(c, pos)`: the first `byte` at or after `pos`, or
/// `usize::MAX` (`npos`).
fn find_byte_from(text: &[u8], byte: u8, pos: usize) -> usize {
    text.get(pos..)
        .and_then(|rest| rest.iter().position(|&b| b == byte))
        .map_or(usize::MAX, |offset| pos + offset)
}

/// `Patterns`: the patterns of the C++ file. The matchers below take the place
/// of the RE2 objects. The struct holds nothing, so one value is enough.
#[derive(Clone, Copy, Debug, Default)]
pub struct Patterns;

static PATTERNS: Patterns = Patterns;

/// `GetPatterns()`: the patterns, which are cached in C++ in a static.
fn get_patterns() -> &'static Patterns {
    &PATTERNS
}

impl Patterns {
    /// `([charclass]*)=([charclass]*)` matched at the start of `text`. Returns the
    /// name, the value and the length of the match. The match is the only one
    /// possible: a name or value stops where a byte that is not a unit is found,
    /// and `=` is not a unit.
    pub fn match_url_encoded<'a>(&self, text: &'a [u8]) -> Option<(&'a [u8], &'a [u8], usize)> {
        let mut name_end = 0;
        while let Some(len) = url_encoded_unit_len(text, name_end) {
            name_end += len;
        }
        if text.get(name_end) != Some(&b'=') {
            return None;
        }
        let value_start = name_end + 1;
        let mut value_end = value_start;
        while let Some(len) = url_encoded_unit_len(text, value_end) {
            value_end += len;
        }
        Some((
            text.get(..name_end)?,
            text.get(value_start..value_end)?,
            value_end,
        ))
    }

    /// `[ \t]*\r\n` at the start of `text`: the length of the match.
    pub fn match_transfer_padding_pattern(&self, text: &[u8]) -> Option<usize> {
        let blanks = text
            .iter()
            .take_while(|&&b| b == b' ' || b == b'\t')
            .count();
        if text
            .get(blanks..)
            .is_some_and(|rest| rest.starts_with(CRLF))
        {
            Some(blanks + CRLF.len())
        } else {
            None
        }
    }

    /// `--[ \t]*` at the start of `text`: the length of the match.
    pub fn match_closing_pattern(&self, text: &[u8]) -> Option<usize> {
        if !text.starts_with(b"--") {
            return None;
        }
        let blanks = text[2..]
            .iter()
            .take_while(|&&b| b == b' ' || b == b'\t')
            .count();
        Some(2 + blanks)
    }

    /// `|\r\n(?s:.)*`. The empty alternative comes first, so with leftmost-first
    /// matching the pattern always matches the empty string.
    pub fn match_epilogue_pattern(&self, _text: &[u8]) -> Option<usize> {
        Some(0)
    }

    /// `(?:[^\r]|\r+[^\r\n])*` at the start of `text`. The star always matches, so
    /// the result is the length of its longest match.
    pub fn match_crlf_free_pattern(&self, text: &[u8]) -> usize {
        let mut i = 0;
        while let Some(&byte) = text.get(i) {
            if byte != b'\r' {
                i += 1;
                continue;
            }
            // A run of CRs, which must be followed by a byte that is neither CR nor
            // LF.
            let mut end = i;
            while text.get(end) == Some(&b'\r') {
                end += 1;
            }
            match text.get(end) {
                Some(&next) if next != b'\n' => i = end + 1,
                _ => break,
            }
        }
        i
    }

    /// `.+?` at the start of `text`: one byte, unless the text is empty or starts
    /// with `\n`, which `.` does not match.
    pub fn match_preamble_pattern(&self, text: &[u8]) -> Option<usize> {
        match text.first() {
            Some(&byte) if byte != b'\n' => Some(1),
            _ => None,
        }
    }

    /// `[!-9;-~]+:(.|\r\n[\t ])*\r\n` at the start of `text`: the length of the
    /// match.
    ///
    /// The body is matched as RE2 does with leftmost-first matching, which is the
    /// longest sequence of body units that is followed by `\r\n`. Where a `\r\n`
    /// is followed by a space or a tab, the unit `\r\n[\t ]` is the only one that
    /// can go on, because after a `\r` the `.` unit would have to be followed by
    /// a `\n`, which no unit can start with. So the walk is deterministic.
    pub fn match_header_pattern(&self, text: &[u8]) -> Option<usize> {
        let name_len = text
            .iter()
            .take_while(|&&b| (b'!'..=b'9').contains(&b) || (b';'..=b'~').contains(&b))
            .count();
        if name_len == 0 || text.get(name_len) != Some(&b':') {
            return None;
        }
        let mut pos = name_len + 1;
        let mut end = None;
        loop {
            let crlf = is_crlf_at(text, pos);
            if crlf {
                // The trailing "\r\n" can end the header here.
                end = Some(pos + CRLF.len());
            }
            if crlf && matches!(text.get(pos + CRLF.len()), Some(b' ' | b'\t')) {
                pos += CRLF.len() + 1;
            } else {
                match text.get(pos) {
                    Some(&byte) if byte != b'\n' => pos += 1,
                    _ => break,
                }
            }
        }
        end
    }

    /// `(?i:content-disposition:)` at the start of `text`: the length of the match.
    pub fn match_content_disposition_pattern(&self, text: &[u8]) -> Option<usize> {
        starts_with_ignore_ascii_case(text, CONTENT_DISPOSITION)
            .then_some(CONTENT_DISPOSITION.len())
    }
}

/// `StartsWithPattern(input, pattern)`: true if `pattern` matches at the start
/// of `input`.
fn starts_with_pattern(input: &[u8], pattern: impl Fn(&[u8]) -> Option<usize>) -> bool {
    pattern(input).is_some()
}

/// The position of the first occurrence of `needle`, or `None`.
fn find_subslice(text: &[u8], needle: &[u8]) -> Option<usize> {
    text.windows(needle.len())
        .position(|window| window == needle)
}

/// Returns true if `text` starts with `prefix`, ignoring ASCII case.
fn starts_with_ignore_ascii_case(text: &[u8], prefix: &[u8]) -> bool {
    text.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// `(?:[a-zA-Z0-9$_.+!*'(),]|-|(?:%[a-fA-F0-9]{2}))`: one unit of a
/// url-encoded name or value. Returns the length of the unit at `at`.
fn url_encoded_unit_len(text: &[u8], at: usize) -> Option<usize> {
    let byte = *text.get(at)?;
    if byte.is_ascii_alphanumeric() || b"$_.+!*'(),-".contains(&byte) {
        return Some(1);
    }
    if byte == b'%'
        && text.get(at + 1).is_some_and(u8::is_ascii_hexdigit)
        && text.get(at + 2).is_some_and(u8::is_ascii_hexdigit)
    {
        return Some(3);
    }
    None
}

/// Returns true if `text` has a `\r\n` at `at`.
fn is_crlf_at(text: &[u8], at: usize) -> bool {
    text.get(at..).is_some_and(|rest| rest.starts_with(CRLF))
}

/// The group of `\bKEY"([^"]*)"`, searched for in `text` from `start`. `KEY`
/// ends with `="` and its first letter is a word character, so `\b` holds when
/// the byte before it is not a word character. The text before `start` is the
/// context, as in RE2.
fn find_quoted_group<'t>(text: &'t [u8], start: usize, key: &[u8]) -> Option<&'t [u8]> {
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    for at in start..text.len() {
        if !text.get(at..).is_some_and(|rest| rest.starts_with(key)) {
            continue;
        }
        let boundary = at == 0 || !text.get(at - 1).copied().is_some_and(is_word);
        if !boundary {
            continue;
        }
        let group_start = at + key.len();
        let closing = text.get(group_start..)?.iter().position(|&b| b == b'"')?;
        // The first match is the leftmost one. When it has no closing quote,
        // no later match has one either, so there is no match at all.
        return text.get(group_start..group_start + closing);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `RunParser`: parses `blocks` with `content_type`. Returns the pairs as
    /// name and value bytes, and whether the parser read all data. `None` if
    /// the parser could not be created or a source was refused.
    fn run_parser(content_type: &[u8], blocks: &[&[u8]]) -> Option<(Vec<Vec<u8>>, bool)> {
        let mut output = Vec::new();
        let mut parser = create_from_content_type_header(Some(content_type))?;
        let mut result = FormDataResult::default();
        for block in blocks {
            if !parser.set_source(block) {
                return None;
            }
            while parser.get_next_name_value(&mut result) {
                output.push(result.name().to_vec());
                output.push(value_bytes(result.take_value()));
            }
        }
        Some((output, parser.all_data_read_ok()))
    }

    /// `CheckParserFails`: like `run_parser`, but a refused source ends the
    /// loop and is not an error. Returns whether the parser did not read all
    /// data, or `false` if the parser could not be created.
    fn check_parser_fails(content_type: &[u8], blocks: &[&[u8]]) -> bool {
        let Some(mut parser) = create_from_content_type_header(Some(content_type)) else {
            return false;
        };
        let mut result = FormDataResult::default();
        for block in blocks {
            if !parser.set_source(block) {
                break;
            }
            while parser.get_next_name_value(&mut result) {
                let _ = result.take_value();
            }
        }
        !parser.all_data_read_ok()
    }

    fn value_bytes(value: FormDataValue) -> Vec<u8> {
        match value {
            FormDataValue::String(bytes) | FormDataValue::Binary(bytes) => bytes,
            FormDataValue::Null => Vec::new(),
        }
    }

    fn s(text: &str) -> Vec<u8> {
        text.as_bytes().to_vec()
    }

    #[test]
    fn parsing() {
        // We verify that POST data parsers cope with various formats of POST
        // data. Construct the test data.
        let boundary = "THIS_IS_A_BOUNDARY";
        let block_str_1 = format!(
            "--{boundary}\r\n\
             Content-Disposition: form-data; name=\"text\"\r\n\
             \r\n\
             test\rtext\nwith non-CRLF line breaks\r\n\
             --{boundary}\r\n\
             Content-Disposition: form-data; name=\"file\"; filename=\"test\"\r\n\
             Content-Type: application/octet-stream\r\n\
             \r\n"
        );
        let block_str_2 = format!(
            "\r\n--{boundary}\r\n\
             Content-Disposition: form-data; name=\"password\"\r\n\
             \r\n\
             test password\r\n\
             --{boundary}\r\n\
             Content-Disposition: form-data; name=\"radio\"\r\n\
             \r\n\
             Yes\r\n\
             --{boundary}\r\n\
             Content-Disposition: form-data; name=\"check\"\r\n\
             \r\n\
             option A\r\n\
             --{boundary}\r\n\
             Content-Disposition: form-data; name=\"check\"\r\n\
             \r\n\
             option B\r\n\
             --{boundary}\r\n\
             Content-Disposition: form-data; name=\"txtarea\"\r\n\
             \r\n\
             Some text.\r\n\
             Other.\r\n\
             \r\n\
             --{boundary}\r\n\
             Content-Disposition: form-data; name=\"select\"\r\n\
             \r\n\
             one\r\n\
             --{boundary}\r\n"
        );
        let block_str_3 = format!(
            "Content-Disposition: form-data; name=\"binary\"\r\n\
             Content-Type: application/octet-stream\r\n\
             \r\n\
             \u{0420}\u{043e}\u{0434}\u{0436}\u{0435}\u{0440} \
             \u{0416}\u{0435}\u{043b}\u{044f}\u{0437}\u{043d}\u{044b}\
             \r\n\
             --{boundary}--"
        );
        let big_block = format!("{block_str_1}{block_str_2}{block_str_3}");
        let url_encoded_block = "text=test%0Dtext%0Awith+non-CRLF+line+breaks\
            &file=test&password=test+password&radio=Yes&check=option+A\
            &check=option+B&txtarea=Some+text.%0D%0AOther.%0D%0A&select=one\
            &binary=%D0%A0%D0%BE%D0%B4%D0%B6%D0%B5%D1%80%20%D0%96%D0%B5%D0%BB%D1%8F%\
            D0%B7%D0%BD%D1%8B";

        let multipart = format!("multipart/form-data; boundary={boundary}");
        let expected: Vec<Vec<u8>> = [
            "text",
            "test\rtext\nwith non-CRLF line breaks",
            "file",
            "test",
            "password",
            "test password",
            "radio",
            "Yes",
            "check",
            "option A",
            "check",
            "option B",
            "txtarea",
            "Some text.\r\nOther.\r\n",
            "select",
            "one",
            "binary",
            "\u{0420}\u{043e}\u{0434}\u{0436}\u{0435}\u{0440} \
             \u{0416}\u{0435}\u{043b}\u{044f}\u{0437}\u{043d}\u{044b}",
        ]
        .iter()
        .map(|text| s(text))
        .collect();

        // First test: multipart POST data in one lump.
        let (output, ok) =
            run_parser(multipart.as_bytes(), &[big_block.as_bytes()]).expect("parser");
        assert!(ok);
        assert_eq!(output, expected);

        // Second test: multipart POST data in several lumps.
        let (output, ok) = run_parser(
            multipart.as_bytes(),
            &[
                block_str_1.as_bytes(),
                block_str_2.as_bytes(),
                block_str_3.as_bytes(),
            ],
        )
        .expect("parser");
        assert!(ok);
        assert_eq!(output, expected);

        // Third test: URL-encoded POST data.
        let (output, ok) = run_parser(
            b"application/x-www-form-urlencoded",
            &[url_encoded_block.as_bytes()],
        )
        .expect("parser");
        assert!(ok);
        assert_eq!(output, expected);

        // Fourth test: text/plain POST data in one lump. This should fail,
        // text/plain is ambiguous and thus unparseable.
        assert!(run_parser(b"text/plain", &[&b"abc"[..]]).is_none());
    }

    #[test]
    fn malformed_payload() {
        // We verify that POST data parsers reject malformed data. Construct the
        // test data.
        let boundary = "THIS_IS_A_BOUNDARY";
        let block_str = format!(
            "--{boundary}\r\n\
             Content-Disposition: form-data; name=\"text\"\r\n\
             \r\n\
             test\rtext\nwith non-CRLF line breaks\r\n\
             -{boundary}\r\n\
             Content-Disposition: form-data; name=\"file\"; filename=\"test\"\r\n\
             Content-Type: application/octet-stream\r\n\
             --{boundary}\r\n\
             Content-Disposition: form-data; name=\"select\"\r\n\
             \r\n\
             one\r\n\
             --{boundary}-"
        );
        // The following block is corrupted: it contains a "==" substring.
        let url_encoded_block = "text=test%0Dtext%0Awith+non-CRLF+line+breaks\
            &file==test&password=test+password&radio=Yes&check=option+A\
            &check=option+B&txtarea=Some+text.%0D%0AOther.%0D%0A&select=one";

        let multipart = format!("multipart/form-data; boundary={boundary}");

        // First test: malformed multipart POST data.
        assert!(check_parser_fails(
            multipart.as_bytes(),
            &[block_str.as_bytes()]
        ));
        // Second test: empty multipart POST data.
        assert!(check_parser_fails(multipart.as_bytes(), &[&b""[..]]));
        // Third test: malformed URL-encoded POST data.
        assert!(check_parser_fails(
            b"application/x-www-form-urlencoded",
            &[url_encoded_block.as_bytes()]
        ));
        // Fourth test: empty URL-encoded POST data. An empty string is a valid
        // url-encoded value, so this should parse correctly.
        let (output, ok) =
            run_parser(b"application/x-www-form-urlencoded", &[&b""[..]]).expect("parser");
        assert!(ok);
        assert!(output.is_empty());
    }

    #[test]
    fn content_type_header_choices() {
        let header = |text: &'static [u8]| create_from_content_type_header(Some(text)).is_some();
        assert!(create_from_content_type_header(None).is_some());
        assert!(header(b"APPLICATION/X-WWW-FORM-URLENCODED; charset=utf-8"));
        assert!(!header(b"multipart/form-data"));
        assert!(!header(b"multipart/form-data; boundary="));
        assert!(!header(b"text/plain"));
    }

    #[test]
    fn url_encoded_pairs_and_malformed_separator() {
        let (output, ok) =
            run_parser(b"application/x-www-form-urlencoded", &[&b"a=1&b=%zz"[..]]).expect("parser");
        // "%zz" is not a unit, so the value of b is empty and the rest is
        // malformed.
        assert!(!ok);
        assert_eq!(output, vec![s("a"), s("1")]);
    }

    #[test]
    fn url_encoded_binary_value_is_a_blob() {
        let mut parser = create_from_content_type_header(None).expect("parser");
        assert!(parser.set_source(b"v=%FF%FE"));
        let mut result = FormDataResult::default();
        assert!(parser.get_next_name_value(&mut result));
        assert_eq!(result.take_value(), FormDataValue::Binary(vec![0xff, 0xfe]));
        assert!(parser.all_data_read_ok());
    }

    #[test]
    fn url_encoded_source_is_set_once() {
        let mut parser = create_from_content_type_header(None).expect("parser");
        assert!(parser.set_source(b""));
        assert!(!parser.set_source(b"a=b"));
    }

    #[test]
    fn multipart_refuses_a_source_while_one_is_unread() {
        let mut parser =
            create_from_content_type_header(Some(&b"multipart/form-data; boundary=B"[..]))
                .expect("parser");
        // The preamble is read, and the header of the first part is left
        // unread, so a second source is refused.
        assert!(parser
            .set_source(b"--B\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nx\r\n--B--"));
        assert!(!parser.set_source(b"more"));
    }

    #[test]
    fn crlf_free_and_header_matchers() {
        assert_eq!(get_patterns().match_crlf_free_pattern(b"ab\r\ncd"), 2);
        assert_eq!(get_patterns().match_crlf_free_pattern(b"a\r\r\rb\r\n"), 5);
        assert_eq!(get_patterns().match_crlf_free_pattern(b"\r\n"), 0);
        assert_eq!(get_patterns().match_header_pattern(b"Name: v\r\n"), Some(9));
        assert_eq!(
            get_patterns().match_header_pattern(b"Name: v\r\n more\r\n"),
            Some(16)
        );
        assert_eq!(get_patterns().match_header_pattern(b"Name v\r\n"), None);
        assert_eq!(
            get_patterns().match_transfer_padding_pattern(b" \t\r\nx"),
            Some(4)
        );
        assert_eq!(get_patterns().match_closing_pattern(b"-- \tx"), Some(4));
        assert_eq!(get_patterns().match_closing_pattern(b"-x"), None);
    }

    #[test]
    fn quoted_groups_need_a_word_boundary() {
        let header = b"content-disposition: form-data; filename=\"f\"; name=\"n\"";
        let start = CONTENT_DISPOSITION.len();
        assert_eq!(
            find_quoted_group(header, start, b"name=\""),
            Some(&b"n"[..])
        );
        assert_eq!(
            find_quoted_group(header, start, b"filename=\""),
            Some(&b"f"[..])
        );
        assert_eq!(find_quoted_group(b"xname=\"a\"", 0, b"name=\""), None);
        assert_eq!(find_quoted_group(b"name=\"unclosed", 0, b"name=\""), None);
    }

    #[test]
    fn content_disposition_is_matched_ignoring_ascii_case() {
        assert!(starts_with_ignore_ascii_case(
            b"Content-DISPOSITION: x",
            CONTENT_DISPOSITION
        ));
        assert!(!starts_with_ignore_ascii_case(
            b"Content-Dispositio",
            CONTENT_DISPOSITION
        ));
    }
}
