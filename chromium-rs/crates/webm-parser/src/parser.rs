// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! EBML element header parsing and the WebM list parser.
//!
//! Ported from media/formats/webm/webm_parser.{h,cc}.

use crate::constants::{
    ID_CLUSTER, ID_CRC32, ID_EBML_HEADER, ID_SEGMENT, ID_VOID, RESERVED_ID, UNKNOWN_SIZE,
};
use crate::element_table::{LIST_ELEMENT_INFO, SEGMENT_IDS};

/// Returned when the input is malformed or a client rejects an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseError;

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("invalid WebM data")
    }
}

impl std::error::Error for ParseError {}

/// The header of one EBML element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElementHeader {
    /// The element ID. An ID whose value bits are all ones is reported as
    /// `RESERVED_ID`.
    pub id: u32,
    /// The element body size in bytes, or `None` for an element of unknown
    /// size.
    pub size: Option<u64>,
    /// The number of bytes used by the ID and size fields.
    pub header_size: usize,
}

/// Receives events while a WebM list is parsed.
///
/// Every method has a default that rejects the element, matching the C++
/// `WebMParserClient` defaults. Implementations override the methods for the
/// element IDs they accept.
pub trait WebMParserClient {
    /// Called when a list element with `id` starts. Returns false to reject it.
    fn on_list_start(&mut self, _id: u32) -> bool {
        false
    }

    /// Called when a list element with `id` ends. Returns false to fail.
    fn on_list_end(&mut self, _id: u32) -> bool {
        false
    }

    /// Called for an unsigned integer element. `value` is at most `i64::MAX`.
    fn on_uint(&mut self, _id: u32, _value: i64) -> bool {
        false
    }

    /// Called for a float element. Four-byte and eight-byte floats are both
    /// widened to `f64`.
    fn on_float(&mut self, _id: u32, _value: f64) -> bool {
        false
    }

    /// Called for a binary element with the complete element body.
    fn on_binary(&mut self, _id: u32, _data: &[u8]) -> bool {
        false
    }

    /// Called for a string element. `value` is the body up to the first NUL
    /// byte. It is not checked to be valid UTF-8.
    fn on_string(&mut self, _id: u32, _value: &[u8]) -> bool {
        false
    }

    /// Returns the client that receives the children of list `id`, or `None`
    /// to keep using this client.
    ///
    /// The C++ `OnListStart` returns this client pointer. Here it is looked up
    /// on each dispatch instead, which gives the same routing as long as the
    /// result depends only on `id`.
    fn list_client(&mut self, _id: u32) -> Option<&mut dyn WebMParserClient> {
        None
    }
}

/// Element kinds used by the per-list ID tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ElementKind {
    List,
    UInt,
    Float,
    Binary,
    Str,
    /// Elements that are valid but not handled. They are skipped by length.
    Skip,
}

/// One allowed child ID of a list.
pub(crate) struct ElementIdInfo {
    pub(crate) kind: ElementKind,
    pub(crate) id: u32,
}

/// The child table and nesting level of a list element.
pub(crate) struct ListElementInfo {
    pub(crate) id: u32,
    pub(crate) level: u32,
    pub(crate) ids: &'static [ElementIdInfo],
}

/// The result of reading one variable-length EBML field.
#[derive(Clone, Copy)]
enum RawField {
    Value(u64),
    /// Every value bit is set, which means "reserved" for IDs and "unknown"
    /// for sizes.
    AllOnes,
}

/// Reads an ID or size field of at most `max_bytes` bytes.
///
/// The number of leading zero bits in the first byte gives the field length.
/// For sizes, the length marker bit is masked off. Returns `Ok(None)` if the
/// field is longer than `buf`.
fn parse_field(
    buf: &[u8],
    max_bytes: usize,
    mask_first_byte: bool,
) -> Result<Option<(usize, RawField)>, ParseError> {
    let Some(&first) = buf.first() else {
        return Ok(None);
    };

    let mut mask: u8 = 0x80;
    let mut found = None;
    for extra_bytes in 0..max_bytes {
        if first & mask != 0 {
            mask = !mask;
            let value_bits = first & mask;
            let num = if mask_first_byte {
                u64::from(value_bits)
            } else {
                u64::from(first)
            };
            found = Some((extra_bytes, num, value_bits == mask));
            break;
        }
        mask = 0x80 | (mask >> 1);
    }
    let Some((extra_bytes, mut num, mut all_ones)) = found else {
        return Err(ParseError);
    };

    let total = 1 + extra_bytes;
    let Some(rest) = buf.get(1..total) else {
        return Ok(None);
    };
    for &ch in rest {
        all_ones &= ch == 0xFF;
        num = (num << 8) | u64::from(ch);
    }

    let field = if all_ones {
        RawField::AllOnes
    } else {
        RawField::Value(num)
    };
    Ok(Some((total, field)))
}

