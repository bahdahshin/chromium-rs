// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Reads ISO BMFF boxes from a byte buffer, after `box_reader.{h,cc}`.
//!
//! The C++ `BoxReader` derives from `BufferReader`. Here `BoxReader` holds a
//! `BufferReader` and derefs to it, so both have the read functions.
//!
//! The C++ read functions return `bool` and write to an out parameter. These
//! return `Option`. `None` means the same as `false`, and the value is not
//! changed on failure.
//!
//! The box definitions (`box_definitions.h`) are not part of this crate. A
//! box type implements [`Mp4Box`]. Its `parse` reads from a [`BoxReader`].

use crate::fourccs::{fourcc_to_string, FourCc};
use crate::media_log::MediaLog;
use crate::parse_result::ParseResult;
use chromium_base::bytes::Reader;
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

/// The number of values in a display matrix: a 3x3 matrix.
pub const DISPLAY_MATRIX_DIMENSION: usize = 9;

/// A 3x3 display matrix, row by row. See [`BoxReader::read_display_matrix`].
pub type DisplayMatrix = [i32; DISPLAY_MATRIX_DIMENSION];

/// The largest box size the parser accepts, which is `i32::MAX`. The C++ uses
/// `checked_cast<size_t>(int32 max)` for the same limit.
const IMPLEMENTATION_LIMIT: usize = i32::MAX as usize;

/// A box type. The C++ `media::mp4::Box` is an abstract struct, and each box
/// struct overrides `Parse` and `BoxType`.
pub trait Mp4Box {
    /// Parses the box body from `reader`. Returns false on error.
    fn parse(&mut self, reader: &mut BoxReader<'_>) -> bool;

    /// The box type that `parse` reads.
    fn box_type(&self) -> FourCc;
}

/// Reads big-endian values from a byte slice, with a read position.
///
/// A read that needs more bytes than are left fails and does not move the
/// position.
#[derive(Clone, Debug)]
pub struct BufferReader<'a> {
    buf: &'a [u8],
    // The position in `buf` where the next read is from. Never past the end.
    pos: usize,
}

impl<'a> BufferReader<'a> {
    /// Creates a reader at the start of `buf`.
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    /// Returns true if `count` more bytes can be read. A count above the
    /// implementation limit is never readable, as in the C++.
    pub fn has_bytes(&self, count: usize) -> bool {
        self.pos <= self.buf.len()
            && count <= IMPLEMENTATION_LIMIT
            && count <= self.buf.len() - self.pos
    }

