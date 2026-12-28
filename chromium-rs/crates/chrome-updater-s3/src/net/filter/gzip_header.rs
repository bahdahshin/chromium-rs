// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/filter/gzip_header.h` and `gzip_header.cc`.
//!
//! A parser for the gzip header (RFC 1952). It is fed bytes as they arrive and
//! keeps its state between calls.

/// The first two bytes of every gzip header.
const GZIP_HEADER_BYTES: [u8; 2] = [0x1f, 0x8b];

/// The compression method of deflate, `Z_DEFLATED` in zlib.
const Z_DEFLATED: u8 = 8;

// Flags (see RFC 1952).
const FLAG_FHCRC: u8 = 0x02;
const FLAG_FEXTRA: u8 = 0x04;
const FLAG_FNAME: u8 = 0x08;
const FLAG_FCOMMENT: u8 = 0x10;

/// `GZipHeader::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Not all the bytes of the header have been seen yet.
    IncompleteHeader,
    /// A complete, valid header.
    CompleteHeader,
    /// Something invalid was found in the header.
    InvalidHeader,
}

/// `GZipHeader::State`. The order matters: `ReadMore` checks whether the fixed
/// part of the header is complete with `state > InHeaderOs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum State {
    // The first 10 bytes are the fixed-size header.
    InHeaderId1,
    InHeaderId2,
    InHeaderCm,
    InHeaderFlg,
    InHeaderMtimeByte0,
    InHeaderMtimeByte1,
    InHeaderMtimeByte2,
    InHeaderMtimeByte3,
    InHeaderXfl,
    InHeaderOs,
    InXlenByte0,
    InXlenByte1,
    InFextra,
    InFname,
    InFcomment,
    InFhcrcByte0,
    InFhcrcByte1,
    InDone,
}

/// `net::GZipHeader`. It cannot be copied, as in C++.
#[derive(Debug)]
pub struct GZipHeader {
    state: State,
    /// The flags byte of the header ("FLG" in the RFC), with the flags that
    /// are done cleared.
    flags: u8,
    /// How much of the "extra field" is still to be read.
    extra_length: u16,
}

impl Default for GZipHeader {
    fn default() -> Self {
        Self::new()
    }
}

impl GZipHeader {
    /// Creates a parser at the start of a header.
    pub fn new() -> Self {
        Self {
            state: State::InHeaderId1,
            flags: 0,
            extra_length: 0,
        }
    }

    /// `Reset()`: wipes the slate clean and starts from scratch.
    pub fn reset(&mut self) {
        self.state = State::InHeaderId1;
        self.flags = 0;
        self.extra_length = 0;
    }

