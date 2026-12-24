// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Writes big endian ISO-BMFF boxes, after `media/muxers/box_byte_stream.cc`.

use std::collections::VecDeque;

use crate::fourcc::FourCc;

/// Errors from `BoxByteStream` and the box writers. The C++ code stops with a
/// `CHECK` on these; the port reports them instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxError {
    /// `end_box` was called with no open box.
    NoOpenBox,
    /// `flush_current_offset` was called with no offset placeholder pending.
    NoOffsetPlaceholder,
    /// A size or offset does not fit in 32 bits.
    SizeOverflow,
    /// A placeholder points outside the written data. Cannot happen when the
    /// stream is used through this module's API.
    InvalidPlaceholder,
    /// A box has data that breaks a check of the C++ box writer.
    InvalidBox(&'static str),
    /// A box needs a track that the muxer context does not have.
    MissingTrack(&'static str),
}

/// Helper for writing big endian ISO-BMFF boxes.
///
/// A box starts with its size, which is not known until the box is complete,
/// so `start_box` writes a zero placeholder and `end_box` fills it in.
#[derive(Debug)]
pub struct BoxByteStream {
    /// Offsets of the size fields of the open boxes, innermost last.
    size_offsets: Vec<usize>,
    /// Offsets of the data offset fields in `trun` boxes, first in first out.
    data_offsets_by_track: VecDeque<usize>,
    /// Number of bytes written so far. This is the logical end of the data.
    position: usize,
    /// Storage. Its length may be larger than `position`; the spare bytes are
    /// zero and are cut off by `flush`.
    buffer: Vec<u8>,
}

impl BoxByteStream {
    /// Initial storage size, in bytes.
    pub const DEFAULT_BUFFER_LIMIT: usize = 4096;

    /// Creates an empty stream.
    pub fn new() -> Self {
        Self {
            size_offsets: Vec::new(),
            data_offsets_by_track: VecDeque::new(),
            position: 0,
            buffer: vec![0; Self::DEFAULT_BUFFER_LIMIT],
        }
    }

    /// Writes a box header with a placeholder size.
    pub fn start_box(&mut self, fourcc: FourCc) {
        self.size_offsets.push(self.position);
        self.write_u32(0);
        self.write_u32(fourcc.0);
    }

    /// Writes a full box header: the box header, then the version and flags.
    /// Only the low 24 bits of `flags` are written.
    pub fn start_full_box(&mut self, fourcc: FourCc, flags: u32, version: u8) {
        self.start_box(fourcc);
        let value = (u32::from(version) << 24) | (flags & 0x00ff_ffff);
        self.write_u32(value);
    }

    pub fn write_u8(&mut self, value: u8) {
        self.write_at_position(&[value]);
    }

    pub fn write_u16(&mut self, value: u16) {
        self.write_at_position(&value.to_be_bytes());
    }

    pub fn write_u32(&mut self, value: u32) {
        self.write_at_position(&value.to_be_bytes());
    }

    pub fn write_u64(&mut self, value: u64) {
        self.write_at_position(&value.to_be_bytes());
    }

    pub fn write_bytes(&mut self, data: &[u8]) {
        self.write_at_position(data);
    }

    /// Writes a string as a null terminated byte string. An empty string
    /// becomes a single zero byte, and a trailing zero is not doubled.
    pub fn write_string(&mut self, value: &[u8]) {
        if value.is_empty() {
            self.write_u8(0);
            return;
        }
        self.write_bytes(value);
        // Make sure the string is null terminated.
        if value.last() != Some(&0) {
            self.write_u8(0);
        }
    }

    /// Ends the innermost open box. Its size field is set to the number of
    /// bytes from the size field to the current position.
    pub fn end_box(&mut self) -> Result<(), BoxError> {
        let size_offset = self.size_offsets.pop().ok_or(BoxError::NoOpenBox)?;
        let size = self.position - size_offset;
        self.write_size_at(size_offset, size)
    }

    /// Writes a placeholder for the data offset of a `trun` box. The value is
    /// filled in by `flush_current_offset`, when the `mdat` data is written.
    pub fn write_offset_placeholder(&mut self) {
        self.data_offsets_by_track.push_back(self.position);
        self.write_u32(0);
    }

    /// Fills in the oldest pending offset placeholder with the current
    /// position.
    pub fn flush_current_offset(&mut self) -> Result<(), BoxError> {
        let offset_in_trun = self
            .data_offsets_by_track
            .pop_front()
            .ok_or(BoxError::NoOffsetPlaceholder)?;
        self.write_size_at(offset_in_trun, self.position)
    }

    /// Returns true while a box is open.
    pub fn has_open_boxes(&self) -> bool {
        !self.size_offsets.is_empty()
    }

    /// Returns the number of bytes written so far.
    pub fn size(&self) -> usize {
        self.position
    }

    /// Returns the size offsets of the open boxes. Test helper.
    pub fn size_offsets_for_testing(&self) -> Vec<usize> {
        self.size_offsets.clone()
    }

    /// Returns all written bytes and starts a new, empty stream.
    ///
    /// The C++ `Flush` leaves the stream unusable. This port resets it, so
    /// the same stream can be used again.
    pub fn flush(&mut self) -> Vec<u8> {
        let mut data = std::mem::take(&mut self.buffer);
        data.truncate(self.position);
        *self = Self::new();
        data
    }

    /// Writes `data` at the current position, growing the storage if needed.
    fn write_at_position(&mut self, data: &[u8]) {
        let start = self.position;
        let end = start + data.len();
        self.grow_to(end);
        if let Some(dst) = self.buffer.get_mut(start..end) {
            dst.copy_from_slice(data);
        }
        self.position = end;
    }

    /// Grows the storage by about 1.5 times until it holds `end` bytes.
    fn grow_to(&mut self, end: usize) {
        while self.buffer.len() < end {
            let len = self.buffer.len();
            let new_len = (len + len / 2).max(len + 1);
            self.buffer.resize(new_len, 0);
        }
    }

    /// Writes a 32-bit size or offset at `offset`.
    fn write_size_at(&mut self, offset: usize, value: usize) -> Result<(), BoxError> {
        let value = u32::try_from(value).map_err(|_| BoxError::SizeOverflow)?;
        let end = offset.checked_add(4).ok_or(BoxError::InvalidPlaceholder)?;
        let dst = self
            .buffer
            .get_mut(offset..end)
            .ok_or(BoxError::InvalidPlaceholder)?;
        dst.copy_from_slice(&value.to_be_bytes());
        Ok(())
    }
}

impl Default for BoxByteStream {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::bytes::Reader;

    use super::*;
    use crate::fourcc::{
        FOURCC_MDAT, FOURCC_MDIA, FOURCC_MFRO, FOURCC_MOOF, FOURCC_MOOV, FOURCC_MVEX, FOURCC_TRAF,
        FOURCC_TRAK, FOURCC_TRUN,
    };

    /// One step of the `Default` test. The C++ `DataType` values match.
    enum Step {
        /// `StartBox(MOOV)`, which is read back as its size and fourcc.
        Placeholder(u32),
        Type8(u8),
        Type16(u16),
        Type32(u32),
        Type64(u64),
        /// Seven bytes of a native (little endian) u64.
        Bytes(u64),
        Str(&'static [u8]),
        EndBox,
    }

    #[test]
    fn default() {
        // Test basic Write APIs of the BoxByteStream.
        let mut box_byte_stream = BoxByteStream::new();
        let test_data = [
            Step::Type8(0x48),
            Step::Placeholder(44),
            Step::Type16(0x1617),
            Step::Type32(0x3233_3435),
            Step::Type64(0x0064_6466_6768_6970),
            Step::Bytes(0x0012_3456_7890_1234),
            Step::Placeholder(9),
            Step::Type8(0x28),
            Step::EndBox,
            Step::Type16(0x0),
            Step::Type32(0x0),
            Step::EndBox,
            Step::Str(b""),
            Step::Str(b"abcdabcd"),
        ];
        for data in &test_data {
            match data {
                Step::Placeholder(_) => box_byte_stream.start_box(FOURCC_MOOV),
                Step::EndBox => box_byte_stream.end_box().expect("open box"),
                Step::Type8(v) => box_byte_stream.write_u8(*v),
                Step::Type16(v) => box_byte_stream.write_u16(*v),
                Step::Type32(v) => box_byte_stream.write_u32(*v),
                Step::Type64(v) => box_byte_stream.write_u64(*v),
                Step::Bytes(v) => box_byte_stream.write_bytes(&v.to_le_bytes()[..7]),
                Step::Str(s) => box_byte_stream.write_string(s),
            }
        }

        let written_data = box_byte_stream.flush();
        let mut reader = Reader::new(&written_data);
        for data in &test_data {
            match data {
                Step::Placeholder(total_size) => {
                    assert_eq!(reader.u32_be(), Some(*total_size));
                    assert_eq!(reader.u32_be(), Some(FOURCC_MOOV.0));
                }
                Step::EndBox => {}
                Step::Type8(v) => assert_eq!(reader.u8(), Some(*v)),
                Step::Type16(v) => assert_eq!(reader.u16_be(), Some(*v)),
                Step::Type32(v) => assert_eq!(reader.u32_be(), Some(*v)),
                Step::Type64(v) => assert_eq!(reader.u64_be(), Some(*v)),
                Step::Bytes(v) => {
                    assert_eq!(reader.read(7), Some(&v.to_le_bytes()[..7]));
                }
                Step::Str(s) => {
                    if s.is_empty() {
                        assert_eq!(reader.u8(), Some(0));
                    } else {
                        assert_eq!(reader.read(s.len()), Some(*s));
                    }
                }
            }
        }
    }

    #[test]
    fn write_bytes_across_buffer_boundaries() {
        let buffer_limit = BoxByteStream::DEFAULT_BUFFER_LIMIT;
        let box_header_size = 8;
        for payload_size in [
            0,
            buffer_limit - box_header_size,
            buffer_limit - box_header_size + 1,
            buffer_limit * 4,
        ] {
            let payload: Vec<u8> = (0..payload_size).map(|i| i as u8).collect();
            let mut stream = BoxByteStream::new();
            stream.start_box(FOURCC_MDAT);
            stream.write_bytes(&payload);
            assert_eq!(stream.size(), box_header_size + payload_size);
            stream.write_u8(0xab);
            assert_eq!(stream.end_box(), Ok(()));

            let written_data = stream.flush();
            let mut reader = Reader::new(&written_data);
            let box_size = reader.u32_be().expect("box size");
            assert_eq!(
                box_size as usize,
                box_header_size + payload_size + 1,
                "payload {payload_size}"
            );
            assert_eq!(written_data.len(), box_size as usize);
            assert_eq!(reader.u32_be(), Some(FOURCC_MDAT.0));
            assert_eq!(reader.read(payload_size), Some(payload.as_slice()));
            assert_eq!(reader.u8(), Some(0xab));
            assert_eq!(reader.remaining().len(), 0);
        }
    }

    #[test]
    fn grow_limit() {
        // Test that the storage grows past its initial size.
        let mut box_byte_stream = BoxByteStream::new();
        box_byte_stream.start_box(FOURCC_MOOV);
        for _ in 0..BoxByteStream::DEFAULT_BUFFER_LIMIT {
            box_byte_stream.write_u8(0);
        }
        box_byte_stream.start_box(FOURCC_TRAK);
        box_byte_stream.write_u16(0x1617);
        box_byte_stream.write_u32(0);
        assert_eq!(box_byte_stream.end_box(), Ok(()));
        assert_eq!(box_byte_stream.end_box(), Ok(()));

        let written_data = box_byte_stream.flush();
        let mut reader = Reader::new(&written_data);
        let expected_total_size = 8 + BoxByteStream::DEFAULT_BUFFER_LIMIT as u32 + 8 + 2 + 4;
        assert_eq!(reader.u32_be(), Some(expected_total_size));
        assert_eq!(reader.u32_be(), Some(FOURCC_MOOV.0));
        assert!(reader.read(BoxByteStream::DEFAULT_BUFFER_LIMIT).is_some());
        assert_eq!(reader.u32_be(), Some(14));
        assert_eq!(reader.u32_be(), Some(FOURCC_TRAK.0));
        assert_eq!(reader.u16_be(), Some(0x1617));
        assert_eq!(reader.u32_be(), Some(0));
    }

    #[test]
    fn end_box_and_flush_diff() {
        // Test the sizes that EndBox writes for nested boxes.
        let mut box_byte_stream = BoxByteStream::new();
        // <parent>
        box_byte_stream.start_box(FOURCC_MOOV);
        box_byte_stream.write_u64(0);
        {
            // <child 1>
            box_byte_stream.start_box(FOURCC_TRAK);
            assert_eq!(box_byte_stream.size_offsets_for_testing().len(), 2);
            box_byte_stream.write_u32(0x1617);
            {
                // <grand child 1>
                box_byte_stream.start_box(FOURCC_MDIA);
                assert_eq!(box_byte_stream.size_offsets_for_testing().len(), 3);
                box_byte_stream.write_u16(0);
                assert_eq!(box_byte_stream.end_box(), Ok(()));
                assert_eq!(box_byte_stream.size_offsets_for_testing().len(), 2);
            }
            assert_eq!(box_byte_stream.end_box(), Ok(()));
            assert_eq!(box_byte_stream.size_offsets_for_testing().len(), 1);
            // <child 2>
            box_byte_stream.start_box(FOURCC_MVEX);
            assert_eq!(box_byte_stream.size_offsets_for_testing().len(), 2);
            box_byte_stream.write_u32(0);
            assert_eq!(box_byte_stream.end_box(), Ok(()));
            assert_eq!(box_byte_stream.size_offsets_for_testing().len(), 1);
            {
                // <grand child 2 and the last box>
                box_byte_stream.start_box(FOURCC_MFRO);
                assert_eq!(box_byte_stream.size_offsets_for_testing().len(), 2);
                // It will have top box's total size.
                box_byte_stream.write_u32((box_byte_stream.size() + 4) as u32);
                assert_eq!(box_byte_stream.end_box(), Ok(()));
                assert_eq!(box_byte_stream.size_offsets_for_testing().len(), 1);
            }
        }
        assert_eq!(box_byte_stream.end_box(), Ok(()));
        assert_eq!(box_byte_stream.size_offsets_for_testing().len(), 0);

        let written_data = box_byte_stream.flush();
        let mut reader = Reader::new(&written_data);
        const MOOV_TOP_BOX_SIZE: u32 = 62;
        assert_eq!(reader.u32_be(), Some(MOOV_TOP_BOX_SIZE));
        assert_eq!(reader.u32_be(), Some(FOURCC_MOOV.0));
        assert!(reader.read(8).is_some());
        assert_eq!(reader.u32_be(), Some(22));
        assert_eq!(reader.u32_be(), Some(FOURCC_TRAK.0));
        assert!(reader.read(4).is_some());
        assert_eq!(reader.u32_be(), Some(10));
        assert_eq!(reader.u32_be(), Some(FOURCC_MDIA.0));
        assert!(reader.read(2).is_some());
        assert_eq!(reader.u32_be(), Some(12));
        assert_eq!(reader.u32_be(), Some(FOURCC_MVEX.0));
        assert!(reader.read(4).is_some());
        assert_eq!(reader.u32_be(), Some(12));
        assert_eq!(reader.u32_be(), Some(FOURCC_MFRO.0));
        assert_eq!(reader.u32_be(), Some(MOOV_TOP_BOX_SIZE));
    }

    #[test]
    fn offset_placeholder_and_flush() {
        // Test the data offsets of `trun` boxes, which are set by `mdat`.
        let mut box_byte_stream = BoxByteStream::new();
        {
            // `moof`
            box_byte_stream.start_box(FOURCC_MOOF);
            // `traf`
            box_byte_stream.start_box(FOURCC_TRAF);
            // `trun`
            box_byte_stream.start_box(FOURCC_TRUN);
            box_byte_stream.write_offset_placeholder();
            box_byte_stream.write_u32(0);
            box_byte_stream.write_offset_placeholder();
            assert_eq!(box_byte_stream.end_box(), Ok(())); // for FOURCC_TRUN.
            assert_eq!(box_byte_stream.end_box(), Ok(())); // for FOURCC_TRAF.
            assert_eq!(box_byte_stream.end_box(), Ok(())); // for FOURCC_MOOF.
        }
        let data = vec![0u8; 4000];
        {
            // `mdat`
            box_byte_stream.start_box(FOURCC_MDAT);
            assert_eq!(box_byte_stream.flush_current_offset(), Ok(()));
            box_byte_stream.write_bytes(&data);
            assert_eq!(box_byte_stream.end_box(), Ok(())); // for FOURCC_MDAT.
            assert_eq!(box_byte_stream.flush_current_offset(), Ok(()));
        }

        let written_data = box_byte_stream.flush();
        let mut reader = Reader::new(&written_data);
        assert!(reader.read(4).is_some());
        assert_eq!(reader.u32_be(), Some(FOURCC_MOOF.0));
        assert!(reader.read(4).is_some());
        assert_eq!(reader.u32_be(), Some(FOURCC_TRAF.0));
        assert!(reader.read(4).is_some());
        assert_eq!(reader.u32_be(), Some(FOURCC_TRUN.0));
        // placeholder.
        assert_eq!(reader.u32_be(), Some(44));
        assert!(reader.read(4).is_some());
        assert_eq!(reader.u32_be(), Some(44 + data.len() as u32));
    }

    #[test]
    fn errors_for_missing_boxes_and_placeholders() {
        let mut stream = BoxByteStream::new();
        assert_eq!(stream.end_box(), Err(BoxError::NoOpenBox));
        assert_eq!(
            stream.flush_current_offset(),
            Err(BoxError::NoOffsetPlaceholder)
        );
        // Nothing was written, so a failed call must not move the position.
        assert_eq!(stream.size(), 0);
    }

    #[test]
    fn full_box_header_masks_flags_and_sets_version() {
        let mut stream = BoxByteStream::new();
        stream.start_full_box(FOURCC_MFRO, 0xff12_3456, 2);
        assert_eq!(stream.end_box(), Ok(()));
        let data = stream.flush();
        // Size 12, fourcc, then version 2 in the top byte and the low 24 bits
        // of the flags.
        assert_eq!(
            data,
            [0, 0, 0, 12, b'm', b'f', b'r', b'o', 2, 0x12, 0x34, 0x56]
        );
    }

    #[test]
    fn write_string_adds_one_terminator_only() {
        let mut stream = BoxByteStream::new();
        stream.write_string(b"ab");
        stream.write_string(b"cd\0");
        stream.write_string(b"");
        assert_eq!(stream.flush(), b"ab\0cd\0\0");
    }
}