    /// Runs `read` on a reader at the current position, if `count` bytes are
    /// available. The position moves only if `read` succeeds.
    fn read_exact<T>(
        &mut self,
        count: usize,
        read: impl FnOnce(&mut Reader<'a>) -> Option<T>,
    ) -> Option<T> {
        if !self.has_bytes(count) {
            return None;
        }
        let buf: &'a [u8] = self.buf;
        let mut reader = Reader::new(buf.get(self.pos..)?);
        let value = read(&mut reader)?;
        self.pos += reader.num_read();
        Some(value)
    }

    /// Reads one byte.
    pub fn read1(&mut self) -> Option<u8> {
        self.read_exact(1, |r| r.u8())
    }

    /// Reads a big-endian `u16`.
    pub fn read2(&mut self) -> Option<u16> {
        self.read_exact(2, |r| r.u16_be())
    }

    /// Reads a big-endian `i16`.
    pub fn read2s(&mut self) -> Option<i16> {
        self.read2().map(|v| v as i16)
    }

    /// Reads a big-endian `u32`.
    pub fn read4(&mut self) -> Option<u32> {
        self.read_exact(4, |r| r.u32_be())
    }

    /// Reads a big-endian `i32`.
    pub fn read4s(&mut self) -> Option<i32> {
        self.read4().map(|v| v as i32)
    }

    /// Reads a big-endian `u64`.
    pub fn read8(&mut self) -> Option<u64> {
        self.read_exact(8, |r| r.u64_be())
    }

    /// Reads a big-endian `i64`.
    pub fn read8s(&mut self) -> Option<i64> {
        self.read8().map(|v| v as i64)
    }

    /// Reads a four-character code.
    pub fn read_fourcc(&mut self) -> Option<FourCc> {
        self.read4().map(FourCc)
    }

    /// Reads a `u32` and widens it to `u64`.
    pub fn read4_into8(&mut self) -> Option<u64> {
        self.read4().map(u64::from)
    }

    /// Reads an `i32` and sign-extends it to `i64`. The sign extension is
    /// needed, so this does not go through `u32`.
    pub fn read4s_into8s(&mut self) -> Option<i64> {
        self.read4s().map(i64::from)
    }

    /// Reads `count` bytes exactly.
    pub fn read_vec(&mut self, count: usize) -> Option<Vec<u8>> {
        self.read_exact(count, |r| r.read(count).map(<[u8]>::to_vec))
    }

    /// Moves the position forward by `nbytes`.
    pub fn skip_bytes(&mut self, nbytes: u64) -> bool {
        let Ok(count) = usize::try_from(nbytes) else {
            return false;
        };
        if !self.has_bytes(count) {
            return false;
        }
        self.pos += count;
        true
    }

    /// The full buffer. Its size may differ from the box size in the header,
    /// and may be smaller than the box when the rest has not been appended.
    pub fn buffer(&self) -> &'a [u8] {
        self.buf
    }

    /// The current position in [`BufferReader::buffer`].
    pub fn pos(&self) -> usize {
        self.pos
    }
}

/// Reads one box, and the child boxes inside it.
///
/// The `buf` it reads from is not owned. It must outlive the reader.
#[derive(Clone)]
pub struct BoxReader<'a> {
    base: BufferReader<'a>,
    media_log: &'a dyn MediaLog,
    // The size from the box header. Only valid when `box_size_known`.
    box_size: usize,
    box_size_known: bool,
    box_type: FourCc,
    version: u8,
    flags: u32,
    // The unread child boxes, by type, in the order they were found. Only
    // filled by `scan_children`. The C++ uses a `std::multimap`. Each entry
    // is removed once it has been read, and a type with no entries left has
    // no key.
    children: BTreeMap<FourCc, Vec<BoxReader<'a>>>,
    scanned: bool,
    // True if `buf` is the complete stream. Then a box may run to the end of
    // the stream, and missing bytes are an error rather than "need more".
    is_eos: bool,
}

impl<'a> Deref for BoxReader<'a> {
    type Target = BufferReader<'a>;

    fn deref(&self) -> &BufferReader<'a> {
        &self.base
    }
}

impl<'a> DerefMut for BoxReader<'a> {
    fn deref_mut(&mut self) -> &mut BufferReader<'a> {
        &mut self.base
    }
}

impl<'a> BoxReader<'a> {
    fn new(buf: &'a [u8], media_log: &'a dyn MediaLog, is_eos: bool) -> Self {
        Self {
            base: BufferReader::new(buf),
            media_log,
            box_size: 0,
            box_size_known: false,
            box_type: FourCc::NULL,
            version: 0,
            flags: 0,
            children: BTreeMap::new(),
            scanned: false,
            is_eos,
        }
    }