    /// Parses `inbuf` as the next installment of bytes of a gzip header.
    ///
    /// Returns `IncompleteHeader` while the bytes seen so far are not a
    /// complete header, and `InvalidHeader` if they are not a valid header. When
    /// a complete header has been seen, returns `CompleteHeader` and sets
    /// `header_end` to the offset of the first byte beyond the header, which is
    /// the number of bytes of `inbuf` that belong to the header.
    pub fn read_more(&mut self, inbuf: &[u8], header_end: &mut usize) -> Status {
        let mut pos = 0usize;
        while let Some(&byte) = inbuf.get(pos) {
            match self.state {
                State::InHeaderId1 => {
                    if byte != GZIP_HEADER_BYTES[0] {
                        return Status::InvalidHeader;
                    }
                    pos += 1;
                    self.state = State::InHeaderId2;
                }
                State::InHeaderId2 => {
                    if byte != GZIP_HEADER_BYTES[1] {
                        return Status::InvalidHeader;
                    }
                    pos += 1;
                    self.state = State::InHeaderCm;
                }
                State::InHeaderCm => {
                    if byte != Z_DEFLATED {
                        return Status::InvalidHeader;
                    }
                    pos += 1;
                    self.state = State::InHeaderFlg;
                }
                State::InHeaderFlg => {
                    self.flags = byte & (FLAG_FHCRC | FLAG_FEXTRA | FLAG_FNAME | FLAG_FCOMMENT);
                    pos += 1;
                    self.state = State::InHeaderMtimeByte0;
                }
                State::InHeaderMtimeByte0 => {
                    pos += 1;
                    self.state = State::InHeaderMtimeByte1;
                }
                State::InHeaderMtimeByte1 => {
                    pos += 1;
                    self.state = State::InHeaderMtimeByte2;
                }
                State::InHeaderMtimeByte2 => {
                    pos += 1;
                    self.state = State::InHeaderMtimeByte3;
                }
                State::InHeaderMtimeByte3 => {
                    pos += 1;
                    self.state = State::InHeaderXfl;
                }
                State::InHeaderXfl => {
                    pos += 1;
                    self.state = State::InHeaderOs;
                }
                State::InHeaderOs => {
                    pos += 1;
                    self.state = State::InXlenByte0;
                }
                State::InXlenByte0 => {
                    if self.flags & FLAG_FEXTRA == 0 {
                        self.state = State::InFname;
                        continue;
                    }
                    // A two-byte little-endian length, followed by a field of
                    // that length.
                    self.extra_length = u16::from(byte);
                    pos += 1;
                    self.state = State::InXlenByte1;
                }
                State::InXlenByte1 => {
                    self.extra_length = self.extra_length.wrapping_add(u16::from(byte) << 8);
                    pos += 1;
                    self.state = State::InFextra;
                    // A zero-length FEXTRA is finished here, as in C++, which
                    // falls through to the FEXTRA case.
                    self.read_extra(inbuf, &mut pos);
                }
                State::InFextra => {
                    self.read_extra(inbuf, &mut pos);
                }
                State::InFname => {
                    if self.flags & FLAG_FNAME == 0 {
                        self.state = State::InFcomment;
                        continue;
                    }
                    // Look for the end of the null-terminated FNAME field.
                    if let Some(found) = find_null(inbuf, pos) {
                        pos = found + 1;
                        self.flags &= !FLAG_FNAME;
                        self.state = State::InFcomment;
                    } else {
                        // Everything so far is part of the FNAME. Wait for more.
                        pos = inbuf.len();
                    }
                }
                State::InFcomment => {
                    if self.flags & FLAG_FCOMMENT == 0 {
                        self.state = State::InFhcrcByte0;
                        continue;
                    }
                    // Look for the end of the null-terminated FCOMMENT field.
                    if let Some(found) = find_null(inbuf, pos) {
                        pos = found + 1;
                        self.flags &= !FLAG_FCOMMENT;
                        self.state = State::InFhcrcByte0;
                    } else {
                        // Everything so far is part of the FCOMMENT. Wait for more.
                        pos = inbuf.len();
                    }
                }
                State::InFhcrcByte0 => {
                    if self.flags & FLAG_FHCRC == 0 {
                        self.state = State::InDone;
                        continue;
                    }
                    pos += 1;
                    self.state = State::InFhcrcByte1;
                }
                State::InFhcrcByte1 => {
                    pos += 1;
                    self.flags &= !FLAG_FHCRC;
                    self.state = State::InDone;
                }
                State::InDone => {
                    *header_end = pos;
                    return Status::CompleteHeader;
                }
            }
        }
        if self.state > State::InHeaderOs && self.flags == 0 {
            *header_end = pos;
            Status::CompleteHeader
        } else {
            Status::IncompleteHeader
        }
    }

    /// Reads the extra field, or as many of its bytes as are present now.
    fn read_extra(&mut self, inbuf: &[u8], pos: &mut usize) {
        let remaining = inbuf.len().saturating_sub(*pos);
        let num_extra_bytes = self
            .extra_length
            .min(u16::try_from(remaining).unwrap_or(u16::MAX));
        *pos += usize::from(num_extra_bytes);
        self.extra_length -= num_extra_bytes;
        if self.extra_length == 0 {
            // Advance when the extra field has been read.
            self.state = State::InFname;
            self.flags &= !FLAG_FEXTRA;
        }
    }

    /// Returns true if `inbuf` starts with a gzip header, possibly followed by
    /// more bytes.
    pub fn has_gzip_header(inbuf: &[u8]) -> bool {
        let mut ignored_header_end = 0usize;
        GZipHeader::new().read_more(inbuf, &mut ignored_header_end) == Status::CompleteHeader
    }
}