/// Parses an element header from the start of `buf`.
///
/// Returns `Ok(None)` if `buf` ends before the header is complete, and an
/// error if the ID or size field is malformed.
pub fn parse_element_header(buf: &[u8]) -> Result<Option<ElementHeader>, ParseError> {
    let Some((id_len, id_field)) = parse_field(buf, 4, false)? else {
        return Ok(None);
    };
    let id = match id_field {
        RawField::AllOnes => RESERVED_ID,
        RawField::Value(value) => u32::try_from(value).map_err(|_| ParseError)?,
    };

    let rest = buf.get(id_len..).unwrap_or(&[]);
    let Some((size_len, size_field)) = parse_field(rest, 8, true)? else {
        return Ok(None);
    };
    let size = match size_field {
        RawField::AllOnes => None,
        RawField::Value(value) => Some(value),
    };

    Ok(Some(ElementHeader {
        id,
        size,
        header_size: id_len + size_len,
    }))
}

fn find_id_type(id: u32, ids: &[ElementIdInfo]) -> Option<ElementKind> {
    // Void and CRC-32 may appear in any list.
    if id == ID_VOID || id == ID_CRC32 {
        return Some(ElementKind::Skip);
    }
    ids.iter().find(|info| info.id == id).map(|info| info.kind)
}

fn find_list_info(id: u32) -> Option<&'static ListElementInfo> {
    LIST_ELEMENT_INFO.iter().find(|info| info.id == id)
}

/// Returns true if `id_b` can end an unknown-size list `id_a`, either as a
/// sibling or as an ancestor.
fn is_sibling_or_ancestor(id_a: u32, id_b: u32) -> bool {
    if id_a == ID_CLUSTER {
        if SEGMENT_IDS.iter().any(|info| info.id == id_b) {
            return true;
        }
    } else if id_a != ID_SEGMENT {
        return false;
    }
    id_b == ID_SEGMENT || id_b == ID_EBML_HEADER
}

/// Big-endian unsigned integer of 1 to 8 bytes. Returns `None` for an empty
/// or longer body, or if the value does not fit in `i64`.
fn parse_uint(buf: &[u8]) -> Option<i64> {
    if buf.is_empty() || buf.len() > 8 {
        return None;
    }
    let value = buf
        .iter()
        .fold(0u64, |acc, &byte| (acc << 8) | u64::from(byte));
    i64::try_from(value).ok()
}

/// Four-byte or eight-byte big-endian IEEE 754 float.
fn parse_float(buf: &[u8]) -> Option<f64> {
    match buf.len() {
        4 => {
            let bits = buf
                .iter()
                .fold(0u32, |acc, &byte| (acc << 8) | u32::from(byte));
            Some(f64::from(f32::from_bits(bits)))
        }
        8 => {
            let bits = buf
                .iter()
                .fold(0u64, |acc, &byte| (acc << 8) | u64::from(byte));
            Some(f64::from_bits(bits))
        }
        _ => None,
    }
}

fn len_u64(len: usize) -> u64 {
    u64::try_from(len).unwrap_or(u64::MAX)
}

/// State of one list that is currently open.
struct ListState {
    id: u32,
    /// `None` for a list of unknown size.
    size: Option<u64>,
    /// Bytes consumed inside this list so far, not counting its header.
    bytes_parsed: u64,
    info: &'static ListElementInfo,
}