    /// Creates a reader for the top-level box at the start of `buf`.
    ///
    /// Returns `Err(ParseResult::NeedMoreData)` if the box is incomplete,
    /// `Err(ParseResult::Error)` if the header or the box type is invalid.
    pub fn read_top_level_box(
        buf: &'a [u8],
        media_log: &'a dyn MediaLog,
    ) -> Result<BoxReader<'a>, ParseResult> {
        let mut reader = BoxReader::new(buf, media_log, false);
        match reader.read_header() {
            ParseResult::Ok => {}
            result => return Err(result),
        }
        if !Self::is_valid_top_level_box(reader.box_type, media_log) {
            return Err(ParseResult::Error);
        }
        Ok(reader)
    }

    /// Reads the header of the top-level box at the start of `buf`, and
    /// returns its type and size. `buf` is not kept.
    ///
    /// Returns `Err(ParseResult::NeedMoreData)` if the box is incomplete, even
    /// when the header is complete.
    pub fn start_top_level_box(
        buf: &[u8],
        media_log: &dyn MediaLog,
    ) -> Result<(FourCc, usize), ParseResult> {
        let reader = BoxReader::read_top_level_box(buf, media_log)?;
        Ok((reader.box_type, reader.box_size))
    }

    /// Creates a reader over boxes that are not inside a parent box. The
    /// whole of `buf` is treated as the box, and `buf` must be complete.
    pub fn read_concatenated_boxes(buf: &'a [u8], media_log: &'a dyn MediaLog) -> BoxReader<'a> {
        let mut reader = BoxReader::new(buf, media_log, true);
        reader.box_size = buf.len();
        reader.box_size_known = true;
        reader
    }

    /// Returns true if `fourcc` can be a top-level box. Some boxes that are
    /// valid are not parsed, but they are still allowed here. Logs an error
    /// otherwise, which helps to find misaligned appends.
    pub fn is_valid_top_level_box(fourcc: FourCc, media_log: &dyn MediaLog) -> bool {
        match fourcc {
            FourCc::FTYP
            | FourCc::PDIN
            | FourCc::BLOC
            | FourCc::MOOV
            | FourCc::MOOF
            | FourCc::MFRA
            | FourCc::MDAT
            | FourCc::FREE
            | FourCc::SKIP
            | FourCc::META
            | FourCc::MECO
            | FourCc::STYP
            | FourCc::SIDX
            | FourCc::SSIX
            | FourCc::PRFT
            | FourCc::UUID
            | FourCc::EMSG => true,
            _ => {
                media_log.error(&format!(
                    "Invalid top-level ISO BMFF box type {}",
                    fourcc_to_string(fourcc)
                ));
                false
            }
        }
    }

    /// Reads the header of this box, and narrows the buffer to the box.
    fn read_header(&mut self) -> ParseResult {
        if !self.has_bytes(8) {
            return if self.is_eos {
                ParseResult::Error
            } else {
                ParseResult::NeedMoreData
            };
        }
        // Both reads are within the 8 bytes checked above.
        let (Some(size32), Some(box_type)) = (self.read4(), self.read_fourcc()) else {
            return ParseResult::Error;
        };
        self.box_type = box_type;
        let mut box_size = u64::from(size32);
        if box_size == 0 {
            // A size of 0 means the box runs to the end of the stream. That is
            // only allowed when the whole stream is in `buf`.
            if self.is_eos {
                box_size = self.base.buf.len() as u64;
            } else {
                self.media_log
                    .debug("ISO BMFF boxes that run to EOS are not supported");
                return ParseResult::Error;
            }
        } else if box_size == 1 {
            // A size of 1 means the real size is in the next 8 bytes.
            if !self.has_bytes(8) {
                return if self.is_eos {
                    ParseResult::Error
                } else {
                    ParseResult::NeedMoreData
                };
            }
            let Some(large) = self.read8() else {
                return ParseResult::Error;
            };
            box_size = large;
        }

        // Implementation-specific: boxes larger than 2^31 are not supported.
        // The size must also cover the header that was just read.
        if box_size < self.base.pos as u64 || box_size > IMPLEMENTATION_LIMIT as u64 {
            return ParseResult::Error;
        }

        // A short buffer is an error at the end of the stream, and otherwise
        // means more data is expected.
        if box_size > self.base.buf.len() as u64 {
            return if self.is_eos {
                ParseResult::Error
            } else {
                ParseResult::NeedMoreData
            };
        }

        let Ok(size) = usize::try_from(box_size) else {
            return ParseResult::Error;
        };
        let Some(buf) = self.base.buf.get(..size) else {
            return ParseResult::Error;
        };
        // The position is now just after the header, which is where it should be.
        self.box_size = size;
        self.box_size_known = true;
        // Reads must not go past the end of this box.
        self.base.buf = buf;
        ParseResult::Ok
    }

    /// Reads all the child boxes in the box body into the child map. Must be
    /// called before the `read_child`-style functions.
    ///
    /// Returns false if a child header is invalid or a child is cut short.
    pub fn scan_children(&mut self) -> bool {
        // The buffer is truncated to the box size in `read_header`, so the
        // check below holds. The C++ uses a CHECK here.
        if !self.box_size_known || self.box_size != self.base.buf.len() {
            return false;
        }
        self.scanned = true;
        while self.base.pos < self.base.buf.len() {
            let Some(range) = self.base.buf.get(self.base.pos..) else {
                return false;
            };
            let mut child = BoxReader::new(range, self.media_log, self.is_eos);
            if child.read_header() != ParseResult::Ok {
                return false;
            }
            // The child's size is at most the rest of the buffer, so this
            // stays in bounds.
            let child_size = child.box_size;
            let child_type = child.box_type;
            self.children.entry(child_type).or_default().push(child);
            self.base.pos += child_size;
        }
        true
    }

    /// Returns true if a child with the type of `child` was scanned and not
    /// read yet.
    pub fn has_child<B: Mp4Box + ?Sized>(&self, child: &B) -> bool {
        self.children
            .get(&child.box_type())
            .is_some_and(|entries| !entries.is_empty())
    }

    /// Reads the first unread child of the type of `child`. Returns false if
    /// there is none, or if it does not parse. A child that does not parse
    /// is left unread.
    pub fn read_child<B: Mp4Box + ?Sized>(&mut self, child: &mut B) -> bool {
        let child_type = child.box_type();
        let Some(entries) = self.children.get_mut(&child_type) else {
            return false;
        };
        let Some(entry) = entries.first_mut() else {
            return false;
        };
        if !child.parse(entry) {
            return false;
        }
        entries.remove(0);
        if entries.is_empty() {
            self.children.remove(&child_type);
        }
        true
    }

    /// Reads one child if there is one. Returns false on a parse error. Returns
    /// true if the child was read, or if there is none.
    pub fn maybe_read_child<B: Mp4Box + ?Sized>(&mut self, child: &mut B) -> bool {
        if !self.has_child(child) {
            return true;
        }
        self.read_child(child)
    }

    /// Reads the version and flags of a full box. Many box types have them.
    /// Call this after the box header, and it does not read the header.
    pub fn read_full_box_header(&mut self) -> bool {
        let Some(vflags) = self.read4() else {
            return false;
        };
        self.version = (vflags >> 24) as u8;
        self.flags = vflags & 0x00ff_ffff;
        true
    }

    /// Reads the nine values of a display matrix. The first six are 16.16
    /// fixed point, and the last three are 2.30 fixed point. This reads
    /// them all as `i32`. On failure, `matrix` may be partly changed.
    pub fn read_display_matrix(&mut self, matrix: &mut DisplayMatrix) -> bool {
        for value in matrix.iter_mut() {
            let Some(v) = self.read4s() else {
                return false;
            };
            *value = v;
        }
        true
    }

    /// Reads all the children of the type `T`. Returns false on error. Returns
    /// true with an empty vector if there are none.
    ///
    /// `children` is cleared first. The C++ requires it to be empty.
    pub fn maybe_read_children<T: Mp4Box + Default>(&mut self, children: &mut Vec<T>) -> bool {
        children.clear();
        let child_type = T::default().box_type();
        let count = self.children.get(&child_type).map_or(0, Vec::len);
        children.resize_with(count, T::default);
        if let Some(entries) = self.children.get_mut(&child_type) {
            for (child, entry) in children.iter_mut().zip(entries.iter_mut()) {
                if !child.parse(entry) {
                    return false;
                }
            }
        }
        self.children.remove(&child_type);
        true
    }

    /// Reads at least one child of the type `T`. Returns false if there is
    /// none, or on error.
    pub fn read_children<T: Mp4Box + Default>(&mut self, children: &mut Vec<T>) -> bool {
        self.maybe_read_children(children) && !children.is_empty()
    }

    /// Reads every child, whatever its type. Used for one box only, which the
    /// spec is inconsistent about. Cannot be used with `scan_children`.
    pub fn read_all_children<T: Mp4Box + Default>(&mut self, children: &mut Vec<T>) -> bool {
        self.read_all_children_internal(children, false)
    }

    /// Reads every child, and checks that each has the type `T`. Cannot be
    /// used with `scan_children`.
    pub fn read_all_children_and_check_fourcc<T: Mp4Box + Default>(
        &mut self,
        children: &mut Vec<T>,
    ) -> bool {
        self.read_all_children_internal(children, true)
    }

    fn read_all_children_internal<T: Mp4Box + Default>(
        &mut self,
        children: &mut Vec<T>,
        check_box_type: bool,
    ) -> bool {
        self.scanned = true;
        // The size must be known before the children can be read.
        if !self.box_size_known {
            return false;
        }
        while self.base.pos < self.box_size {
            let Some(range) = self.base.buf.get(self.base.pos..) else {
                return false;
            };
            let mut child_reader = BoxReader::new(range, self.media_log, self.is_eos);
            if child_reader.read_header() != ParseResult::Ok {
                return false;
            }
            let mut child = T::default();
            if check_box_type && child_reader.box_type != child.box_type() {
                return false;
            }
            if !child.parse(&mut child_reader) {
                return false;
            }
            children.push(child);
            // The child is inside this box, so this stays within the buffer.
            self.base.pos += child_reader.box_size;
        }
        true
    }

    /// The size from the box header.
    pub fn box_size(&self) -> usize {
        self.box_size
    }

    /// The box type from the header.
    pub fn box_type(&self) -> FourCc {
        self.box_type
    }

    /// The version from the full box header. Zero until `read_full_box_header`.
    pub fn version(&self) -> u8 {
        self.version
    }

    /// The flags from the full box header. Zero until `read_full_box_header`.
    pub fn flags(&self) -> u32 {
        self.flags
    }

    /// The log that the parse errors go to.
    pub fn media_log(&self) -> &'a dyn MediaLog {
        self.media_log
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records the messages sent to it, in order, with their level.
    #[derive(Default)]
    struct RecordingMediaLog {
        errors: RefCell<Vec<String>>,
        debugs: RefCell<Vec<String>>,
    }

    impl MediaLog for RecordingMediaLog {
        fn error(&self, message: &str) {
            self.errors.borrow_mut().push(message.to_string());
        }

        fn debug(&self, message: &str) {
            self.debugs.borrow_mut().push(message.to_string());
        }
    }

    #[derive(Default)]
    struct FreeBox;

    impl Mp4Box for FreeBox {
        fn parse(&mut self, _reader: &mut BoxReader<'_>) -> bool {
            true
        }

        fn box_type(&self) -> FourCc {
            FourCc::FREE
        }
    }

    #[derive(Default)]
    struct PsshBox {
        val: u32,
    }

    impl Mp4Box for PsshBox {
        fn parse(&mut self, reader: &mut BoxReader<'_>) -> bool {
            reader.read4().map(|v| self.val = v).is_some()
        }

        fn box_type(&self) -> FourCc {
            FourCc::PSSH
        }
    }

    #[derive(Default)]
    struct SkipBox {
        a: u8,
        b: u8,
        c: u16,
        d: i32,
        e: i64,
        kids: Vec<PsshBox>,
        mpty: FreeBox,
    }

    impl Mp4Box for SkipBox {
        fn parse(&mut self, reader: &mut BoxReader<'_>) -> bool {
            if !(reader.read_full_box_header()
                && reader.read1().map(|v| self.a = v).is_some()
                && reader.read1().map(|v| self.b = v).is_some()
                && reader.read2().map(|v| self.c = v).is_some()
                && reader.read4s().map(|v| self.d = v).is_some()
                && reader.read4s_into8s().map(|v| self.e = v).is_some())
            {
                return false;
            }
            reader.scan_children()
                && reader.read_children(&mut self.kids)
                && reader.maybe_read_child(&mut self.mpty)
        }

        fn box_type(&self) -> FourCc {
            FourCc::SKIP
        }
    }

    /// The top-level test box: a `skip` box with three children, then one
    /// byte of trailing garbage that is outside the box.
    fn skip_test_buf() -> Vec<u8> {
        vec![
            // Top-level test box containing three children
            0x00, 0x00, 0x00, 0x40, b's', b'k', b'i', b'p', 0x01, 0x02, 0x03, 0x04, 0x05, 0x06,
            0x07, 0x08, 0xf9, 0x0a, 0x0b, 0x0c, 0xfd, 0x0e, 0x0f, 0x10,
            // Ordinary (8-byte header) child box
            0x00, 0x00, 0x00, 0x0c, b'p', b's', b's', b'h', 0xde, 0xad, 0xbe, 0xef,
            // Extended-size header child box
            0x00, 0x00, 0x00, 0x01, b'p', b's', b's', b'h', 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x14, 0xfa, 0xce, 0xca, 0xfe, // Empty free box
            0x00, 0x00, 0x00, 0x08, b'f', b'r', b'e', b'e', // Trailing garbage
            0x00,
        ]
    }

    #[test]
    fn expected_operation() {
        let log = RecordingMediaLog::default();
        let buf = skip_test_buf();
        let mut reader = BoxReader::read_top_level_box(&buf, &log).expect("ok");
        let mut skip = SkipBox::default();
        assert!(skip.parse(&mut reader));
        assert_eq!(0x01, reader.version());
        assert_eq!(0x0002_0304, reader.flags());
        assert_eq!(0x05, skip.a);
        assert_eq!(0x06, skip.b);
        assert_eq!(0x0708, skip.c);
        assert_eq!(0xf90a_0b0c_u32 as i32, skip.d);
        assert_eq!(0xfd0e_0f10_u32 as i32 as i64, skip.e);
        assert_eq!(2, skip.kids.len());
        assert_eq!(0xdead_beef, skip.kids[0].val);
        assert_eq!(0xface_cafe, skip.kids[1].val);
        // Accounting for the extra byte outside of the box above.
        assert_eq!(buf.len(), reader.box_size() + 1);
    }

    #[test]
    fn outer_too_short() {
        let log = RecordingMediaLog::default();
        let buf = skip_test_buf();
        // Create a soft failure by truncating the outer box.
        let truncated = buf.get(..buf.len() - 2).expect("in range");
        let result = BoxReader::read_top_level_box(truncated, &log);
        assert_eq!(Err(ParseResult::NeedMoreData), result.map(|_| ()));
    }

    #[test]
    fn inner_too_long() {
        let log = RecordingMediaLog::default();
        let mut buf = skip_test_buf();
        // Make an inner box too big for its outer box.
        buf[25] = 1;
        let mut reader = BoxReader::read_top_level_box(&buf, &log).expect("ok");
        let mut skip = SkipBox::default();
        assert!(!skip.parse(&mut reader));
    }

    #[test]
    fn wrong_fourcc() {
        let log = RecordingMediaLog::default();
        let mut buf = skip_test_buf();
        // Set an unrecognized top-level FourCC.
        buf[4] = 0x44;
        buf[5] = 0x41;
        buf[6] = 0x4c;
        buf[7] = 0x45;
        let result = BoxReader::read_top_level_box(&buf, &log);
        assert_eq!(Err(ParseResult::Error), result.map(|_| ()));
        let errors = log.errors.borrow();
        assert_eq!(1, errors.len());
        assert!(errors[0].contains("Invalid top-level ISO BMFF box type DALE"));
    }

    #[test]
    fn scan_children_test() {
        let log = RecordingMediaLog::default();
        let buf = skip_test_buf();
        let mut reader = BoxReader::read_top_level_box(&buf, &log).expect("ok");
        assert!(reader.skip_bytes(16) && reader.scan_children());
        let mut free = FreeBox;
        assert!(reader.read_child(&mut free));
        assert!(!reader.read_child(&mut free));
        assert!(reader.maybe_read_child(&mut free));
        let mut kids: Vec<PsshBox> = Vec::new();
        assert!(reader.read_children(&mut kids));
        assert_eq!(2, kids.len());
        kids.clear();
        assert!(!reader.read_children(&mut kids));
        assert!(reader.maybe_read_children(&mut kids));
    }

    #[test]
    fn read_all_children_test() {
        let log = RecordingMediaLog::default();
        let mut buf = skip_test_buf();
        // Modify buffer to exclude its last 'free' box
        buf[3] = 0x38;
        let mut reader = BoxReader::read_top_level_box(&buf, &log).expect("ok");
        let mut kids: Vec<PsshBox> = Vec::new();
        assert!(reader.skip_bytes(16) && reader.read_all_children(&mut kids));
        assert_eq!(2, kids.len());
        // Ensure order is preserved
        assert_eq!(kids[0].val, 0xdead_beef);
    }

    #[test]
    fn skipping_bloc() {
        let log = RecordingMediaLog::default();
        let data = [0x00, 0x00, 0x00, 0x09, b'b', b'l', b'o', b'c', 0x00];
        let reader = BoxReader::read_top_level_box(&data, &log).expect("ok");
        assert_eq!(FourCc::BLOC, reader.box_type());
        assert_eq!(data.len(), reader.box_size());
    }

    #[test]
    fn skipping_emsg() {
        let log = RecordingMediaLog::default();
        let data = [
            0x00, 0x00, 0x00, 0x24, b'e', b'm', b's', b'g', 0x00, // version = 0
            0x00, 0x00, 0x00, // flags = 0
            0x61, 0x00, // scheme_id_uri = "a"
            0x61, 0x00, // value = "a"
            0x00, 0x00, 0x00, 0x01, // timescale = 1
            0x00, 0x00, 0x00, 0x02, // presentation_time_delta = 2
            0x00, 0x00, 0x00, 0x03, // event_duration = 3
            0x00, 0x00, 0x00, 0x04, // id = 4
            0x05, 0x06, 0x07, 0x08, // message_data[4] = 0x05060708
        ];
        let reader = BoxReader::read_top_level_box(&data, &log).expect("ok");
        assert_eq!(FourCc::EMSG, reader.box_type());
        assert_eq!(data.len(), reader.box_size());
    }

    #[test]
    fn skipping_uuid() {
        let log = RecordingMediaLog::default();
        let data = [
            0x00, 0x00, 0x00, 0x19, b'u', b'u', b'i', b'd', 0x01, 0x02, 0x03, 0x04, 0x05, 0x06,
            0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10, // usertype
            0x00,
        ];
        let reader = BoxReader::read_top_level_box(&data, &log).expect("ok");
        assert_eq!(FourCc::UUID, reader.box_type());
        assert_eq!(data.len(), reader.box_size());
    }

    #[test]
    fn nested_box_with_huge_size() {
        // This data is not a valid 'emsg' box. It is only used as a top-level
        // box, as ReadTopLevelBox() allows a restricted set of boxes. The
        // nested 'junk' box has a large size, chosen to catch integer
        // overflows. It must not claim more than the enclosing box holds.
        let log = RecordingMediaLog::default();
        let data = [
            0x00, 0x00, 0x00, 0x24, b'e', b'm', b's', b'g', // outer box
            0x7f, 0xff, 0xff, 0xff, b'j', b'u', b'n', b'k', // nested box
            0x00, 0x01, 0x00, 0xff, 0xff, 0x00, 0x3b, 0x03, // random data for rest
            0x00, 0x01, 0x00, 0x03, 0x00, 0x03, 0x00, 0x04, 0x05, 0x06, 0x07, 0x08,
        ];
        let mut reader = BoxReader::read_top_level_box(&data, &log).expect("ok");
        assert_eq!(FourCc::EMSG, reader.box_type());
        assert!(!reader.scan_children());
    }

    #[test]
    fn read_all_children_with_child_larger_than_parent() {
        let log = RecordingMediaLog::default();
        let data = [
            0x00, 0x00, 0x00, 0x10, b's', b'k', b'i', b'p', // outer box
            0x00, 0x00, 0x00, 0x10, b'p', b's', b's', b'h', // nested box
        ];
        let mut reader = BoxReader::read_top_level_box(&data, &log).expect("ok");
        assert_eq!(FourCc::SKIP, reader.box_type());
        let mut tmp: Vec<PsshBox> = Vec::new();
        assert!(!reader.read_all_children(&mut tmp));
    }

    #[test]
    fn outside_of_box_read() {
        let log = RecordingMediaLog::default();
        let data = [
            0x00, 0x00, 0x00, 0x0c, b'f', b'r', b'e', b'e', // header
            0x01, 0x02, 0x03, 0x04, // box contents
            0x05, 0x06, 0x07, 0x08, // buffer padding
        ];
        let mut reader = BoxReader::read_top_level_box(&data, &log).expect("ok");
        assert_eq!(reader.read4(), Some(0x0102_0304));
        assert_eq!(reader.read4(), None);
    }

    #[test]
    fn unknown_top_level_box_logs_nothing_for_valid_type() {
        let log = RecordingMediaLog::default();
        let data = [0x00, 0x00, 0x00, 0x08, b'f', b'r', b'e', b'e'];
        assert!(BoxReader::read_top_level_box(&data, &log).is_ok());
        assert!(log.errors.borrow().is_empty());
    }

    #[test]
    fn concatenated_boxes_are_the_whole_buffer() {
        let log = RecordingMediaLog::default();
        let data = [0x00, 0x00, 0x00, 0x08, b'f', b'r', b'e', b'e'];
        let mut reader = BoxReader::read_concatenated_boxes(&data, &log);
        assert_eq!(data.len(), reader.box_size());
        let mut free = FreeBox;
        assert!(reader.scan_children());
        assert!(reader.read_child(&mut free));
    }

    #[test]
    fn run_to_eos_box_size_zero() {
        let log = RecordingMediaLog::default();
        let data = [0x00, 0x00, 0x00, 0x00, b'f', b'r', b'e', b'e', 0x01, 0x02];
        // Not at the end of the stream, so a box size of 0 is not allowed.
        assert_eq!(
            Err(ParseResult::Error),
            BoxReader::read_top_level_box(&data, &log).map(|_| ())
        );
        assert_eq!(1, log.debugs.borrow().len());
        // Concatenated input is the whole stream, so the box runs to the end.
        let reader = BoxReader::read_concatenated_boxes(&data, &log);
        assert_eq!(data.len(), reader.box_size());
    }

    #[test]
    fn start_top_level_box_reports_type_and_size() {
        let log = RecordingMediaLog::default();
        let data = [0x00, 0x00, 0x00, 0x08, b'f', b'r', b'e', b'e'];
        assert_eq!(
            Ok((FourCc::FREE, 8)),
            BoxReader::start_top_level_box(&data, &log)
        );
        assert_eq!(
            Err(ParseResult::NeedMoreData),
            BoxReader::start_top_level_box(&data[..7], &log)
        );
    }
}