/// The position of the first zero byte in `inbuf` at or after `pos`.
fn find_null(inbuf: &[u8], pos: usize) -> Option<usize> {
    inbuf
        .get(pos..)
        .and_then(|rest| rest.iter().position(|&b| b == 0))
        .map(|offset| pos + offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A header with no optional fields, and the rest of a stream after it.
    const PLAIN_HEADER: [u8; 10] = [0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0x00, 0x03];

    fn read_all(bytes: &[u8]) -> (Status, usize) {
        let mut header = GZipHeader::new();
        let mut header_end = 0;
        let status = header.read_more(bytes, &mut header_end);
        (status, header_end)
    }

    #[test]
    fn plain_header_is_complete_at_ten_bytes() {
        let mut stream = PLAIN_HEADER.to_vec();
        stream.extend_from_slice(b"deflate data");
        assert_eq!(read_all(&stream), (Status::CompleteHeader, 10));
        assert!(GZipHeader::has_gzip_header(&stream));
        assert!(GZipHeader::has_gzip_header(&PLAIN_HEADER));
        assert!(!GZipHeader::has_gzip_header(&PLAIN_HEADER[..9]));
    }

    #[test]
    fn short_input_is_incomplete_and_resumes() {
        let mut header = GZipHeader::new();
        let mut header_end = 0;
        assert_eq!(
            header.read_more(&PLAIN_HEADER[..9], &mut header_end),
            Status::IncompleteHeader
        );
        assert_eq!(
            header.read_more(&PLAIN_HEADER[9..], &mut header_end),
            Status::CompleteHeader
        );
        // Only the byte of this call is counted.
        assert_eq!(header_end, 1);
    }

    #[test]
    fn invalid_magic_and_method_are_rejected() {
        assert_eq!(read_all(&[0x1e, 0x8b]).0, Status::InvalidHeader);
        assert_eq!(read_all(&[0x1f, 0x8c]).0, Status::InvalidHeader);
        assert_eq!(read_all(&[0x1f, 0x8b, 0x09]).0, Status::InvalidHeader);
    }

    #[test]
    fn reserved_flags_are_ignored() {
        let mut stream = PLAIN_HEADER;
        stream[3] = 0xE0;
        assert_eq!(read_all(&stream), (Status::CompleteHeader, 10));
    }

    #[test]
    fn extra_field_is_skipped() {
        let mut stream = PLAIN_HEADER.to_vec();
        stream[3] = FLAG_FEXTRA;
        stream.extend_from_slice(&[3, 0, b'a', b'b', b'c']);
        stream.extend_from_slice(b"data");
        assert_eq!(read_all(&stream), (Status::CompleteHeader, 15));
    }

    #[test]
    fn zero_length_extra_field_is_complete() {
        let mut stream = PLAIN_HEADER.to_vec();
        stream[3] = FLAG_FEXTRA;
        stream.extend_from_slice(&[0, 0]);
        assert_eq!(read_all(&stream), (Status::CompleteHeader, 12));
    }

    #[test]
    fn name_and_comment_end_at_null() {
        let mut stream = PLAIN_HEADER.to_vec();
        stream[3] = FLAG_FNAME | FLAG_FCOMMENT | FLAG_FHCRC;
        stream.extend_from_slice(b"name\0comment\0");
        stream.extend_from_slice(&[0xAA, 0xBB]);
        assert_eq!(read_all(&stream), (Status::CompleteHeader, 10 + 5 + 8 + 2));
    }

    #[test]
    fn unfinished_name_is_incomplete() {
        let mut stream = PLAIN_HEADER.to_vec();
        stream[3] = FLAG_FNAME;
        stream.extend_from_slice(b"nam");
        assert_eq!(read_all(&stream).0, Status::IncompleteHeader);
    }

    #[test]
    fn damaged_extra_length_does_not_read_past_input() {
        // The extra length claims 65535 bytes, but only three follow.
        let mut stream = PLAIN_HEADER.to_vec();
        stream[3] = FLAG_FEXTRA;
        stream.extend_from_slice(&[0xFF, 0xFF, 1, 2, 3]);
        assert_eq!(read_all(&stream).0, Status::IncompleteHeader);
    }

    #[test]
    fn splitting_the_input_gives_the_same_result() {
        let mut stream = PLAIN_HEADER.to_vec();
        stream[3] = FLAG_FEXTRA | FLAG_FNAME | FLAG_FCOMMENT | FLAG_FHCRC;
        stream.extend_from_slice(&[2, 0, 9, 9, b'f', 0, b'c', 0, 1, 2]);
        stream.extend_from_slice(b"body");
        let whole = read_all(&stream);
        assert_eq!(whole, (Status::CompleteHeader, 10 + 4 + 2 + 2 + 2));

        let mut header = GZipHeader::new();
        let mut header_end = 0;
        let mut offset = 0;
        let mut last = Status::IncompleteHeader;
        for &byte in &stream {
            last = header.read_more(&[byte], &mut header_end);
            offset += 1;
            if last != Status::IncompleteHeader {
                break;
            }
        }
        assert_eq!(last, Status::CompleteHeader);
        // The last byte of the header is byte 20 of the stream. The call with
        // that byte is the 20th call, and it reports the end as one byte into
        // that call's input.
        assert_eq!(offset, whole.1);
        assert_eq!(header_end, 1);
    }

    #[test]
    fn reset_starts_again() {
        let mut header = GZipHeader::new();
        let mut header_end = 0;
        assert_eq!(
            header.read_more(&[0x00], &mut header_end),
            Status::InvalidHeader
        );
        header.reset();
        assert_eq!(
            header.read_more(&PLAIN_HEADER, &mut header_end),
            Status::CompleteHeader
        );
        assert_eq!(header_end, 10);
    }
}