/// Runs `f` on the client that handles the children of the innermost open
/// list in `lists`, following `list_client` from the root client.
fn with_client<R>(
    client: &mut dyn WebMParserClient,
    lists: &[ListState],
    f: impl FnOnce(&mut dyn WebMParserClient) -> R,
) -> R {
    match lists.split_first() {
        None => f(client),
        Some((first, rest)) => match client.list_client(first.id) {
            Some(child) => with_client(child, rest, f),
            None => with_client(client, rest, f),
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    NeedListHeader,
    InsideList,
    DoneParsingList,
    Failed,
}

/// Parses one WebM list element and all of its children.
///
/// Input can be fed in pieces. `parse` returns the number of bytes consumed.
/// If fewer bytes than were passed are consumed and the list is not complete,
/// more data is needed. The rest of the input must then be passed again.
pub struct WebMListParser<'a> {
    state: State,
    root_id: u32,
    root_level: u32,
    root_client: &'a mut dyn WebMParserClient,
    lists: Vec<ListState>,
}

impl<'a> WebMListParser<'a> {
    /// Creates a parser for the list with element ID `id`, which receives its
    /// events through `client`. Returns `None` if `id` is not a list element
    /// that this parser knows.
    pub fn new(id: u32, client: &'a mut dyn WebMParserClient) -> Option<Self> {
        let info = find_list_info(id)?;
        Some(Self {
            state: State::NeedListHeader,
            root_id: id,
            root_level: info.level,
            root_client: client,
            lists: Vec::new(),
        })
    }

    /// Resets the parser so that it can parse a new list.
    pub fn reset(&mut self) {
        self.state = State::NeedListHeader;
        self.lists.clear();
    }

    /// Returns true once the whole list has been parsed.
    pub fn is_parsing_complete(&self) -> bool {
        self.state == State::DoneParsingList
    }

    /// Parses list data from `buf`.
    ///
    /// Returns the number of bytes consumed. Returns an error if the data is
    /// malformed or the parser had already finished or failed.
    pub fn parse(&mut self, buf: &[u8]) -> Result<usize, ParseError> {
        if matches!(self.state, State::Failed | State::DoneParsingList) {
            return Err(ParseError);
        }
        if buf.is_empty() {
            return Ok(0);
        }

        let mut rest = buf;
        let mut bytes_parsed = 0usize;
        while !rest.is_empty() && !matches!(self.state, State::Failed | State::DoneParsingList) {
            // A malformed header is reported without changing the state, as in
            // the C++ code.
            let Some(header) = parse_element_header(rest)? else {
                return Ok(bytes_parsed);
            };
            let consumed = match self.parse_step(header, rest) {
                Ok(0) => return Ok(bytes_parsed),
                Ok(consumed) => consumed,
                Err(err) => {
                    self.state = State::Failed;
                    return Err(err);
                }
            };
            let Some(next) = rest.get(consumed..) else {
                self.state = State::Failed;
                return Err(ParseError);
            };
            rest = next;
            bytes_parsed += consumed;
        }

        Ok(bytes_parsed)
    }

    /// Handles one element header at the start of `rest`.
    ///
    /// Returns the number of bytes consumed. Returns 0 if the element body
    /// has not been fully received yet.
    fn parse_step(&mut self, header: ElementHeader, rest: &[u8]) -> Result<usize, ParseError> {
        match self.state {
            State::NeedListHeader => {
                if header.id != self.root_id {
                    return Err(ParseError);
                }
                // Only Segment and Cluster may have an unknown size.
                if header.size.is_none() && header.id != ID_SEGMENT && header.id != ID_CLUSTER {
                    return Err(ParseError);
                }
                self.state = State::InsideList;
                self.on_list_start(self.root_id, header.size)?;
                Ok(header.header_size)
            }
            State::InsideList => {
                let data = rest.get(header.header_size..).ok_or(ParseError)?;
                // The element body is limited to the size of the element, and
                // to the bytes that are available.
                let take = match usize::try_from(header.size.unwrap_or(UNKNOWN_SIZE)) {
                    Ok(size) if size < data.len() => size,
                    _ => data.len(),
                };
                let element_data = data.get(..take).ok_or(ParseError)?;
                self.parse_list_element(header.header_size, header.id, header.size, element_data)
            }
            State::DoneParsingList | State::Failed => Err(ParseError),
        }
    }

    /// Parses one element inside the innermost open list.
    ///
    /// Returns the number of bytes consumed, or 0 if more data is needed.
    fn parse_list_element(
        &mut self,
        header_size: usize,
        id: u32,
        element_size: Option<u64>,
        data: &[u8],
    ) -> Result<usize, ParseError> {
        let (top_id, top_size, top_info) = match self.lists.last() {
            Some(top) => (top.id, top.size, top.info),
            None => return Err(ParseError),
        };
        let id_type = find_id_type(id, top_info.ids);

        if id_type.is_none() {
            // An unexpected ID is only valid as the end of a list of unknown size.
            if top_size.is_some() || !is_sibling_or_ancestor(top_id, id) {
                return Err(ParseError);
            }
            let top = self.lists.last_mut().ok_or(ParseError)?;
            top.size = Some(top.bytes_parsed);
            self.on_list_end()?;
            if self.lists.is_empty() {
                return Ok(0);
            }
            // The C++ code does not look up the element type again after the
            // list has ended, so `id_type` stays unknown below. That makes the
            // element fail unless its body is still incomplete.
        }

        let size_num = element_size.unwrap_or(UNKNOWN_SIZE);
        {
            let parent = self.lists.last().ok_or(ParseError)?;
            // The whole element must fit inside the enclosing list.
            let total = len_u64(header_size)
                .checked_add(size_num)
                .ok_or(ParseError)?;
            if let Some(parent_size) = parent.size {
                let used = parent.bytes_parsed.checked_add(total).ok_or(ParseError)?;
                if parent_size < used {
                    return Err(ParseError);
                }
            }
        }

        if id_type == Some(ElementKind::List) {
            let parent = self.lists.last_mut().ok_or(ParseError)?;
            parent.bytes_parsed = parent
                .bytes_parsed
                .checked_add(len_u64(header_size))
                .ok_or(ParseError)?;
            self.on_list_start(id, element_size)?;
            return Ok(header_size);
        }

        // Wait for the whole body before handing a non-list element to the client.
        if len_u64(data.len()) < size_num {
            return Ok(0);
        }

        let kind = id_type.ok_or(ParseError)?;
        let body_len = self.parse_non_list_element(kind, id, element_size, data)?;
        let result = header_size.checked_add(body_len).ok_or(ParseError)?;
        let top = self.lists.last_mut().ok_or(ParseError)?;
        top.bytes_parsed = top
            .bytes_parsed
            .checked_add(len_u64(result))
            .ok_or(ParseError)?;
        if top.size == Some(top.bytes_parsed) {
            self.on_list_end()?;
        }
        Ok(result)
    }

    /// Passes a non-list element to the client that owns the innermost list.
    /// Returns the body length.
    fn parse_non_list_element(
        &mut self,
        kind: ElementKind,
        id: u32,
        element_size: Option<u64>,
        data: &[u8],
    ) -> Result<usize, ParseError> {
        let size = element_size.ok_or(ParseError)?;
        let len = usize::try_from(size).map_err(|_| ParseError)?;
        let element = data.get(..len).ok_or(ParseError)?;

        let accepted = match kind {
            ElementKind::List => return Err(ParseError),
            ElementKind::UInt => {
                let value = parse_uint(element).ok_or(ParseError)?;
                self.dispatch(|client| client.on_uint(id, value))
            }
            ElementKind::Float => {
                let value = parse_float(element).ok_or(ParseError)?;
                self.dispatch(|client| client.on_float(id, value))
            }
            ElementKind::Binary => self.dispatch(|client| client.on_binary(id, element)),
            ElementKind::Str => {
                // The string ends at the first NUL. The rest of the body is ignored.
                let value = element.split(|&byte| byte == 0).next().unwrap_or(&[]);
                self.dispatch(|client| client.on_string(id, value))
            }
            ElementKind::Skip => true,
        };

        if accepted {
            Ok(len)
        } else {
            Err(ParseError)
        }
    }

    /// Runs `f` on the client for the innermost open list.
    fn dispatch<R>(&mut self, f: impl FnOnce(&mut dyn WebMParserClient) -> R) -> R {
        with_client(&mut *self.root_client, &self.lists, f)
    }

    /// Opens a list that was found inside the innermost open list, or the root list.
    fn on_list_start(&mut self, id: u32, size: Option<u64>) -> Result<(), ParseError> {
        let info = find_list_info(id).ok_or(ParseError)?;
        // The new list must sit exactly one level below the innermost open list.
        if u64::from(self.root_level) + len_u64(self.lists.len()) != u64::from(info.level) {
            return Err(ParseError);
        }

        // The new list must fit inside the enclosing list.
        if let Some(parent) = self.lists.last() {
            if let Some(parent_size) = parent.size {
                let used = parent
                    .bytes_parsed
                    .checked_add(size.unwrap_or(UNKNOWN_SIZE))
                    .ok_or(ParseError)?;
                if parent_size < used {
                    return Err(ParseError);
                }
            }
        }

        if !self.dispatch(|client| client.on_list_start(id)) {
            return Err(ParseError);
        }
        self.lists.push(ListState {
            id,
            size,
            bytes_parsed: 0,
            info,
        });

        if size == Some(0) {
            self.on_list_end()?;
        }
        Ok(())
    }

    /// Closes every open list that has received exactly its size, starting
    /// with the innermost one.
    fn on_list_end(&mut self) -> Result<(), ParseError> {
        while let Some(top) = self.lists.last() {
            let bytes = top.bytes_parsed;
            let id = top.id;
            if top.size != Some(bytes) {
                break;
            }
            self.lists.pop();
            if let Some(parent) = self.lists.last_mut() {
                parent.bytes_parsed = parent.bytes_parsed.checked_add(bytes).ok_or(ParseError)?;
            }
            if !self.dispatch(|client| client.on_list_end(id)) {
                return Err(ParseError);
            }
        }

        if self.lists.is_empty() {
            self.state = State::DoneParsingList;
        }
        Ok(())
    }
}
